//! Servicios de aplicacion de ReviewLens.
//!
//! Orquestan storage, Git, GitHub y el agente. No dependen de Tauri: la capa de escritorio
//! solo traduce comandos IPC a estas llamadas.

use std::path::{Path, PathBuf};

use reviewlens_analysis::chat::{ChatContext, ChatRunner, build_chat_prompt, parse_references};
use reviewlens_analysis::{BatchLimits, BatchRunner};
use tokio_util::sync::CancellationToken;

use reviewlens_core::{
    AgentKind, Analysis, AnalysisProgress, AppError, ChatEvent, ChatMessage, ChatSession,
    CodeContext, ErrorCode, FileStatus, MessageStatus, Reference, Role, Selection, Side, Snapshot,
    WorkspaceStatus, context_target,
};
use reviewlens_git::{GitRepo, ViewLimits};
use reviewlens_storage::Store;

mod runner;
pub use runner::{ClaudeChatRunner, ClaudeRunner};

const AGENT_SETTING: &str = "agent";

/// Maximo de caracteres de una pregunta.
pub const MAX_QUESTION_CHARS: usize = 20_000;

/// Maximo de lineas por solicitud de contexto.
pub const MAX_CONTEXT_LINES: u32 = 2000;

#[derive(Debug, Clone)]
pub struct App {
    store: Store,
    work_dir: PathBuf,
}

/// Directorio de solo lectura que ve el agente, y avisos sobre su contenido.
#[derive(Debug, Clone)]
pub struct AgentView {
    pub path: PathBuf,
    pub warnings: Vec<String>,
}

impl App {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            work_dir: std::env::temp_dir().join("reviewlens-work"),
        }
    }

    /// Directorio para vistas del agente; debe ser privado del usuario.
    pub fn with_work_dir(mut self, dir: PathBuf) -> Self {
        self.work_dir = dir;
        self
    }

    /// Reutiliza la vista del agente si ya existe; si no, la prepara.
    pub async fn ensure_agent_view(&self, snapshot: &Snapshot) -> Result<AgentView, AppError> {
        let existing = self.work_dir.join("views").join(&snapshot.id);
        if !snapshot.id.is_empty() && existing.is_dir() {
            let path = std::fs::canonicalize(&existing).map_err(|e| {
                AppError::new(ErrorCode::Internal, format!("Vista del agente: {e}"))
            })?;
            return Ok(AgentView {
                path,
                warnings: Vec::new(),
            });
        }
        self.prepare_agent_view(snapshot).await
    }

    /// Recrea la vista del agente para el snapshot: archivos de head acotados y sin secretos.
    /// Sin repositorio o sin commits, la vista queda vacia y el agente solo ve el diff.
    pub async fn prepare_agent_view(&self, snapshot: &Snapshot) -> Result<AgentView, AppError> {
        if snapshot.id.is_empty()
            || !snapshot
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(invalid("Snapshot sin guardar."));
        }
        let views = self.work_dir.join("views");
        let dest = views.join(&snapshot.id);
        let io = |e: std::io::Error| {
            AppError::new(ErrorCode::Internal, format!("Vista del agente: {e}"))
        };
        if dest.exists() {
            std::fs::remove_dir_all(&dest).map_err(io)?;
        }
        std::fs::create_dir_all(&dest).map_err(io)?;
        restrict_dir(&self.work_dir);
        restrict_dir(&views);
        restrict_dir(&dest);
        let dest = std::fs::canonicalize(&dest).map_err(io)?;

        let mut warnings = Vec::new();
        match self.linked_repo(snapshot).await? {
            Some(repo) if has_objects(&repo, snapshot).await => {
                let changed: Vec<String> = snapshot
                    .files
                    .iter()
                    .filter(|f| f.status != FileStatus::Deleted && !f.binary)
                    .filter_map(|f| f.new_path.clone())
                    .collect();
                let report = repo
                    .materialize_view(
                        &snapshot.meta.head_sha,
                        &changed,
                        &dest,
                        ViewLimits::default(),
                    )
                    .await?;
                if !report.skipped.is_empty() {
                    warnings.push(format!(
                        "{} archivos no se copiaron a la vista del agente (sensibles, enlaces o demasiado grandes).",
                        report.skipped.len()
                    ));
                }
            }
            _ => warnings.push(
                "Sin repositorio vinculado con los commits del PR: el agente solo ve el diff."
                    .into(),
            ),
        }
        Ok(AgentView {
            path: dest,
            warnings,
        })
    }

    pub async fn analyze<R: BatchRunner>(
        &self,
        snapshot_id: &str,
        runner: &mut R,
        extra_warnings: Vec<String>,
        cancel: &CancellationToken,
        progress: &mut (dyn FnMut(AnalysisProgress) + Send),
    ) -> Result<Analysis, AppError> {
        let snapshot = self.snapshot(snapshot_id).await?;
        let adapter = runner.adapter().to_string();
        let mut analysis = reviewlens_analysis::analyze(
            &snapshot,
            runner,
            BatchLimits::default(),
            &adapter,
            cancel,
            progress,
        )
        .await?;
        analysis.warnings.splice(0..0, extra_warnings);
        self.store.save_analysis(&analysis).await?;
        Ok(analysis)
    }

    pub async fn open_session(
        &self,
        snapshot_id: &str,
        block_id: Option<&str>,
    ) -> Result<ChatSession, AppError> {
        self.snapshot(snapshot_id).await?;
        self.store.open_session(snapshot_id, block_id).await
    }

    pub async fn open_session_by_id(&self, session_id: &str) -> Result<ChatSession, AppError> {
        self.store
            .get_session(session_id)
            .await?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "La conversacion no existe."))
    }

    pub async fn delete_session(&self, session_id: &str) -> Result<(), AppError> {
        self.store.delete_session(session_id).await
    }

    /// Responde una pregunta en la sesion. Guarda la pregunta antes de llamar al agente y la
    /// respuesta siempre (completa, cancelada o con error) para no perder historial.
    pub async fn chat<R: ChatRunner>(
        &self,
        session_id: &str,
        question: &str,
        selection: Option<Selection>,
        runner: &mut R,
        on_event: &mut (dyn FnMut(ChatEvent) + Send),
    ) -> Result<ChatMessage, AppError> {
        let question = question.trim();
        if question.is_empty() || question.chars().count() > MAX_QUESTION_CHARS {
            return Err(invalid("La pregunta esta vacia o es demasiado larga."));
        }
        let session = self
            .store
            .get_session(session_id)
            .await?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "La conversacion no existe."))?;
        let snapshot = self.snapshot(&session.snapshot_id).await?;
        let selection_lines = match &selection {
            Some(sel) => self.selection_lines(&snapshot, sel).await?,
            None => Vec::new(),
        };
        let analysis = self.store.get_analysis(&snapshot.id).await?;
        let fragments = analysis
            .as_ref()
            .map(|a| a.fragments.clone())
            .unwrap_or_else(|| reviewlens_analysis::inventory(&snapshot));
        let block = match (&session.block_id, &analysis) {
            (Some(id), Some(a)) => a.blocks.iter().find(|b| &b.id == id).cloned(),
            _ => None,
        };

        let user = ChatMessage {
            id: uuid::Uuid::new_v4().to_string(),
            role: Role::User,
            content: question.to_string(),
            selection: selection.clone(),
            references: Vec::new(),
            status: MessageStatus::Complete,
            created_at: now_rfc3339(),
        };
        self.store.add_message(session_id, &user).await?;
        on_event(ChatEvent::Accepted { message: user });

        let prompt = build_chat_prompt(&ChatContext {
            snapshot: &snapshot,
            fragments: &fragments,
            block: block.as_ref(),
            selection: selection.as_ref(),
            selection_lines: &selection_lines,
            history: &session.messages,
            question,
        });
        let sink = std::sync::Mutex::new(on_event);
        let partial = std::sync::Mutex::new(String::new());
        let result = runner
            .run(
                prompt,
                &mut |text| {
                    if let Ok(mut p) = partial.lock() {
                        p.push_str(&text);
                    }
                    if let Ok(mut emit) = sink.lock() {
                        emit(ChatEvent::TextDelta { text });
                    }
                },
                &mut |tool, detail| {
                    if let Ok(mut emit) = sink.lock() {
                        emit(ChatEvent::ToolStatus { tool, detail });
                    }
                },
            )
            .await;
        let on_event = sink
            .into_inner()
            .map_err(|_| invalid("Estado del chat inconsistente."))?;
        let partial = partial.into_inner().unwrap_or_default();

        match result {
            Ok(text) => {
                let references = self
                    .check_references(&snapshot, parse_references(&text, &snapshot))
                    .await;
                let answer = ChatMessage {
                    id: uuid::Uuid::new_v4().to_string(),
                    role: Role::Assistant,
                    content: text,
                    selection: None,
                    references,
                    status: MessageStatus::Complete,
                    created_at: now_rfc3339(),
                };
                self.store.add_message(session_id, &answer).await?;
                on_event(ChatEvent::Done {
                    message: answer.clone(),
                });
                Ok(answer)
            }
            Err(error) => {
                let status = if error.code == ErrorCode::Cancelled {
                    MessageStatus::Cancelled
                } else {
                    MessageStatus::Error
                };
                let answer = ChatMessage {
                    id: uuid::Uuid::new_v4().to_string(),
                    role: Role::Assistant,
                    references: parse_references(&partial, &snapshot)
                        .into_iter()
                        .map(|r| Reference { valid: false, ..r })
                        .collect(),
                    content: partial,
                    selection: None,
                    status,
                    created_at: now_rfc3339(),
                };
                let saved = self.store.add_message(session_id, &answer).await.is_ok();
                on_event(ChatEvent::Failed {
                    error: error.clone(),
                    message: saved.then_some(answer),
                });
                Err(error)
            }
        }
    }

    /// Valida la seleccion y obtiene sus lineas: del repo si hay commits, si no del diff.
    async fn selection_lines(
        &self,
        snapshot: &Snapshot,
        sel: &Selection,
    ) -> Result<Vec<(u32, String)>, AppError> {
        let file_index = snapshot.files.iter().position(|f| match sel.side {
            Side::Right => f.new_path.as_deref() == Some(sel.path.as_str()),
            Side::Left => f.old_path.as_deref() == Some(sel.path.as_str()),
        });
        let Some(file_index) = file_index else {
            return Err(invalid("La seleccion no corresponde a un archivo del PR."));
        };
        if sel.start_line == 0
            || sel.start_line > sel.end_line
            || sel.end_line - sel.start_line >= MAX_CONTEXT_LINES
        {
            return Err(invalid("Rango de seleccion invalido."));
        }
        if let Ok(ctx) = self
            .code_context(
                &snapshot.id,
                file_index as u32,
                sel.side,
                sel.start_line,
                sel.end_line,
            )
            .await
        {
            return Ok(ctx
                .lines
                .into_iter()
                .map(|l| (l.number, l.content))
                .collect());
        }
        let file = &snapshot.files[file_index];
        Ok(file
            .hunks
            .iter()
            .flat_map(|h| h.lines.iter())
            .filter_map(|l| {
                let n = match sel.side {
                    Side::Right => l.new_line,
                    Side::Left => l.old_line,
                }?;
                (sel.start_line..=sel.end_line)
                    .contains(&n)
                    .then(|| (n, l.content.clone()))
            })
            .collect())
    }

    /// Con repo y commits disponibles, una referencia solo es valida si el rango existe.
    async fn check_references(
        &self,
        snapshot: &Snapshot,
        mut refs: Vec<Reference>,
    ) -> Vec<Reference> {
        let mut totals: std::collections::HashMap<(usize, bool), Option<u32>> =
            std::collections::HashMap::new();
        for r in refs.iter_mut().filter(|r| r.valid) {
            let Some(index) = snapshot.files.iter().position(|f| match r.side {
                Side::Right => f.new_path.as_deref() == Some(r.path.as_str()),
                Side::Left => f.old_path.as_deref() == Some(r.path.as_str()),
            }) else {
                r.valid = false;
                continue;
            };
            let key = (index, r.side == Side::Right);
            let total = match totals.get(&key) {
                Some(cached) => *cached,
                None => {
                    let total = self
                        .code_context(&snapshot.id, index as u32, r.side, 1, 1)
                        .await
                        .ok()
                        .map(|c| c.total_lines);
                    totals.insert(key, total);
                    total
                }
            };
            if let Some(total) = total {
                r.valid = r.end_line <= total;
            }
        }
        refs
    }

    pub async fn selected_agent(&self) -> Result<AgentKind, AppError> {
        Ok(self
            .store
            .get_setting(AGENT_SETTING)
            .await?
            .and_then(|v| AgentKind::parse(&v))
            .unwrap_or(AgentKind::ClaudeCode))
    }

    pub async fn set_selected_agent(&self, kind: AgentKind) -> Result<(), AppError> {
        self.store.set_setting(AGENT_SETTING, kind.as_str()).await
    }

    /// Agente elegido, si su adaptador esta disponible para analizar y conversar.
    pub async fn require_supported_agent(&self) -> Result<AgentKind, AppError> {
        let kind = self.selected_agent().await?;
        match reviewlens_agents::catalog::spec(kind) {
            Some(spec) if spec.supported => Ok(kind),
            Some(spec) => Err(invalid(&format!(
                "{} todavia no esta disponible en ReviewLens. Elige Claude Code en el inicio o revisa el diff manualmente.",
                spec.name
            ))),
            None => Err(invalid("Agente desconocido.")),
        }
    }

    pub async fn analysis(&self, snapshot_id: &str) -> Result<Option<Analysis>, AppError> {
        self.store.get_analysis(snapshot_id).await
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Guarda un snapshot recien importado. Si hay repositorio vinculado y ya tiene los
    /// commits, calcula el merge-base sin hacer fetch.
    pub async fn register_snapshot(&self, mut snapshot: Snapshot) -> Result<Snapshot, AppError> {
        if snapshot.merge_base.is_none()
            && let Some(repo) = self.linked_repo(&snapshot).await?
            && has_objects(&repo, &snapshot).await
        {
            snapshot.merge_base = repo
                .merge_base(&snapshot.meta.base_sha, &snapshot.meta.head_sha)
                .await
                .ok();
        }
        self.store.save_snapshot(&mut snapshot).await?;
        Ok(snapshot)
    }

    pub async fn snapshot(&self, id: &str) -> Result<Snapshot, AppError> {
        self.store.get_snapshot(id).await?.ok_or_else(|| {
            AppError::new(ErrorCode::NotFound, "No se encontro la revision guardada.")
        })
    }

    /// Vincula un repositorio local al owner/repo de GitHub. Guarda la raiz del repo.
    pub async fn link_repo(
        &self,
        owner: &str,
        repo: &str,
        path: &Path,
    ) -> Result<String, AppError> {
        let git = GitRepo::open(path).await?;
        if !git.remote_matches(owner, repo).await? {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                format!(
                    "El repositorio local no corresponde a github.com/{owner}/{repo}: ningun remote apunta ahi."
                ),
            ));
        }
        let root = git.root().display().to_string();
        self.store.set_repo_path(owner, repo, &root).await?;
        Ok(root)
    }

    pub async fn workspace_status(&self, snapshot_id: &str) -> Result<WorkspaceStatus, AppError> {
        let snapshot = self.snapshot(snapshot_id).await?;
        let repo_path = self
            .store
            .repo_path(&snapshot.pr.owner, &snapshot.pr.repo)
            .await?;
        let objects_available = match self.linked_repo(&snapshot).await? {
            Some(repo) => has_objects(&repo, &snapshot).await,
            None => false,
        };
        Ok(WorkspaceStatus {
            repo_path,
            objects_available,
            merge_base: snapshot.merge_base,
        })
    }

    /// Descarga los commits del PR (accion explicita del usuario) y calcula el merge-base.
    pub async fn fetch_objects(&self, snapshot_id: &str) -> Result<Snapshot, AppError> {
        let mut snapshot = self.snapshot(snapshot_id).await?;
        let repo = self.require_repo(&snapshot).await?;
        let remote = repo
            .remote_for(&snapshot.pr.owner, &snapshot.pr.repo)
            .await?
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::InvalidInput,
                    "Ningun remote del repositorio local apunta al PR.",
                )
            })?;
        repo.fetch_pr_from(&remote, snapshot.pr.number, &snapshot.meta.base_ref_name)
            .await?;
        snapshot.merge_base = Some(
            repo.merge_base(&snapshot.meta.base_sha, &snapshot.meta.head_sha)
                .await?,
        );
        self.store.save_snapshot(&mut snapshot).await?;
        Ok(snapshot)
    }

    /// Lineas reales de un lado de un archivo del snapshot.
    pub async fn code_context(
        &self,
        snapshot_id: &str,
        file_index: u32,
        side: Side,
        start: u32,
        end: u32,
    ) -> Result<CodeContext, AppError> {
        let snapshot = self.snapshot(snapshot_id).await?;
        let file = usize::try_from(file_index)
            .ok()
            .and_then(|i| snapshot.files.get(i))
            .ok_or_else(|| invalid("El archivo no pertenece a esta revision."))?;
        let repo = self.require_repo(&snapshot).await?;
        if side == Side::Left && snapshot.merge_base.is_none() {
            return Err(invalid(DOWNLOAD_HINT));
        }
        let (sha, path) = context_target(&snapshot, file, side)
            .ok_or_else(|| invalid("El archivo no existe en ese lado del diff."))?;
        if !repo.has_commit(sha).await? {
            return Err(invalid(DOWNLOAD_HINT));
        }
        let end = end.min(start.saturating_add(MAX_CONTEXT_LINES - 1));
        repo.code_context(sha, path, start, end).await
    }

    async fn linked_repo(&self, snapshot: &Snapshot) -> Result<Option<GitRepo>, AppError> {
        let Some(path) = self
            .store
            .repo_path(&snapshot.pr.owner, &snapshot.pr.repo)
            .await?
        else {
            return Ok(None);
        };
        // Si la carpeta se movio o borro, se trata como no vinculada.
        Ok(GitRepo::open(Path::new(&path)).await.ok())
    }

    async fn require_repo(&self, snapshot: &Snapshot) -> Result<GitRepo, AppError> {
        self.linked_repo(snapshot).await?.ok_or_else(|| {
            invalid("Vincula el repositorio local del PR para ver contexto y archivos completos.")
        })
    }
}

const DOWNLOAD_HINT: &str =
    "Descarga los commits del PR en tu repositorio local para ver este contexto.";

async fn has_objects(repo: &GitRepo, snapshot: &Snapshot) -> bool {
    matches!(repo.has_commit(&snapshot.meta.base_sha).await, Ok(true))
        && matches!(repo.has_commit(&snapshot.meta.head_sha).await, Ok(true))
}

fn invalid(message: &str) -> AppError {
    AppError::new(ErrorCode::InvalidInput, message)
}

fn restrict_dir(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }
}

fn now_rfc3339() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}
