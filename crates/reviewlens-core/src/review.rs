//! Borradores, estados de revision y publicacion en GitHub.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::Side;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum DraftStatus {
    Pending,
    Published,
}

/// Comentario en preparacion. Sin `path` es un comentario general (va al cuerpo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Draft {
    pub id: String,
    pub snapshot_id: String,
    pub path: Option<String>,
    pub side: Side,
    pub line: Option<u32>,
    pub start_line: Option<u32>,
    pub body: String,
    pub status: DraftStatus,
    /// Aumenta con cada edicion; protege contra sobrescrituras concurrentes.
    pub version: u32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DraftInput {
    pub path: Option<String>,
    pub side: Side,
    pub line: Option<u32>,
    pub start_line: Option<u32>,
    pub body: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum ReviewEvent {
    Comment,
    Approve,
    RequestChanges,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum BlockState {
    Unreviewed,
    Reviewed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BlockReview {
    pub block_id: String,
    pub state: BlockState,
}

/// Lo que se publicara, exactamente. `payload_hash` es la confirmacion de un solo uso.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReviewPreview {
    pub snapshot_id: String,
    pub repo: String,
    pub number: u32,
    pub head_sha: String,
    pub identity: String,
    pub event: ReviewEvent,
    pub body: String,
    pub comments: Vec<Draft>,
    pub payload: String,
    pub payload_hash: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PublicationStatus {
    Pending,
    Published,
    Failed,
    /// Timeout sin confirmacion: el usuario debe revisar GitHub.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Publication {
    pub id: String,
    pub snapshot_id: String,
    pub payload_hash: String,
    pub event: ReviewEvent,
    pub status: PublicationStatus,
    #[ts(type = "number | null")]
    pub remote_id: Option<u64>,
    pub html_url: Option<String>,
    pub message: Option<String>,
    pub warnings: Vec<String>,
    pub created_at: String,
}

/// Revision existente en GitHub, para reconciliar timeouts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteReview {
    pub id: u64,
    pub user: String,
    pub commit_id: String,
    pub body: String,
    pub html_url: Option<String>,
}
