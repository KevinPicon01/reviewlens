//! Checkpoints de revision y delta entre snapshots del mismo PR.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::FileChange;

/// Punto de revision completa marcado explicitamente por la persona.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Checkpoint {
    pub id: String,
    pub snapshot_id: String,
    pub head_sha: String,
    pub base_sha: String,
    pub merge_base: Option<String>,
    pub diff_hash: String,
    /// Cuenta de GitHub activa al marcar, si se pudo leer.
    pub identity: Option<String>,
    pub reviewed_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DeltaMode {
    /// Mismo head y mismo diff que el checkpoint.
    Same,
    /// `git diff <head anterior> <head actual>` con la misma base.
    Head,
    /// La base cambio: comparacion de los parches del PR, archivo por archivo.
    Interdiff,
    /// Diff completo del snapshot actual.
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReviewDelta {
    pub mode: DeltaMode,
    pub checkpoint: Option<Checkpoint>,
    pub snapshot_id: String,
    pub files: Vec<FileChange>,
    /// Archivos cuyo cambio es identico al del checkpoint (referencia historica).
    pub unchanged_paths: Vec<String>,
    /// Archivos que estaban en el PR revisado y ya no estan.
    pub removed_paths: Vec<String>,
    pub warnings: Vec<String>,
}
