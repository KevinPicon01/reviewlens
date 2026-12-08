//! Servicios de aplicacion de ReviewLens.
//!
//! Orquestan storage, Git, GitHub y el agente. No dependen de Tauri: la capa de escritorio
//! solo traduce comandos IPC a estas llamadas.

use std::path::Path;

use reviewlens_core::{
    AppError, CodeContext, ErrorCode, Side, Snapshot, WorkspaceStatus, context_target,
};
use reviewlens_git::GitRepo;
use reviewlens_storage::Store;

/// Maximo de lineas por solicitud de contexto.
pub const MAX_CONTEXT_LINES: u32 = 2000;

#[derive(Debug, Clone)]
pub struct App {
    store: Store,
}

impl App {
    pub fn new(store: Store) -> Self {
        Self { store }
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
