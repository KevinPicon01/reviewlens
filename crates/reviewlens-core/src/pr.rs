use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::diff::FileChange;

/// Referencia validada a un pull request de github.com.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrRef {
    pub owner: String,
    pub repo: String,
    pub number: u32,
}

impl PrRef {
    /// `owner/repo`, formato que espera `gh --repo`.
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }

    pub fn html_url(&self) -> String {
        format!(
            "https://github.com/{}/{}/pull/{}",
            self.owner, self.repo, self.number
        )
    }
}

/// Metadata del PR tal como la informa GitHub al momento de importar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PullRequestMeta {
    pub title: String,
    pub body: String,
    pub author: String,
    pub state: String,
    pub is_draft: bool,
    pub base_ref_name: String,
    pub head_ref_name: String,
    pub base_sha: String,
    pub head_sha: String,
    pub url: String,
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
}

/// Foto inmutable de un PR en un par base/head concreto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Snapshot {
    /// Identificador asignado al persistir. Vacio antes de guardar.
    pub id: String,
    pub pr: PrRef,
    pub meta: PullRequestMeta,
    pub files: Vec<FileChange>,
    /// SHA-256 de los bytes del diff tal como se recibieron.
    pub diff_hash: String,
    /// Merge-base entre base y head, calculado cuando hay un repositorio local vinculado.
    pub merge_base: Option<String>,
    /// Fecha de importacion en RFC 3339 (UTC).
    pub imported_at: String,
}

/// Resumen del ultimo snapshot de un PR, para listados.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SnapshotSummary {
    pub id: String,
    pub owner: String,
    pub repo: String,
    pub number: u32,
    pub title: String,
    pub author: String,
    pub state: String,
    pub head_sha: String,
    pub imported_at: String,
}
