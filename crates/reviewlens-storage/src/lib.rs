//! Persistencia SQLite de ReviewLens.
//!
//! WAL con `busy_timeout`, foreign keys activas, migraciones embebidas y archivo con
//! permisos 0600. No guarda tokens ni credenciales.

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use reviewlens_core::{
    Analysis, AppError, ChatMessage, ChatSession, ErrorCode, Snapshot, SnapshotSummary,
};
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
