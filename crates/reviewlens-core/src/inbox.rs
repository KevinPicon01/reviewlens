//! Bandeja personal de PRs (R09/R10).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Motivo por el que un PR aparece en la bandeja.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum InboxScope {
    /// Te pidieron revision (a ti o a un equipo tuyo).
    ReviewRequested,
    /// Eres el autor.
    Authored,
    /// Ya lo revisaste en GitHub.
    ReviewedBy,
}

impl InboxScope {
    pub const ALL: [InboxScope; 3] = [
        InboxScope::ReviewRequested,
        InboxScope::Authored,
        InboxScope::ReviewedBy,
    ];

    pub fn label(self) -> &'static str {
        match self {
            InboxScope::ReviewRequested => "por revisar",
            InboxScope::Authored => "mis PRs",
            InboxScope::ReviewedBy => "revisados por ti",
        }
    }
}

/// PR tal como lo devuelve la busqueda de GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InboxItem {
    pub owner: String,
    pub repo: String,
    pub number: u32,
    pub title: String,
    pub author: String,
    pub author_is_bot: bool,
    pub is_draft: bool,
    pub state: String,
    pub updated_at: String,
    /// Commit head remoto. Solo se consulta para PRs con una revision completa.
    #[serde(default)]
    pub head_sha: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LocalReviewState {
    /// Nunca lo abriste en ReviewLens.
    New,
    /// Lo abriste pero no marcaste una revision completa.
    InProgress,
    /// Marcaste una revision completa y no se actualizo despues.
    Reviewed,
    /// Se actualizo en GitHub despues de tu ultima revision completa.
    UpdatedSinceReview,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InboxEntry {
    pub item: InboxItem,
    pub reasons: Vec<InboxScope>,
    /// Cuenta de gh con la que se encontro.
    pub account: String,
    pub local_state: LocalReviewState,
    /// Ultimo snapshot local, si existe.
    pub snapshot_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Inbox {
    pub entries: Vec<InboxEntry>,
    /// Fecha de la ultima sincronizacion completa o parcial. `None` si nunca se sincronizo.
    pub synced_at: Option<String>,
    pub warnings: Vec<String>,
}
