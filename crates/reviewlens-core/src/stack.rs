//! PRs dependientes: un PR cuya rama base es la rama head de otro PR abierto.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum StackStatus {
    /// La base es la rama head de otro PR abierto.
    Dependent,
    /// Ningun PR abierto usa la base como head.
    Independent,
    /// No se pudo comprobar (fallo de consulta o varios candidatos).
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ParentPr {
    pub number: u32,
    pub title: String,
    pub url: String,
    pub head_sha: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StackInfo {
    pub status: StackStatus,
    pub base_ref: String,
    pub base_sha: String,
    pub parent: Option<ParentPr>,
    /// El head del PR padre coincide con la base de este snapshot.
    pub sha_matches: bool,
    pub note: Option<String>,
}
