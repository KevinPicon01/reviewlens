use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Estado de una herramienta externa requerida (git, gh, agente).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolStatus {
    pub name: String,
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    /// Detalle accionable cuando la herramienta falta o falla.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HealthReport {
    pub git: ToolStatus,
    pub gh: ToolStatus,
    /// Cuenta activa de gh, si esta autenticado.
    pub gh_account: Option<String>,
    pub agent: ToolStatus,
    /// Sesion del agente: `None` si no se pudo determinar.
    pub agent_logged_in: Option<bool>,
}
