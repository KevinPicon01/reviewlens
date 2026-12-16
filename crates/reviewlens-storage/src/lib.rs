//! Persistencia SQLite de ReviewLens.
//!
//! WAL con `busy_timeout`, foreign keys activas, migraciones embebidas y archivo con
//! permisos 0600. No guarda tokens ni credenciales.

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use reviewlens_core::{
    Analysis, AppError, BlockReview, BlockState, ChatMessage, ChatSession, Checkpoint, Draft,
    ErrorCode, PrRef, Publication, PublicationStatus, Snapshot, SnapshotSummary,
};
use reviewlens_core::{FindingReview, FindingState};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, Clone)]
pub struct Store {
    pool: SqlitePool,
}

impl Store {
    pub async fn open(path: &Path) -> Result<Self, AppError> {
        let url = format!("sqlite://{}", path.display());
        let options = SqliteConnectOptions::from_str(&url)
            .map_err(db_error)?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(5))
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .map_err(db_error)?;
        restrict_permissions(path);
        MIGRATOR
            .run(&pool)
            .await
            .map_err(|e| AppError::new(ErrorCode::Internal, format!("Migracion fallida: {e}")))?;
        Ok(Self { pool })
    }

    /// Guarda el snapshot y le asigna `id`. Si ya existe uno con el mismo PR, head y hash
    /// de diff, reutiliza su id (los snapshots son inmutables); solo completa el
    /// merge-base si antes no se conocia.
    pub async fn save_snapshot(&self, snapshot: &mut Snapshot) -> Result<(), AppError> {
        let (owner, repo) = (
            snapshot.pr.owner.to_lowercase(),
            snapshot.pr.repo.to_lowercase(),
        );
        let existing = sqlx::query(
            "SELECT id, merge_base FROM snapshots WHERE owner = ? AND repo = ? AND number = ? AND head_sha = ? AND diff_hash = ?",
        )
        .bind(&owner)
        .bind(&repo)
        .bind(snapshot.pr.number)
        .bind(&snapshot.meta.head_sha)
        .bind(&snapshot.diff_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?;

        if let Some(row) = existing {
            let id: String = row.get("id");
            let stored_merge_base: Option<String> = row.get("merge_base");
            snapshot.id = id.clone();
            if stored_merge_base.is_none() && snapshot.merge_base.is_some() {
                let payload = to_payload(snapshot)?;
                sqlx::query("UPDATE snapshots SET merge_base = ?, payload = ? WHERE id = ?")
                    .bind(&snapshot.merge_base)
                    .bind(payload)
                    .bind(&id)
                    .execute(&self.pool)
                    .await
                    .map_err(db_error)?;
            } else if let Some(stored) = self.get_snapshot(&id).await? {
                *snapshot = stored;
            }
            return Ok(());
        }

        snapshot.id = uuid::Uuid::new_v4().to_string();
        let payload = to_payload(snapshot)?;
        sqlx::query(
            "INSERT INTO snapshots (id, owner, repo, number, base_sha, head_sha, diff_hash, merge_base, title, author, state, imported_at, payload) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&snapshot.id)
        .bind(&owner)
        .bind(&repo)
        .bind(snapshot.pr.number)
        .bind(&snapshot.meta.base_sha)
        .bind(&snapshot.meta.head_sha)
        .bind(&snapshot.diff_hash)
        .bind(&snapshot.merge_base)
        .bind(&snapshot.meta.title)
        .bind(&snapshot.meta.author)
        .bind(&snapshot.meta.state)
        .bind(&snapshot.imported_at)
        .bind(payload)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    pub async fn get_snapshot(&self, id: &str) -> Result<Option<Snapshot>, AppError> {
        let row = sqlx::query("SELECT payload FROM snapshots WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        row.map(|r| {
            let payload: String = r.get("payload");
            serde_json::from_str(&payload).map_err(|e| {
                AppError::new(
                    ErrorCode::Internal,
                    format!("Snapshot guardado ilegible: {e}"),
                )
            })
        })
        .transpose()
    }

    /// Ultimo snapshot de cada PR, del mas reciente al mas antiguo.
    pub async fn list_recent(&self, limit: u32) -> Result<Vec<SnapshotSummary>, AppError> {
        let rows = sqlx::query(
            "SELECT s.id, s.owner, s.repo, s.number, s.title, s.author, s.state, s.head_sha, s.imported_at \
             FROM snapshots s \
             WHERE s.imported_at = (SELECT MAX(t.imported_at) FROM snapshots t \
                                    WHERE t.owner = s.owner AND t.repo = s.repo AND t.number = s.number) \
             ORDER BY s.imported_at DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(rows
            .into_iter()
            .map(|r| SnapshotSummary {
                id: r.get("id"),
                owner: r.get("owner"),
                repo: r.get("repo"),
                number: r.get::<u32, _>("number"),
                title: r.get("title"),
                author: r.get("author"),
                state: r.get("state"),
                head_sha: r.get("head_sha"),
                imported_at: r.get("imported_at"),
            })
            .collect())
    }

    pub async fn set_repo_path(&self, owner: &str, repo: &str, path: &str) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO repositories (owner, name, local_path) VALUES (?, ?, ?) \
             ON CONFLICT (owner, name) DO UPDATE SET local_path = excluded.local_path, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
        )
        .bind(owner.to_lowercase())
        .bind(repo.to_lowercase())
        .bind(path)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    /// Repositorios vinculados: (owner, repo, ruta local), claves en minusculas.
    pub async fn linked_repos(&self) -> Result<Vec<(String, String, String)>, AppError> {
        let rows =
            sqlx::query("SELECT owner, name, local_path FROM repositories ORDER BY owner, name")
                .fetch_all(&self.pool)
                .await
                .map_err(db_error)?;
        Ok(rows
            .iter()
            .map(|r| (r.get("owner"), r.get("name"), r.get("local_path")))
            .collect())
    }

    pub async fn repo_path(&self, owner: &str, repo: &str) -> Result<Option<String>, AppError> {
        let row = sqlx::query("SELECT local_path FROM repositories WHERE owner = ? AND name = ?")
            .bind(owner.to_lowercase())
            .bind(repo.to_lowercase())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(row.map(|r| r.get("local_path")))
    }

    pub async fn foreign_keys_enabled(&self) -> Result<bool, AppError> {
        let row = sqlx::query("PRAGMA foreign_keys")
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(row.get::<i64, _>(0) == 1)
    }

    /// Guarda el analisis en una transaccion, reemplazando el anterior del snapshot.
    pub async fn save_analysis(&self, analysis: &Analysis) -> Result<(), AppError> {
        let payload = to_json(analysis)?;
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        sqlx::query("DELETE FROM analyses WHERE snapshot_id = ?")
            .bind(&analysis.snapshot_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query(
            "INSERT INTO analyses (snapshot_id, adapter, prompt_version, created_at, payload) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&analysis.snapshot_id)
        .bind(&analysis.adapter)
        .bind(&analysis.prompt_version)
        .bind(&analysis.created_at)
        .bind(payload)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        for f in &analysis.fragments {
            sqlx::query("INSERT INTO fragments (snapshot_id, id, file_index, hunk_index, path) VALUES (?, ?, ?, ?, ?)")
                .bind(&analysis.snapshot_id)
                .bind(&f.id)
                .bind(f.file_index)
                .bind(f.hunk_index)
                .bind(&f.path)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
        }
        for (position, block) in analysis.blocks.iter().enumerate() {
            sqlx::query("INSERT INTO blocks (snapshot_id, id, position, risk, payload) VALUES (?, ?, ?, ?, ?)")
                .bind(&analysis.snapshot_id)
                .bind(&block.id)
                .bind(position as i64)
                .bind(format!("{:?}", block.risk).to_lowercase())
                .bind(to_json(block)?)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
            for fragment_id in &block.fragment_ids {
                sqlx::query("INSERT INTO block_fragments (snapshot_id, block_id, fragment_id) VALUES (?, ?, ?)")
                    .bind(&analysis.snapshot_id)
                    .bind(&block.id)
                    .bind(fragment_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db_error)?;
            }
        }
        tx.commit().await.map_err(db_error)
    }

    pub async fn get_analysis(&self, snapshot_id: &str) -> Result<Option<Analysis>, AppError> {
        let row = sqlx::query("SELECT payload FROM analyses WHERE snapshot_id = ?")
            .bind(snapshot_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        row.map(|r| {
            let payload: String = r.get("payload");
            serde_json::from_str(&payload).map_err(|e| {
                AppError::new(
                    ErrorCode::Internal,
                    format!("Analisis guardado ilegible: {e}"),
                )
            })
        })
        .transpose()
    }

    /// Sesion de chat del snapshot (global si `block_id` es None); la crea si no existe.
    pub async fn open_session(
        &self,
        snapshot_id: &str,
        block_id: Option<&str>,
    ) -> Result<ChatSession, AppError> {
        let key = block_id.unwrap_or("");
        sqlx::query(
            "INSERT OR IGNORE INTO chat_sessions (id, snapshot_id, block_key) VALUES (?, ?, ?)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(snapshot_id)
        .bind(key)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        let id: String =
            sqlx::query("SELECT id FROM chat_sessions WHERE snapshot_id = ? AND block_key = ?")
                .bind(snapshot_id)
                .bind(key)
                .fetch_one(&self.pool)
                .await
                .map_err(db_error)?
                .get("id");
        self.get_session(&id).await?.ok_or_else(|| {
            AppError::new(ErrorCode::Internal, "Sesion recien creada no encontrada.")
        })
    }

    pub async fn get_session(&self, id: &str) -> Result<Option<ChatSession>, AppError> {
        let Some(row) =
            sqlx::query("SELECT snapshot_id, block_key FROM chat_sessions WHERE id = ?")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(db_error)?
        else {
            return Ok(None);
        };
        let block_key: String = row.get("block_key");
        let rows =
            sqlx::query("SELECT payload FROM chat_messages WHERE session_id = ? ORDER BY position")
                .bind(id)
                .fetch_all(&self.pool)
                .await
                .map_err(db_error)?;
        let messages = rows
            .iter()
            .map(|r| {
                serde_json::from_str::<ChatMessage>(&r.get::<String, _>("payload")).map_err(|e| {
                    AppError::new(
                        ErrorCode::Internal,
                        format!("Mensaje guardado ilegible: {e}"),
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(ChatSession {
            id: id.to_string(),
            snapshot_id: row.get("snapshot_id"),
            block_id: (!block_key.is_empty()).then_some(block_key),
            messages,
        }))
    }

    pub async fn add_message(
        &self,
        session_id: &str,
        message: &ChatMessage,
    ) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO chat_messages (id, session_id, position, payload) \
             VALUES (?, ?, (SELECT COALESCE(MAX(position), -1) + 1 FROM chat_messages WHERE session_id = ?), ?)",
        )
        .bind(&message.id)
        .bind(session_id)
        .bind(session_id)
        .bind(to_json(message)?)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    pub async fn delete_session(&self, id: &str) -> Result<(), AppError> {
        sqlx::query("DELETE FROM chat_sessions WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    pub async fn get_setting(&self, key: &str) -> Result<Option<String>, AppError> {
        Ok(sqlx::query("SELECT value FROM settings WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .map(|r| r.get("value")))
    }

    pub async fn set_setting(&self, key: &str, value: &str) -> Result<(), AppError> {
        sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value")
            .bind(key)
            .bind(value)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    pub async fn insert_draft(&self, draft: &Draft) -> Result<(), AppError> {
        sqlx::query("INSERT INTO drafts (id, snapshot_id, version, status, created_at, payload) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(&draft.id)
            .bind(&draft.snapshot_id)
            .bind(draft.version)
            .bind(enum_str(&draft.status)?)
            .bind(&draft.created_at)
            .bind(to_json(draft)?)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    pub async fn get_draft(&self, id: &str) -> Result<Option<Draft>, AppError> {
        sqlx::query("SELECT payload FROM drafts WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .map(|r| from_json(&r.get::<String, _>("payload")))
            .transpose()
    }

    /// Guarda `draft` solo si en la base sigue `expected_version`. Devuelve false si cambio.
    pub async fn replace_draft(
        &self,
        draft: &Draft,
        expected_version: u32,
    ) -> Result<bool, AppError> {
        let done = sqlx::query(
            "UPDATE drafts SET version = ?, status = ?, payload = ? WHERE id = ? AND version = ?",
        )
        .bind(draft.version)
        .bind(enum_str(&draft.status)?)
        .bind(to_json(draft)?)
        .bind(&draft.id)
        .bind(expected_version)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(done.rows_affected() == 1)
    }

    pub async fn delete_draft(&self, id: &str) -> Result<bool, AppError> {
        let done = sqlx::query("DELETE FROM drafts WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(done.rows_affected() == 1)
    }

    pub async fn list_drafts(&self, snapshot_id: &str) -> Result<Vec<Draft>, AppError> {
        sqlx::query("SELECT payload FROM drafts WHERE snapshot_id = ? ORDER BY created_at, rowid")
            .bind(snapshot_id)
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?
            .iter()
            .map(|r| from_json(&r.get::<String, _>("payload")))
            .collect()
    }

    pub async fn set_block_state(
        &self,
        snapshot_id: &str,
        block_id: &str,
        state: BlockState,
        at: &str,
    ) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO block_states (snapshot_id, block_id, state, updated_at) VALUES (?, ?, ?, ?) \
             ON CONFLICT (snapshot_id, block_id) DO UPDATE SET state = excluded.state, updated_at = excluded.updated_at",
        )
        .bind(snapshot_id)
        .bind(block_id)
        .bind(enum_str(&state)?)
        .bind(at)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    pub async fn block_states(&self, snapshot_id: &str) -> Result<Vec<BlockReview>, AppError> {
        sqlx::query(
            "SELECT block_id, state FROM block_states WHERE snapshot_id = ? ORDER BY block_id",
        )
        .bind(snapshot_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?
        .iter()
        .map(|r| {
            Ok(BlockReview {
                block_id: r.get("block_id"),
                state: from_json(&format!("\"{}\"", r.get::<String, _>("state")))?,
            })
        })
        .collect()
    }

    pub async fn set_finding_state(
        &self,
        snapshot_id: &str,
        finding_id: &str,
        state: FindingState,
        at: &str,
    ) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO finding_states (snapshot_id, finding_id, state, updated_at) VALUES (?, ?, ?, ?) \
             ON CONFLICT (snapshot_id, finding_id) DO UPDATE SET state = excluded.state, updated_at = excluded.updated_at",
        )
        .bind(snapshot_id)
        .bind(finding_id)
        .bind(enum_str(&state)?)
        .bind(at)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    pub async fn finding_states(&self, snapshot_id: &str) -> Result<Vec<FindingReview>, AppError> {
        sqlx::query(
            "SELECT finding_id, state FROM finding_states WHERE snapshot_id = ? ORDER BY finding_id",
        )
        .bind(snapshot_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?
        .iter()
        .map(|r| {
            Ok(FindingReview {
                finding_id: r.get("finding_id"),
                state: from_json(&format!("\"{}\"", r.get::<String, _>("state")))?,
            })
        })
        .collect()
    }

    /// Inserta o actualiza el intento de publicacion.
    pub async fn save_publication(&self, publication: &Publication) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO publications (id, snapshot_id, payload_hash, status, created_at, payload) VALUES (?, ?, ?, ?, ?, ?) \
             ON CONFLICT (id) DO UPDATE SET status = excluded.status, payload = excluded.payload",
        )
        .bind(&publication.id)
        .bind(&publication.snapshot_id)
        .bind(&publication.payload_hash)
        .bind(enum_str(&publication.status)?)
        .bind(&publication.created_at)
        .bind(to_json(publication)?)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    pub async fn publications(&self, snapshot_id: &str) -> Result<Vec<Publication>, AppError> {
        sqlx::query(
            "SELECT payload FROM publications WHERE snapshot_id = ? ORDER BY created_at, rowid",
        )
        .bind(snapshot_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?
        .iter()
        .map(|r| from_json(&r.get::<String, _>("payload")))
        .collect()
    }

    /// Publicaciones de todos los snapshots con un estado dado.
    pub async fn publications_with_status(
        &self,
        status: &PublicationStatus,
    ) -> Result<Vec<Publication>, AppError> {
        sqlx::query("SELECT payload FROM publications WHERE status = ? ORDER BY created_at, rowid")
            .bind(enum_str(status)?)
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?
            .iter()
            .map(|r| from_json(&r.get::<String, _>("payload")))
            .collect()
    }

    pub async fn save_checkpoint(
        &self,
        pr: &PrRef,
        checkpoint: &Checkpoint,
    ) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO checkpoints (id, owner, repo, number, snapshot_id, reviewed_at, payload) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&checkpoint.id)
        .bind(pr.owner.to_lowercase())
        .bind(pr.repo.to_lowercase())
        .bind(pr.number)
        .bind(&checkpoint.snapshot_id)
        .bind(&checkpoint.reviewed_at)
        .bind(to_json(checkpoint)?)
        .execute(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    /// Ultimo checkpoint del PR, si existe.
    pub async fn latest_checkpoint(&self, pr: &PrRef) -> Result<Option<Checkpoint>, AppError> {
        sqlx::query(
            "SELECT payload FROM checkpoints WHERE owner = ? AND repo = ? AND number = ? \
             ORDER BY reviewed_at DESC, rowid DESC LIMIT 1",
        )
        .bind(pr.owner.to_lowercase())
        .bind(pr.repo.to_lowercase())
        .bind(pr.number)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .map(|r| from_json(&r.get::<String, _>("payload")))
        .transpose()
    }

    /// Heads de los snapshots del PR guardados desde `snapshot_id` (incluido).
    pub async fn heads_since(
        &self,
        pr: &PrRef,
        snapshot_id: &str,
    ) -> Result<Vec<String>, AppError> {
        let rows = sqlx::query(
            "SELECT head_sha FROM snapshots WHERE owner = ? AND repo = ? AND number = ? \
             AND rowid >= (SELECT rowid FROM snapshots WHERE id = ?)",
        )
        .bind(pr.owner.to_lowercase())
        .bind(pr.repo.to_lowercase())
        .bind(pr.number)
        .bind(snapshot_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(rows.iter().map(|r| r.get("head_sha")).collect())
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

fn to_payload(snapshot: &Snapshot) -> Result<String, AppError> {
    serde_json::to_string(snapshot).map_err(|e| AppError::new(ErrorCode::Internal, e.to_string()))
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    for suffix in ["", "-wal", "-shm"] {
        let file = format!("{}{suffix}", path.display());
        let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
    }
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) {}

fn db_error(e: impl std::fmt::Display) -> AppError {
    AppError::new(
        ErrorCode::Internal,
        format!("Error de base de datos local: {e}"),
    )
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<String, AppError> {
    serde_json::to_string(value)
        .map_err(|e| AppError::new(ErrorCode::Internal, format!("No se pudo serializar: {e}")))
}

fn from_json<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, AppError> {
    serde_json::from_str(text)
        .map_err(|e| AppError::new(ErrorCode::Internal, format!("Dato guardado ilegible: {e}")))
}

/// Nombre serializado de un enum simple (por ejemplo `Pending` -> "pending").
fn enum_str<T: serde::Serialize>(value: &T) -> Result<String, AppError> {
    Ok(to_json(value)?.trim_matches('"').to_string())
}
