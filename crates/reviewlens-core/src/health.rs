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
    /// Agentes conocidos y su estado, en orden de catalogo.
    pub agents: Vec<AgentInfo>,
    pub selected_agent: AgentKind,
}

/// Agentes que ReviewLens sabe detectar. Cada uno necesita su adaptador verificado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AgentKind {
    ClaudeCode,
    Codex,
    Copilot,
}

impl AgentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
            Self::Copilot => "copilot",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::ClaudeCode, Self::Codex, Self::Copilot]
            .into_iter()
            .find(|k| k.as_str() == value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentInfo {
    pub kind: AgentKind,
    pub name: String,
    pub tool: ToolStatus,
    /// Sesion del agente: `None` si no se pudo determinar.
    pub logged_in: Option<bool>,
    /// El adaptador existe y paso la verificacion de seguridad.
    pub supported: bool,
    /// Comando que se abre en la Terminal para iniciar sesion.
    pub login_command: String,
    /// Comando que instala el agente.
    pub install_command: String,
    /// Pasos para el usuario despues de abrir la Terminal.
    pub login_steps: String,
}

/// Cuenta de github.com autenticada en `gh`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GhAccount {
    pub login: String,
    /// Es la cuenta activa de `gh` (la que se usa si el repo no elige otra).
    pub active: bool,
}

/// Cuentas disponibles y la elegida para un repositorio (`None`: la activa de gh).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RepoAccounts {
    pub accounts: Vec<GhAccount>,
    pub selected: Option<String>,
}

/// Paso de la configuracion guiada que se ejecuta en la Terminal. El comando sale del
/// catalogo: la interfaz solo elige la accion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum SetupAction {
    GhInstall,
    GhLogin,
    GitInstall,
    AgentInstall { agent: AgentKind },
    AgentLogin { agent: AgentKind },
}
