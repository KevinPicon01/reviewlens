use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::diff::{FileChange, FileStatus};
use crate::pr::Snapshot;

/// Lado del diff: LEFT es la version anterior (merge-base), RIGHT la nueva (head).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContextLine {
    pub number: u32,
    pub content: String,
}

/// Lineas reales de un archivo en un SHA, para expandir contexto alrededor del diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CodeContext {
    pub sha: String,
    pub path: String,
    pub binary: bool,
    pub total_lines: u32,
    pub lines: Vec<ContextLine>,
}

/// SHA y ruta a leer para un lado de un archivo del snapshot. `None` si ese lado no
/// existe (archivo nuevo en LEFT, eliminado en RIGHT) o falta el merge-base.
pub fn context_target<'a>(
    snapshot: &'a Snapshot,
    file: &'a FileChange,
    side: Side,
) -> Option<(&'a str, &'a str)> {
    match side {
        Side::Left => {
            if file.status == FileStatus::Added {
                return None;
            }
            Some((snapshot.merge_base.as_deref()?, file.old_path.as_deref()?))
        }
        Side::Right => {
            if file.status == FileStatus::Deleted {
                return None;
            }
            Some((snapshot.meta.head_sha.as_str(), file.new_path.as_deref()?))
        }
    }
}

/// Estado del workspace de un snapshot respecto del repositorio local.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkspaceStatus {
    /// Raiz del repositorio local vinculado al owner/repo del PR.
    pub repo_path: Option<String>,
    /// Los commits base y head estan disponibles en el repositorio local.
    pub objects_available: bool,
    pub merge_base: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CodeSymbolKind {
    Method,
    Class,
    Module,
}

/// Metodo, clase o modulo que contiene una linea (limites por tree-sitter).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CodeSymbol {
    pub kind: CodeSymbolKind,
    pub name: String,
    pub start_line: u32,
    pub end_line: u32,
}

/// Simbolo y sus lineas reales. Sin soporte del lenguaje, con errores de sintaxis o fuera de
/// todo simbolo, ambos son `None` y la interfaz expande por lineas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SymbolContext {
    pub symbol: Option<CodeSymbol>,
    pub context: Option<CodeContext>,
}
