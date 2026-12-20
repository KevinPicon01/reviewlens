//! Servicios de aplicacion de ReviewLens.
//!
//! Orquestan storage, Git, GitHub y el agente. No dependen de Tauri: la capa de escritorio
//! solo traduce comandos IPC a estas llamadas.

use std::path::{Path, PathBuf};

use reviewlens_analysis::chat::{
    ChatContext, ChatRunner, FindingFocus, build_chat_prompt, parse_references,
};
use reviewlens_analysis::{BatchLimits, BatchRunner};
use tokio_util::sync::CancellationToken;

use reviewlens_core::CommentPreview;
use reviewlens_core::{
    AgentKind, Analysis, AnalysisProgress, AppError, BlockReview, BlockState, ChatEvent,
    ChatMessage, ChatSession, Checkpoint, CodeContext, DeltaMode, Draft, DraftInput, DraftStatus,
    ErrorCode, FileChange, FileStatus, LineKind, MessageStatus, PrRef, Publication,
    PublicationStatus, Reference, RemoteReview, ReviewDelta, ReviewEvent, ReviewPreview, Role,
    Selection, Side, Snapshot, WorkspaceStatus, context_target,
};
use reviewlens_core::{CodeSymbol, CodeSymbolKind, SymbolContext};
use reviewlens_core::{Finding, FindingReview, FindingState};
use reviewlens_core::{Inbox, InboxEntry, InboxScope, LocalReviewState};
use reviewlens_core::{RemoteComment, ThreadList, ThreadState, apply_thread_states, group_threads};
use reviewlens_core::{StackInfo, StackStatus};
use reviewlens_git::{GitRepo, ViewLimits};
use reviewlens_storage::Store;

mod github;
mod runner;
pub mod updater;
pub use github::{GitHub, InboxSource, StackSource, ThreadSource};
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
        self.chat_about(session_id, question, selection, None, runner, on_event)
            .await
    }

    /// Como `chat`, con el hallazgo que el usuario tiene en pantalla. Un id que ya no existe
    /// (por ejemplo, tras reanalizar) se ignora.
    pub async fn chat_about<R: ChatRunner>(
        &self,
        session_id: &str,
        question: &str,
        selection: Option<Selection>,
        finding_id: Option<&str>,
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
        let focused: Option<Finding> = match (finding_id, &analysis) {
            (Some(fid), Some(a)) => a
                .blocks
                .iter()
                .flat_map(|b| b.findings.iter())
                .find(|f| f.id == fid)
                .cloned(),
            _ => None,
        };
        let mut evidence_lines: Vec<Vec<(u32, String)>> = Vec::new();
        if let Some(finding) = &focused {
            for ev in &finding.evidence {
                let sel = Selection {
                    path: ev.path.clone(),
                    side: ev.side,
                    start_line: ev.start_line,
                    end_line: ev.end_line,
                };
                evidence_lines.push(
                    self.selection_lines(&snapshot, &sel)
                        .await
                        .unwrap_or_default(),
                );
            }
        }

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
            focus: focused.as_ref().map(|finding| FindingFocus {
                finding,
                evidence_lines: &evidence_lines,
            }),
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

    /// Crea un borrador. Anclado: debe estar en el diff oficial. Sin ruta: comentario general.
    pub async fn create_draft(
        &self,
        snapshot_id: &str,
        input: DraftInput,
    ) -> Result<Draft, AppError> {
        let snapshot = self.snapshot(snapshot_id).await?;
        let body = clean_body(&input.body)?;
        match (&input.path, input.line) {
            (Some(path), Some(line)) => {
                reviewlens_review::validate_anchor(
                    &snapshot,
                    path,
                    input.side,
                    line,
                    input.start_line,
                )
                .map_err(|e| invalid(&e))?;
            }
            (None, None) if input.start_line.is_none() => {}
            _ => return Err(invalid("Borrador con anclaje incompleto.")),
        }
        let now = now_rfc3339();
        let draft = Draft {
            id: uuid::Uuid::new_v4().to_string(),
            snapshot_id: snapshot.id,
            path: input.path,
            side: input.side,
            line: input.line,
            start_line: input.start_line,
            body,
            status: DraftStatus::Pending,
            version: 1,
            created_at: now.clone(),
            updated_at: now,
            remote_url: None,
            carried_from: None,
        };
        self.store.insert_draft(&draft).await?;
        Ok(draft)
    }

    /// Edita el texto si `version` sigue vigente; si no, `CONFLICT`.
    pub async fn update_draft(
        &self,
        draft_id: &str,
        body: &str,
        version: u32,
    ) -> Result<Draft, AppError> {
        let body = clean_body(body)?;
        self.transition(
            draft_id,
            version,
            &[
                DraftStatus::Pending,
                DraftStatus::Approved,
                DraftStatus::Obsolete,
            ],
            |d| {
                // Editar retira la aprobacion.
                if d.status == DraftStatus::Approved {
                    d.status = DraftStatus::Pending;
                }
                d.body = body;
            },
        )
        .await
    }

    /// Aprueba el borrador para enviarlo (en la revision final o de forma individual).
    pub async fn approve_draft(&self, draft_id: &str, version: u32) -> Result<Draft, AppError> {
        self.transition(draft_id, version, &[DraftStatus::Pending], |d| {
            d.status = DraftStatus::Approved;
        })
        .await
    }

    /// Descarta sin borrar: queda en el historial y puede restaurarse.
    pub async fn discard_draft(&self, draft_id: &str, version: u32) -> Result<Draft, AppError> {
        self.transition(
            draft_id,
            version,
            &[
                DraftStatus::Pending,
                DraftStatus::Approved,
                DraftStatus::Obsolete,
            ],
            |d| d.status = DraftStatus::Discarded,
        )
        .await
    }

    pub async fn restore_draft(&self, draft_id: &str, version: u32) -> Result<Draft, AppError> {
        self.transition(draft_id, version, &[DraftStatus::Discarded], |d| {
            d.status = DraftStatus::Pending;
        })
        .await
    }

    /// Cambia el anclaje (validado contra el diff de su snapshot) y retira la aprobacion.
    pub async fn reanchor_draft(
        &self,
        draft_id: &str,
        version: u32,
        anchor: DraftInput,
    ) -> Result<Draft, AppError> {
        let current = self.draft(draft_id).await?;
        let snapshot = self.snapshot(&current.snapshot_id).await?;
        match (&anchor.path, anchor.line) {
            (Some(path), Some(line)) => reviewlens_review::validate_anchor(
                &snapshot,
                path,
                anchor.side,
                line,
                anchor.start_line,
            )
            .map_err(|e| invalid(&e))?,
            (None, None) if anchor.start_line.is_none() => {}
            _ => return Err(invalid("Anclaje incompleto.")),
        }
        self.transition(
            draft_id,
            version,
            &[
                DraftStatus::Pending,
                DraftStatus::Approved,
                DraftStatus::Obsolete,
            ],
            |d| {
                d.path = anchor.path;
                d.side = anchor.side;
                d.line = anchor.line;
                d.start_line = anchor.start_line;
                d.status = DraftStatus::Pending;
            },
        )
        .await
    }

    /// Aplica `change` si el borrador esta en uno de `allowed` y `version` sigue vigente.
    async fn transition(
        &self,
        draft_id: &str,
        version: u32,
        allowed: &[DraftStatus],
        change: impl FnOnce(&mut Draft),
    ) -> Result<Draft, AppError> {
        let current = self.draft(draft_id).await?;
        if current.version != version {
            return Err(conflict());
        }
        if !allowed.contains(&current.status) {
            return Err(invalid(match current.status {
                DraftStatus::Published => "Ese comentario ya se publico; no se puede cambiar aqui.",
                DraftStatus::Unconfirmed => {
                    "No se confirmo si ese comentario se publico. Publicalo de nuevo para verificarlo en GitHub."
                }
                _ => "Ese borrador no admite esta accion en su estado actual.",
            }));
        }
        let mut updated = current;
        change(&mut updated);
        updated.version = version + 1;
        updated.updated_at = now_rfc3339();
        if self.store.replace_draft(&updated, version).await? {
            Ok(updated)
        } else {
            Err(conflict())
        }
    }

    /// Traslada los borradores vigentes al snapshot nuevo del mismo PR. Los que siguen
    /// sobre el mismo contenido quedan como borrador (sin aprobacion); los demas, obsoletos.
    /// El original queda en el snapshot anterior como historial.
    pub async fn carry_drafts(&self, from_id: &str, to_id: &str) -> Result<usize, AppError> {
        if from_id == to_id {
            return Ok(0);
        }
        let from = self.snapshot(from_id).await?;
        let to = self.snapshot(to_id).await?;
        if from.pr != to.pr {
            return Err(invalid("Los snapshots son de PRs distintos."));
        }
        let existing: Vec<String> = self
            .store
            .list_drafts(to_id)
            .await?
            .into_iter()
            .filter_map(|d| d.carried_from)
            .collect();
        let mut carried = 0;
        for draft in self.store.list_drafts(from_id).await? {
            if !matches!(draft.status, DraftStatus::Pending | DraftStatus::Approved)
                || existing.contains(&draft.id)
            {
                continue;
            }
            let status = match (&draft.path, draft.line) {
                (Some(path), Some(line)) => {
                    let before = reviewlens_review::anchor_text(
                        &from,
                        path,
                        draft.side,
                        line,
                        draft.start_line,
                    );
                    let after = reviewlens_review::anchor_text(
                        &to,
                        path,
                        draft.side,
                        line,
                        draft.start_line,
                    );
                    if before.is_some() && before == after {
                        DraftStatus::Pending
                    } else {
                        DraftStatus::Obsolete
                    }
                }
                _ => DraftStatus::Pending,
            };
            let now = now_rfc3339();
            let copy = Draft {
                id: uuid::Uuid::new_v4().to_string(),
                snapshot_id: to_id.to_string(),
                status,
                version: 1,
                updated_at: now,
                remote_url: None,
                carried_from: Some(draft.id.clone()),
                ..draft
            };
            self.store.insert_draft(&copy).await?;
            carried += 1;
        }
        Ok(carried)
    }

    /// Vista previa exacta de un comentario individual.
    pub async fn preview_comment<G: GitHub>(
        &self,
        github: &G,
        draft_id: &str,
    ) -> Result<CommentPreview, AppError> {
        let (draft, snapshot, payload) = self.comment_payload(draft_id).await?;
        Ok(CommentPreview {
            draft_id: draft.id,
            repo: snapshot.pr.full_name(),
            number: snapshot.pr.number,
            head_sha: snapshot.meta.head_sha.clone(),
            identity: github.account().await?,
            payload: payload.json,
            payload_hash: payload.hash,
        })
    }

    async fn comment_payload(
        &self,
        draft_id: &str,
    ) -> Result<(Draft, Snapshot, reviewlens_review::Payload), AppError> {
        let draft = self.draft(draft_id).await?;
        if !matches!(
            draft.status,
            DraftStatus::Pending | DraftStatus::Approved | DraftStatus::Unconfirmed
        ) {
            return Err(invalid(
                "Ese borrador no se puede publicar en su estado actual.",
            ));
        }
        let snapshot = self.snapshot(&draft.snapshot_id).await?;
        let payload =
            reviewlens_review::build_comment_payload(&snapshot, &draft).map_err(|e| invalid(&e))?;
        Ok((draft, snapshot, payload))
    }

    /// Publica ahora un comentario confirmado. Nunca reintenta solo: un envio ambiguo
    /// queda sin confirmar y se reconcilia con GitHub antes de volver a enviarlo.
    pub async fn publish_comment<G: GitHub + ThreadSource>(
        &self,
        github: &G,
        draft_id: &str,
        confirmed_hash: &str,
    ) -> Result<Draft, AppError> {
        let (draft, snapshot, payload) = self.comment_payload(draft_id).await?;
        if payload.hash != confirmed_hash {
            return Err(invalid(
                "El comentario cambio desde la vista previa. Revisalo de nuevo antes de publicar.",
            ));
        }
        let remote_head = github.head_sha(&snapshot.pr).await?;
        if remote_head != snapshot.meta.head_sha {
            return Err(invalid(&format!(
                "El PR cambio (nuevo commit {}). Actualizalo antes de publicar.",
                short(&remote_head)
            )));
        }
        let identity = github.account().await?;
        if draft.status == DraftStatus::Unconfirmed
            && let Some(found) = find_remote_comment(github, &snapshot.pr, &identity, &draft).await
        {
            return self
                .mark_comment(draft, DraftStatus::Published, found.html_url)
                .await;
        }
        match github.post_comment(&snapshot.pr, &payload.json).await {
            Ok(created) => {
                self.mark_comment(draft, DraftStatus::Published, created.html_url)
                    .await
            }
            Err(e) if e.code == ErrorCode::Timeout => {
                match find_remote_comment(github, &snapshot.pr, &identity, &draft).await {
                    Some(found) => {
                        self.mark_comment(draft, DraftStatus::Published, found.html_url)
                            .await
                    }
                    None => {
                        self.mark_comment(draft, DraftStatus::Unconfirmed, None)
                            .await
                    }
                }
            }
            Err(e) => Err(e),
        }
    }

    async fn mark_comment(
        &self,
        draft: Draft,
        status: DraftStatus,
        remote_url: Option<String>,
    ) -> Result<Draft, AppError> {
        let version = draft.version;
        let done = Draft {
            status,
            remote_url,
            version: version + 1,
            updated_at: now_rfc3339(),
            ..draft
        };
        self.store.replace_draft(&done, version).await?;
        Ok(done)
    }

    pub async fn delete_draft(&self, draft_id: &str) -> Result<(), AppError> {
        let current = self.draft(draft_id).await?;
        if matches!(
            current.status,
            DraftStatus::Published | DraftStatus::Unconfirmed
        ) {
            return Err(invalid(
                "Ese comentario pudo publicarse; revisalo en GitHub.",
            ));
        }
        self.store.delete_draft(draft_id).await?;
        Ok(())
    }

    pub async fn list_drafts(&self, snapshot_id: &str) -> Result<Vec<Draft>, AppError> {
        self.store.list_drafts(snapshot_id).await
    }

    pub async fn draft_snapshot_id(&self, draft_id: &str) -> Result<String, AppError> {
        Ok(self.draft(draft_id).await?.snapshot_id)
    }

    async fn draft(&self, draft_id: &str) -> Result<Draft, AppError> {
        self.store
            .get_draft(draft_id)
            .await?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "El borrador no existe."))
    }

    /// Revisado significa inspeccionado por el humano, no correcto.
    pub async fn set_block_state(
        &self,
        snapshot_id: &str,
        block_id: &str,
        state: BlockState,
    ) -> Result<(), AppError> {
        let exists = self
            .store
            .get_analysis(snapshot_id)
            .await?
            .is_some_and(|a| a.blocks.iter().any(|b| b.id == block_id));
        if !exists {
            return Err(AppError::new(
                ErrorCode::NotFound,
                "El bloque no existe en el analisis actual.",
            ));
        }
        self.store
            .set_block_state(snapshot_id, block_id, state, &now_rfc3339())
            .await
    }

    /// Estado humano de un hallazgo del analisis actual (el agente nunca lo cambia).
    pub async fn set_finding_state(
        &self,
        snapshot_id: &str,
        finding_id: &str,
        state: FindingState,
    ) -> Result<(), AppError> {
        if !self.finding_ids(snapshot_id).await?.contains(finding_id) {
            return Err(AppError::new(
                ErrorCode::NotFound,
                "El hallazgo no existe en el analisis actual.",
            ));
        }
        self.store
            .set_finding_state(snapshot_id, finding_id, state, &now_rfc3339())
            .await
    }

    /// Estados de hallazgos que siguen en el analisis actual; los de ids que ya no existen
    /// (por reanalizar) se ignoran.
    pub async fn finding_states(&self, snapshot_id: &str) -> Result<Vec<FindingReview>, AppError> {
        let ids = self.finding_ids(snapshot_id).await?;
        Ok(self
            .store
            .finding_states(snapshot_id)
            .await?
            .into_iter()
            .filter(|r| ids.contains(&r.finding_id))
            .collect())
    }

    async fn finding_ids(
        &self,
        snapshot_id: &str,
    ) -> Result<std::collections::HashSet<String>, AppError> {
        Ok(self
            .store
            .get_analysis(snapshot_id)
            .await?
            .map(|a| {
                a.blocks
                    .into_iter()
                    .flat_map(|b| b.findings)
                    .map(|f| f.id)
                    .filter(|id| !id.is_empty())
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn block_states(&self, snapshot_id: &str) -> Result<Vec<BlockReview>, AppError> {
        self.store.block_states(snapshot_id).await
    }

    async fn pending_payload(
        &self,
        snapshot: &Snapshot,
        event: ReviewEvent,
        body: &str,
    ) -> Result<(Vec<Draft>, reviewlens_review::Payload), AppError> {
        let drafts: Vec<Draft> = self
            .store
            .list_drafts(&snapshot.id)
            .await?
            .into_iter()
            .filter(|d| d.status == DraftStatus::Approved)
            .collect();
        let payload = reviewlens_review::build_payload(snapshot, event, body, &drafts)
            .map_err(|e| invalid(&e))?;
        Ok((drafts, payload))
    }

    /// Lo que se publicara, exactamente, con identidad, repositorio y SHA.
    pub async fn preview_review<G: GitHub>(
        &self,
        github: &G,
        snapshot_id: &str,
        event: ReviewEvent,
        body: &str,
    ) -> Result<ReviewPreview, AppError> {
        let snapshot = self.snapshot(snapshot_id).await?;
        let (drafts, payload) = self.pending_payload(&snapshot, event, body).await?;
        let identity = github.account().await?;
        let mut warnings = Vec::new();
        if let Some(analysis) = self.store.get_analysis(snapshot_id).await? {
            let reviewed: Vec<String> = self
                .store
                .block_states(snapshot_id)
                .await?
                .into_iter()
                .filter(|s| s.state == BlockState::Reviewed)
                .map(|s| s.block_id)
                .collect();
            let pending = analysis
                .blocks
                .iter()
                .filter(|b| !reviewed.contains(&b.id))
                .count();
            if pending > 0 {
                warnings.push(format!("{pending} bloque(s) sin marcar como revisado(s)."));
            }
        }
        let unapproved = self
            .store
            .list_drafts(snapshot_id)
            .await?
            .iter()
            .filter(|d| d.status == DraftStatus::Pending)
            .count();
        if unapproved > 0 {
            warnings.push(format!(
                "{unapproved} borrador(es) sin aprobar no se incluyen en esta revision."
            ));
        }
        if identity.eq_ignore_ascii_case(&snapshot.meta.author) && event != ReviewEvent::Comment {
            warnings.push("GitHub no permite aprobar ni pedir cambios en tu propio PR.".into());
        }
        Ok(ReviewPreview {
            snapshot_id: snapshot.id.clone(),
            repo: snapshot.pr.full_name(),
            number: snapshot.pr.number,
            head_sha: snapshot.meta.head_sha.clone(),
            identity,
            event,
            body: payload.body,
            comments: drafts.into_iter().filter(|d| d.path.is_some()).collect(),
            payload: payload.json,
            payload_hash: payload.hash,
            warnings,
        })
    }

    /// Publica exactamente lo confirmado en la vista previa. Guarda el intento antes de
    /// enviarlo y nunca reintenta solo: un timeout se reconcilia consultando GitHub.
    pub async fn publish_review<G: GitHub>(
        &self,
        github: &G,
        snapshot_id: &str,
        event: ReviewEvent,
        body: &str,
        confirmed_hash: &str,
    ) -> Result<Publication, AppError> {
        let snapshot = self.snapshot(snapshot_id).await?;
        let previous = self.store.publications(snapshot_id).await?;
        if previous
            .iter()
            .any(|p| p.payload_hash == confirmed_hash && p.status == PublicationStatus::Published)
        {
            return Err(invalid("Esta revision ya se publico."));
        }
        let (drafts, payload) = self.pending_payload(&snapshot, event, body).await?;
        if payload.hash != confirmed_hash {
            return Err(invalid(
                "El contenido cambio desde la vista previa. Revisala de nuevo antes de publicar.",
            ));
        }
        let head = &snapshot.meta.head_sha;
        let remote_head = github.head_sha(&snapshot.pr).await?;
        if &remote_head != head {
            return Err(invalid(&format!(
                "El PR cambio (nuevo commit {}). Actualizalo y revisa de nuevo antes de publicar.",
                short(&remote_head)
            )));
        }

        // Un intento Desconocido con el mismo contenido pudo haber llegado: se verifica
        // antes de enviar de nuevo para no duplicar la review.
        if let Some(unknown) = previous
            .iter()
            .find(|p| p.payload_hash == payload.hash && p.status == PublicationStatus::Unknown)
            && let Some(review) =
                find_remote_review(github, &snapshot.pr, head, &payload.body).await
        {
            let mut publication = unknown.clone();
            publication.message = None;
            return self
                .finish_publication(github, &snapshot, head, publication, review, drafts)
                .await;
        }

        let mut publication = Publication {
            id: uuid::Uuid::new_v4().to_string(),
            snapshot_id: snapshot.id.clone(),
            payload_hash: payload.hash.clone(),
            event,
            status: PublicationStatus::Pending,
            remote_id: None,
            html_url: None,
            message: None,
            warnings: Vec::new(),
            created_at: now_rfc3339(),
        };
        self.store.save_publication(&publication).await?;

        let remote = match github.post_review(&snapshot.pr, &payload.json).await {
            Ok(review) => Some(review),
            Err(e) if e.code == ErrorCode::Timeout => {
                let found = find_remote_review(github, &snapshot.pr, head, &payload.body).await;
                if found.is_none() {
                    publication.status = PublicationStatus::Unknown;
                    publication.message = Some(
                        "No se pudo confirmar si la revision se publico. Revisa el PR en GitHub antes de intentarlo de nuevo."
                            .into(),
                    );
                }
                found
            }
            Err(e) => {
                publication.status = PublicationStatus::Failed;
                publication.message = Some(e.message);
                None
            }
        };

        if let Some(review) = remote {
            return self
                .finish_publication(github, &snapshot, head, publication, review, drafts)
                .await;
        }
        self.store.save_publication(&publication).await?;
        Ok(publication)
    }

    /// Marca publicada la revision y sus borradores, y avisa si el head cambio.
    async fn finish_publication<G: GitHub>(
        &self,
        github: &G,
        snapshot: &Snapshot,
        head: &str,
        mut publication: Publication,
        review: RemoteReview,
        drafts: Vec<Draft>,
    ) -> Result<Publication, AppError> {
        publication.status = PublicationStatus::Published;
        publication.remote_id = Some(review.id);
        // Publicar la revision final cuenta como revision completa de este commit.
        self.mark_snapshot_reviewed(&snapshot.id, None).await?;
        publication.html_url = review.html_url;
        for draft in drafts {
            let version = draft.version;
            let done = Draft {
                status: DraftStatus::Published,
                version: version + 1,
                updated_at: now_rfc3339(),
                ..draft
            };
            self.store.replace_draft(&done, version).await?;
        }
        match github.head_sha(&snapshot.pr).await {
            Ok(after) if after != head => publication.warnings.push(format!(
                "El PR recibio un nuevo commit ({}) durante la publicacion; la revision quedo sobre {}.",
                short(&after),
                short(head)
            )),
            Ok(_) => {}
            Err(_) => publication
                .warnings
                .push("No se pudo verificar el head despues de publicar.".into()),
        }
        self.store.save_publication(&publication).await?;
        Ok(publication)
    }

    /// Relacion con otro PR abierto cuya rama head es la base de este. Nunca falla: si no
    /// se puede comprobar, el estado es Desconocido con el motivo.
    pub async fn stack<S: StackSource>(&self, source: &S, snapshot_id: &str) -> StackInfo {
        let snapshot = match self.snapshot(snapshot_id).await {
            Ok(s) => s,
            Err(e) => {
                return StackInfo {
                    status: StackStatus::Unknown,
                    base_ref: String::new(),
                    base_sha: String::new(),
                    parent: None,
                    sha_matches: false,
                    note: Some(e.message),
                };
            }
        };
        let mut info = StackInfo {
            status: StackStatus::Unknown,
            base_ref: snapshot.meta.base_ref_name.clone(),
            base_sha: snapshot.meta.base_sha.clone(),
            parent: None,
            sha_matches: false,
            note: None,
        };
        match source
            .prs_with_head(&snapshot.pr, &snapshot.meta.base_ref_name)
            .await
        {
            Err(e) => {
                info.note = Some(format!(
                    "No se pudo comprobar si depende de otro PR: {}",
                    e.message
                ))
            }
            Ok(found) if found.is_empty() => info.status = StackStatus::Independent,
            Ok(found) if found.len() > 1 => {
                let list: Vec<String> = found.iter().map(|p| format!("#{}", p.number)).collect();
                info.note = Some(format!(
                    "Varios PRs abiertos usan la rama {} ({}); no se puede saber de cual depende.",
                    info.base_ref,
                    list.join(", ")
                ));
            }
            Ok(mut found) => {
                let parent = found.remove(0);
                info.status = StackStatus::Dependent;
                info.sha_matches = parent.head_sha == info.base_sha;
                if !info.sha_matches {
                    info.note = Some(format!(
                        "El PR #{} esta en {} y la base de esta revision es {}: el padre recibio commits o la base esta desactualizada.",
                        parent.number,
                        short(&parent.head_sha),
                        short(&info.base_sha)
                    ));
                }
                info.parent = Some(parent);
            }
        }
        info
    }

    /// Conversaciones existentes del PR en GitHub, agrupadas en hilos.
    pub async fn threads<T: ThreadSource>(
        &self,
        source: &T,
        snapshot_id: &str,
    ) -> Result<ThreadList, AppError> {
        let snapshot = self.snapshot(snapshot_id).await?;
        let threads = group_threads(source.list_review_comments(&snapshot.pr).await?);
        // Sin estado de resolucion la conversacion sigue siendo util: se muestra con aviso.
        match source.thread_states(&snapshot.pr).await {
            Ok(states) => Ok(ThreadList {
                threads: apply_thread_states(threads, &states),
                warning: None,
            }),
            Err(e) => Ok(ThreadList {
                threads,
                warning: Some(format!(
                    "No se pudo leer si los hilos estan resueltos: {}",
                    e.message
                )),
            }),
        }
    }

    /// Resuelve o reabre un hilo segun su estado actual en GitHub, no el de la interfaz.
    /// La interfaz confirma identidad y accion antes de llamar.
    pub async fn set_thread_resolved<T: ThreadSource>(
        &self,
        source: &T,
        snapshot_id: &str,
        root_id: u64,
        resolved: bool,
    ) -> Result<ThreadState, AppError> {
        let snapshot = self.snapshot(snapshot_id).await?;
        let states = source.thread_states(&snapshot.pr).await?;
        let mut state = states
            .into_iter()
            .find(|s| s.root_id == root_id)
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::NotFound,
                    "El hilo ya no existe en GitHub. Recarga las conversaciones.",
                )
            })?;
        if state.resolved == resolved {
            return Ok(state);
        }
        let allowed = if resolved {
            state.can_resolve
        } else {
            state.can_unresolve
        };
        if !allowed {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                if resolved {
                    "Tu cuenta no tiene permiso para resolver este hilo."
                } else {
                    "Tu cuenta no tiene permiso para reabrir este hilo."
                },
            ));
        }
        state.resolved = source.set_thread_resolved(&state.node_id, resolved).await?;
        Ok(state)
    }

    /// Responde un hilo. La interfaz confirma identidad y texto antes de llamar.
    pub async fn reply_thread<T: ThreadSource>(
        &self,
        source: &T,
        snapshot_id: &str,
        comment_id: u64,
        body: &str,
    ) -> Result<RemoteComment, AppError> {
        let snapshot = self.snapshot(snapshot_id).await?;
        let body = clean_body(body)?;
        source.reply_comment(&snapshot.pr, comment_id, &body).await
    }

    /// Consulta la bandeja en todas las cuentas de gh y guarda el resultado para usarlo
    /// sin red. Un fallo parcial no descarta lo demas: queda como aviso.
    pub async fn sync_inbox<S: InboxSource>(
        &self,
        source: &S,
        now: &str,
    ) -> Result<Inbox, AppError> {
        let accounts = source.accounts().await?;
        let mut found: Vec<CachedEntry> = Vec::new();
        let mut warnings = Vec::new();
        for account in &accounts {
            for scope in InboxScope::ALL {
                let items = match source.search(account, scope).await {
                    Ok(items) => items,
                    Err(e) => {
                        warnings.push(format!(
                            "No se pudo consultar {} con la cuenta {}: {}",
                            scope.label(),
                            account.login,
                            e.message
                        ));
                        continue;
                    }
                };
                if items.len() >= INBOX_SEARCH_LIMIT {
                    warnings.push(format!(
                        "La consulta {} de {} devolvio {INBOX_SEARCH_LIMIT} PRs: puede haber mas.",
                        scope.label(),
                        account.login
                    ));
                }
                for item in items {
                    let existing = found.iter_mut().find(|e| {
                        e.item.number == item.number
                            && e.item.owner.eq_ignore_ascii_case(&item.owner)
                            && e.item.repo.eq_ignore_ascii_case(&item.repo)
                    });
                    match existing {
                        Some(entry) => {
                            if !entry.reasons.contains(&scope) {
                                entry.reasons.push(scope);
                            }
                        }
                        None => found.push(CachedEntry {
                            item,
                            reasons: vec![scope],
                            account: account.login.clone(),
                        }),
                    }
                }
            }
        }
        for entry in &mut found {
            entry
                .reasons
                .sort_by_key(|r| InboxScope::ALL.iter().position(|a| a == r));
        }
        found.sort_by(|a, b| b.item.updated_at.cmp(&a.item.updated_at));
        // El head solo importa para comparar con una revision completa: se consulta solo ahi.
        for entry in &mut found {
            let pr = PrRef {
                owner: entry.item.owner.clone(),
                repo: entry.item.repo.clone(),
                number: entry.item.number,
            };
            if self.store.latest_checkpoint(&pr).await?.is_some() {
                entry.item.head_sha = source
                    .head_sha(&entry.account, &pr.owner, &pr.repo, pr.number)
                    .await
                    .ok()
                    .flatten();
            }
        }
        let cache = CachedInbox {
            entries: found,
            synced_at: Some(now.to_string()),
            warnings,
        };
        let json = serde_json::to_string(&cache)
            .map_err(|e| AppError::new(ErrorCode::Internal, e.to_string()))?;
        self.store.set_setting(INBOX_SETTING, &json).await?;
        self.inbox().await
    }

    pub async fn sync_inbox_now<S: InboxSource>(&self, source: &S) -> Result<Inbox, AppError> {
        self.sync_inbox(source, &now_rfc3339()).await
    }

    /// Ultima bandeja sincronizada, con el estado local recalculado. No usa la red.
    pub async fn inbox(&self) -> Result<Inbox, AppError> {
        let cache: CachedInbox = match self.store.get_setting(INBOX_SETTING).await? {
            Some(json) => serde_json::from_str(&json).unwrap_or_default(),
            None => CachedInbox::default(),
        };
        let recent = self.store.list_recent(u32::MAX).await?;
        let mut entries = Vec::with_capacity(cache.entries.len());
        for cached in cache.entries {
            let item = cached.item;
            let snapshot = recent.iter().find(|s| {
                s.number == item.number
                    && s.owner.eq_ignore_ascii_case(&item.owner)
                    && s.repo.eq_ignore_ascii_case(&item.repo)
            });
            let local_state = match snapshot {
                None => LocalReviewState::New,
                Some(_) => {
                    let pr = PrRef {
                        owner: item.owner.clone(),
                        repo: item.repo.clone(),
                        number: item.number,
                    };
                    match self.store.latest_checkpoint(&pr).await? {
                        None => LocalReviewState::InProgress,
                        // Con el head remoto se compara el commit: tus propios comentarios
                        // tambien cambian la fecha de actualizacion del PR.
                        Some(cp) => match &item.head_sha {
                            Some(head) if *head == cp.head_sha => LocalReviewState::Reviewed,
                            Some(_) => LocalReviewState::UpdatedSinceReview,
                            None if is_after(&item.updated_at, &cp.reviewed_at) => {
                                LocalReviewState::UpdatedSinceReview
                            }
                            None => LocalReviewState::Reviewed,
                        },
                    }
                }
            };
            entries.push(InboxEntry {
                snapshot_id: snapshot.map(|s| s.id.clone()),
                item,
                reasons: cached.reasons,
                account: cached.account,
                local_state,
            });
        }
        Ok(Inbox {
            entries,
            synced_at: cache.synced_at,
            warnings: cache.warnings,
        })
    }

    /// Cuenta de gh elegida para un repositorio (None: la activa de gh).
    pub async fn repo_account(&self, owner: &str, repo: &str) -> Result<Option<String>, AppError> {
        Ok(self
            .store
            .get_setting(&account_key(owner, repo))
            .await?
            .filter(|v| !v.is_empty()))
    }

    pub async fn set_repo_account(
        &self,
        owner: &str,
        repo: &str,
        login: Option<&str>,
    ) -> Result<(), AppError> {
        if let Some(login) = login {
            reviewlens_github::validate_login(login)?;
        }
        self.store
            .set_setting(&account_key(owner, repo), login.unwrap_or_default())
            .await
    }

    /// Imagenes de la descripcion del PR como data URLs. Usa la cuenta de gh del repo para
    /// obtener los enlaces firmados de las imagenes privadas; solo descarga de GitHub.
    pub async fn pr_images(
        &self,
        snapshot_id: &str,
        sources: Vec<String>,
    ) -> Result<Vec<reviewlens_core::PrImage>, AppError> {
        use reviewlens_github::images::{fetch_data_url, html_image_sources, signed_url_for};
        const MAX_IMAGES: usize = 20;
        let snapshot = self.snapshot(snapshot_id).await?;
        let signed = match self.gh_for(&snapshot.pr.owner, &snapshot.pr.repo).await {
            Ok(gh) => gh
                .pull_body_html(&snapshot.pr)
                .await
                .map(|html| html_image_sources(&html))
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        let mut out = Vec::new();
        for src in sources.into_iter().take(MAX_IMAGES) {
            let result = match signed_url_for(&src, &signed) {
                Some(url) => fetch_data_url(&url).await.map_err(|e| e.message),
                None => Err("La imagen no es de GitHub; abrela en el navegador.".to_string()),
            };
            out.push(match result {
                Ok(data) => reviewlens_core::PrImage {
                    src,
                    data_url: Some(data),
                    error: None,
                },
                Err(error) => reviewlens_core::PrImage {
                    src,
                    data_url: None,
                    error: Some(error),
                },
            });
        }
        Ok(out)
    }

    /// Cliente gh para un repositorio, con su cuenta elegida si la hay.
    pub async fn gh_for(&self, owner: &str, repo: &str) -> Result<reviewlens_github::Gh, AppError> {
        let gh = reviewlens_github::Gh::locate()?;
        match self.repo_account(owner, repo).await? {
            Some(login) => gh.with_account(&login),
            None => Ok(gh),
        }
    }

    pub async fn retention_days(&self) -> Result<u32, AppError> {
        Ok(self
            .store
            .get_setting(RETENTION_SETTING)
            .await?
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_RETENTION_DAYS))
    }

    /// Dias que se conservan las refs de PRs cerrados: de 1 a 365.
    pub async fn set_retention_days(&self, days: u32) -> Result<(), AppError> {
        if !(1..=365).contains(&days) {
            return Err(invalid("La retencion debe estar entre 1 y 365 dias."));
        }
        self.store
            .set_setting(RETENTION_SETTING, &days.to_string())
            .await
    }

    /// Mantenimiento al iniciar, sin bloquear la interfaz. Los errores no detienen la app.
    pub async fn startup_maintenance(&self) {
        let days = self
            .retention_days()
            .await
            .unwrap_or(DEFAULT_RETENTION_DAYS);
        match self.cleanup_refs(&now_rfc3339(), days).await {
            Ok(0) => {}
            Ok(n) => log::info!("limpieza de refs: {n} PR(s) liberados"),
            Err(e) => log::warn!("limpieza de refs fallo: {:?}", e.code),
        }
    }

    /// Libera refs propias que ya no sirven: PRs cerrados o integrados hace mas de
    /// `retention_days` (segun su ultimo snapshot) y PRs sin snapshots (huerfanas).
    /// Nunca toca ramas ni tags del usuario. Devuelve cuantos PRs se limpiaron.
    pub async fn cleanup_refs(&self, now: &str, retention_days: u32) -> Result<usize, AppError> {
        use time::OffsetDateTime;
        use time::format_description::well_known::Rfc3339;
        let now =
            OffsetDateTime::parse(now, &Rfc3339).map_err(|_| invalid("Fecha actual invalida."))?;
        let cutoff = now - time::Duration::days(i64::from(retention_days));
        let latest = self.store.list_recent(u32::MAX).await?;
        let mut cleaned = 0;
        for (owner, repo, path) in self.store.linked_repos().await? {
            let git = match GitRepo::open(Path::new(&path)).await {
                Ok(git) => git,
                Err(e) => {
                    log::warn!("limpieza de refs: se omite {owner}/{repo}: {:?}", e.code);
                    continue;
                }
            };
            let numbers = match git.own_pr_numbers().await {
                Ok(numbers) => numbers,
                Err(e) => {
                    log::warn!(
                        "limpieza de refs: no se listaron refs de {owner}/{repo}: {:?}",
                        e.code
                    );
                    continue;
                }
            };
            for number in numbers {
                let summary = latest.iter().find(|s| {
                    s.number == number
                        && s.owner.eq_ignore_ascii_case(&owner)
                        && s.repo.eq_ignore_ascii_case(&repo)
                });
                let expired = match summary {
                    None => true,
                    Some(s) => {
                        matches!(s.state.as_str(), "CLOSED" | "MERGED")
                            && OffsetDateTime::parse(&s.imported_at, &Rfc3339)
                                .is_ok_and(|at| at < cutoff)
                    }
                };
                if expired {
                    match git.delete_pr_refs(number).await {
                        Ok(_) => cleaned += 1,
                        Err(e) => log::warn!(
                            "limpieza de refs: fallo en {owner}/{repo}#{number}: {:?}",
                            e.code
                        ),
                    }
                }
            }
        }
        Ok(cleaned)
    }

    /// Al iniciar: un intento que quedo Pendiente no se sabe si llego a GitHub.
    pub async fn recover_publications(&self) -> Result<usize, AppError> {
        let stuck = self
            .store
            .publications_with_status(&PublicationStatus::Pending)
            .await?;
        for mut publication in stuck.iter().cloned() {
            publication.status = PublicationStatus::Unknown;
            publication.message = Some(
                "La app se cerro durante la publicacion. Se verificara contra GitHub antes de reintentar."
                    .into(),
            );
            self.store.save_publication(&publication).await?;
        }
        Ok(stuck.len())
    }

    pub async fn publications(&self, snapshot_id: &str) -> Result<Vec<Publication>, AppError> {
        self.store.publications(snapshot_id).await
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
        repo.pin_head(snapshot.pr.number, &snapshot.meta.head_sha)
            .await?;
        snapshot.merge_base = Some(
            repo.merge_base(&snapshot.meta.base_sha, &snapshot.meta.head_sha)
                .await?,
        );
        self.store.save_snapshot(&mut snapshot).await?;
        Ok(snapshot)
    }

    /// Ultima revision completa del PR de este snapshot, si existe.
    pub async fn last_review_checkpoint(
        &self,
        snapshot_id: &str,
    ) -> Result<Option<Checkpoint>, AppError> {
        let snapshot = self.snapshot(snapshot_id).await?;
        self.store.latest_checkpoint(&snapshot.pr).await
    }

    /// Marca el snapshot como revisado por completo (solo por accion explicita) y libera
    /// las refs propias de heads anteriores, que ya no se usan para calcular deltas.
    pub async fn mark_snapshot_reviewed(
        &self,
        snapshot_id: &str,
        identity: Option<String>,
    ) -> Result<Checkpoint, AppError> {
        let snapshot = self.snapshot(snapshot_id).await?;
        let checkpoint = Checkpoint {
            id: uuid::Uuid::new_v4().to_string(),
            snapshot_id: snapshot.id.clone(),
            head_sha: snapshot.meta.head_sha.clone(),
            base_sha: snapshot.meta.base_sha.clone(),
            merge_base: snapshot.merge_base.clone(),
            diff_hash: snapshot.diff_hash.clone(),
            identity,
            reviewed_at: now_rfc3339(),
        };
        self.store
            .save_checkpoint(&snapshot.pr, &checkpoint)
            .await?;
        if let Some(repo) = self.linked_repo(&snapshot).await? {
            let keep = self.store.heads_since(&snapshot.pr, &snapshot.id).await?;
            let number = snapshot.pr.number;
            for sha in repo.pinned_heads(number).await.unwrap_or_default() {
                if !keep.contains(&sha) {
                    // Si falla, la ref queda y se reintenta en el proximo checkpoint.
                    let _ = repo.unpin_head(number, &sha).await;
                }
            }
        }
        Ok(checkpoint)
    }

    /// Cambios desde el ultimo checkpoint del PR. Delta manual: no reagrupa ni analiza.
    pub async fn review_delta(&self, snapshot_id: &str) -> Result<ReviewDelta, AppError> {
        let current = self.snapshot(snapshot_id).await?;
        let mut delta = ReviewDelta {
            mode: DeltaMode::Full,
            checkpoint: None,
            snapshot_id: current.id.clone(),
            files: current.files.clone(),
            unchanged_paths: Vec::new(),
            removed_paths: Vec::new(),
            warnings: Vec::new(),
        };
        let Some(checkpoint) = self.store.latest_checkpoint(&current.pr).await? else {
            delta.warnings.push(
                "Aun no marcaste una revision completa de este PR: se muestra el diff completo."
                    .into(),
            );
            return Ok(delta);
        };
        delta.checkpoint = Some(checkpoint.clone());
        if checkpoint.head_sha == current.meta.head_sha && checkpoint.diff_hash == current.diff_hash
        {
            delta.mode = DeltaMode::Same;
            delta.files.clear();
            return Ok(delta);
        }

        let previous = self.snapshot(&checkpoint.snapshot_id).await?;
        let comparison = compare_patches(&previous.files, &current.files);
        delta.unchanged_paths = comparison.unchanged;
        delta.removed_paths = comparison.removed;

        if previous.meta.base_ref_name != current.meta.base_ref_name {
            delta.warnings.push(format!(
                "La rama destino cambio ({} -> {}): se muestra el diff completo.",
                previous.meta.base_ref_name, current.meta.base_ref_name
            ));
            return Ok(delta);
        }
        let (Some(old_base), Some(new_base)) = (&checkpoint.merge_base, &current.merge_base) else {
            delta.warnings.push(
                "No se conoce el merge-base: vincula el repositorio y descarga los commits para ver solo lo nuevo. Se muestra el diff completo."
                    .into(),
            );
            return Ok(delta);
        };
        if old_base != new_base {
            delta.mode = DeltaMode::Interdiff;
            delta.files = comparison.changed;
            delta.warnings.push(
                "La base del PR cambio (rebase o merge de la rama destino): se comparan los cambios del PR archivo por archivo. Revisa el diff completo si algo no cuadra."
                    .into(),
            );
            return Ok(delta);
        }

        let old_head = &checkpoint.head_sha;
        let new_head = &current.meta.head_sha;
        let repo = match self.linked_repo(&current).await? {
            Some(repo)
                if matches!(repo.has_commit(old_head).await, Ok(true))
                    && matches!(repo.has_commit(new_head).await, Ok(true)) =>
            {
                repo
            }
            _ => {
                delta.warnings.push(
                    "Descarga los commits del PR para ver solo lo nuevo desde tu ultima revision. Se muestra el diff completo."
                        .into(),
                );
                return Ok(delta);
            }
        };
        let bytes = repo.diff_commits(old_head, new_head).await?;
        match reviewlens_diff::parse(&bytes) {
            Ok(files) => {
                delta.mode = DeltaMode::Head;
                delta.files = files;
            }
            Err(_) => {
                delta.warnings.push(
                    "No se pudo leer el delta entre commits. Se muestra el diff completo.".into(),
                );
                return Ok(delta);
            }
        }
        if !repo.is_ancestor(old_head, new_head).await.unwrap_or(true) {
            delta.warnings.push(format!(
                "El PR tuvo un force-push: la historia quedo reescrita desde tu ultima revision ({}). El delta compara ambos heads directamente.",
                short(old_head)
            ));
        }
        Ok(delta)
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

    /// Metodo o clase que contiene `line` en un lado del archivo, leido por SHA.
    pub async fn symbol_context(
        &self,
        snapshot_id: &str,
        file_index: u32,
        side: Side,
        line: u32,
        kind: Option<CodeSymbolKind>,
    ) -> Result<SymbolContext, AppError> {
        let empty = SymbolContext {
            symbol: None,
            context: None,
        };
        let snapshot = self.snapshot(snapshot_id).await?;
        let file = usize::try_from(file_index)
            .ok()
            .and_then(|i| snapshot.files.get(i))
            .ok_or_else(|| invalid("El archivo no pertenece a esta revision."))?;
        let Some((sha, path)) = context_target(&snapshot, file, side) else {
            return Ok(empty);
        };
        let Some(lang) = reviewlens_symbols::Lang::from_path(path) else {
            return Ok(empty);
        };
        let repo = self.require_repo(&snapshot).await?;
        if !repo.has_commit(sha).await? {
            return Err(invalid(DOWNLOAD_HINT));
        }
        let bytes = repo.read_blob(sha, path).await?;
        let Ok(source) = std::str::from_utf8(&bytes) else {
            return Ok(empty);
        };
        use reviewlens_symbols::SymbolKind as K;
        let want = kind.map(|k| match k {
            CodeSymbolKind::Method => K::Method,
            CodeSymbolKind::Class => K::Class,
            CodeSymbolKind::Module => K::Module,
        });
        let Some(found) = reviewlens_symbols::enclosing(lang, source, line, want) else {
            return Ok(empty);
        };
        let symbol = CodeSymbol {
            kind: match found.kind {
                K::Method => CodeSymbolKind::Method,
                K::Class => CodeSymbolKind::Class,
                K::Module => CodeSymbolKind::Module,
            },
            name: found.name,
            start_line: found.start_line,
            end_line: found.end_line,
        };
        let end = symbol
            .end_line
            .min(symbol.start_line.saturating_add(MAX_CONTEXT_LINES - 1));
        let context = repo.code_context(sha, path, symbol.start_line, end).await?;
        Ok(SymbolContext {
            symbol: Some(symbol),
            context: Some(context),
        })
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

const INBOX_SETTING: &str = "inbox_cache";
const INBOX_SEARCH_LIMIT: usize = 100;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct CachedInbox {
    entries: Vec<CachedEntry>,
    synced_at: Option<String>,
    warnings: Vec<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct CachedEntry {
    item: reviewlens_core::InboxItem,
    reasons: Vec<InboxScope>,
    account: String,
}

/// `a` es posterior a `b` (RFC 3339). Si alguna fecha es ilegible, compara el texto.
fn is_after(a: &str, b: &str) -> bool {
    use time::OffsetDateTime;
    use time::format_description::well_known::Rfc3339;
    match (
        OffsetDateTime::parse(a, &Rfc3339),
        OffsetDateTime::parse(b, &Rfc3339),
    ) {
        (Ok(a), Ok(b)) => a > b,
        _ => a > b,
    }
}

fn account_key(owner: &str, repo: &str) -> String {
    format!(
        "gh_account:{}/{}",
        owner.to_lowercase(),
        repo.to_lowercase()
    )
}

/// Dias que se conservan las refs de un PR cerrado o integrado.
const DEFAULT_RETENTION_DAYS: u32 = 30;
const RETENTION_SETTING: &str = "refs_retention_days";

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

fn clean_body(body: &str) -> Result<String, AppError> {
    let body = body.trim();
    if body.is_empty() || body.chars().count() > reviewlens_review::MAX_COMMENT_CHARS {
        return Err(invalid("El comentario esta vacio o es demasiado largo."));
    }
    Ok(body.to_string())
}

fn conflict() -> AppError {
    AppError::new(
        ErrorCode::Conflict,
        "El borrador cambio en otra parte. Recarga y vuelve a editar.",
    )
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// Comentario ya publicado por `identity` con el mismo anclaje y texto, si existe.
async fn find_remote_comment<G: ThreadSource>(
    github: &G,
    pr: &PrRef,
    identity: &str,
    draft: &Draft,
) -> Option<RemoteComment> {
    let comments = github.list_review_comments(pr).await.ok()?;
    comments.into_iter().find(|c| {
        c.in_reply_to.is_none()
            && c.author.eq_ignore_ascii_case(identity)
            && Some(&c.path) == draft.path.as_ref()
            && c.line == draft.line
            && c.body.trim() == draft.body.trim()
    })
}

/// Busca en GitHub una review con el mismo autor, commit y cuerpo.
async fn find_remote_review<G: GitHub>(
    github: &G,
    pr: &PrRef,
    head: &str,
    body: &str,
) -> Option<RemoteReview> {
    let identity = github.account().await.ok();
    github.list_reviews(pr).await.ok().and_then(|reviews| {
        reviews.into_iter().find(|r| {
            r.commit_id == head
                && r.body == body
                && identity
                    .as_ref()
                    .is_none_or(|me| r.user.eq_ignore_ascii_case(me))
        })
    })
}

struct PatchComparison {
    changed: Vec<FileChange>,
    unchanged: Vec<String>,
    removed: Vec<String>,
}

/// Compara los parches del PR archivo por archivo: mismas rutas, estado y lineas
/// agregadas/eliminadas. Ignora numeros de linea y contexto, que cambian con un rebase.
fn compare_patches(previous: &[FileChange], current: &[FileChange]) -> PatchComparison {
    fn signature(file: &FileChange) -> impl PartialEq + '_ {
        let lines: Vec<(bool, &str)> = file
            .hunks
            .iter()
            .flat_map(|h| &h.lines)
            .filter(|l| l.kind != LineKind::Context)
            .map(|l| (l.kind == LineKind::Add, l.content.as_str()))
            .collect();
        (
            file.status,
            file.old_path.as_deref(),
            file.new_path.as_deref(),
            file.binary,
            file.mode_change.as_deref(),
            lines,
        )
    }
    let mut comparison = PatchComparison {
        changed: Vec::new(),
        unchanged: Vec::new(),
        removed: Vec::new(),
    };
    for file in current {
        let path = file.display_path();
        let same = previous
            .iter()
            .find(|p| p.display_path() == path)
            .is_some_and(|p| signature(p) == signature(file));
        if same {
            comparison.unchanged.push(path.to_string());
        } else {
            comparison.changed.push(file.clone());
        }
    }
    for file in previous {
        let path = file.display_path();
        if !current.iter().any(|c| c.display_path() == path) {
            comparison.removed.push(path.to_string());
        }
    }
    comparison
}

/// Ayuda para configurar un agente: valida la pregunta, acota el historial y reenvia el
/// texto parcial. El runner corre sin acceso a codigo ni a comandos.
pub async fn agent_setup_help<R: ChatRunner>(
    target: &reviewlens_core::AgentInfo,
    os: &str,
    history: &[reviewlens_core::SetupTurn],
    question: &str,
    runner: &mut R,
    on_delta: &mut (dyn FnMut(String) + Send),
) -> Result<String, AppError> {
    let question = question.trim();
    if question.is_empty() || question.chars().count() > MAX_QUESTION_CHARS {
        return Err(invalid("La pregunta esta vacia o es demasiado larga."));
    }
    let recent = &history[history.len().saturating_sub(SETUP_HISTORY_TURNS)..];
    let prompt = reviewlens_analysis::setup::build_setup_prompt(target, os, recent, question);
    runner.run(prompt, on_delta, &mut |_, _| {}).await
}

/// Turnos previos que se envian al ayudante de configuracion.
pub const SETUP_HISTORY_TURNS: usize = 12;
