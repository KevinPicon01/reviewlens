//! Catalogo de agentes BYOA y su deteccion. La app no maneja credenciales: cada CLI
//! guarda su propia sesion, y el setup solo detecta y guia.

use reviewlens_core::{AgentInfo, AgentKind};
use reviewlens_process::tools;

use crate::claude_code::{ClaudeCode, ProbeStatus};
use crate::codex::Codex;

pub struct AgentSpec {
    pub kind: AgentKind,
    pub name: &'static str,
    pub executable: &'static str,
    /// Comando fijo que se abre en la Terminal para iniciar sesion.
    pub login_command: &'static str,
    pub login_steps: &'static str,
    pub install_hint: &'static str,
    /// Adaptador implementado y verificado (seccion 06: gate por adaptador y version).
    pub supported: bool,
}

pub const CATALOG: &[AgentSpec] = &[
    AgentSpec {
        kind: AgentKind::ClaudeCode,
        name: "Claude Code",
        executable: "claude",
        login_command: "claude",
        login_steps: "En la Terminal escribe /login, completa el inicio de sesion en el navegador y sal con /exit.",
        install_hint: "Instala Claude Code y verifica que `claude --version` funcione en la terminal.",
        supported: true,
    },
    AgentSpec {
        kind: AgentKind::Codex,
        name: "Codex CLI",
        executable: "codex",
        login_command: "codex login",
        login_steps: "Completa el inicio de sesion en el navegador que se abre.",
        install_hint: "Instala Codex CLI (npm install -g @openai/codex o brew install codex).",
        supported: true,
    },
    AgentSpec {
        kind: AgentKind::Copilot,
        name: "GitHub Copilot CLI",
        executable: "copilot",
        login_command: "copilot",
        login_steps: "En la Terminal escribe /login, sigue las instrucciones y sal con /exit.",
        install_hint: "Instala GitHub Copilot CLI (npm install -g @github/copilot).",
        supported: false,
    },
];

pub fn spec(kind: AgentKind) -> Option<&'static AgentSpec> {
    CATALOG.iter().find(|s| s.kind == kind)
}

const PENDING_ADAPTER: &str = "Adaptador en desarrollo: todavia no se verifico que este agente funcione en modo de solo lectura.";

/// Estado de un agente. Solo los soportados consultan su sesion.
pub async fn probe_agent(kind: AgentKind) -> Option<AgentInfo> {
    let spec = spec(kind)?;
    let mut info = AgentInfo {
        kind,
        name: spec.name.into(),
        tool: tools::probe(spec.executable, &["--version"], spec.install_hint).await,
        logged_in: None,
        supported: spec.supported,
        login_command: spec.login_command.into(),
        login_steps: spec.login_steps.into(),
    };
    match kind {
        AgentKind::ClaudeCode => {
            if let Some(agent) = ClaudeCode::locate() {
                apply(&mut info, agent.probe().await);
            }
        }
        AgentKind::Codex => {
            if let Some(agent) = Codex::locate() {
                apply(&mut info, agent.probe().await);
            }
        }
        AgentKind::Copilot => {
            if info.tool.found && info.tool.detail.is_none() {
                info.tool.detail = Some(PENDING_ADAPTER.into());
            }
        }
    }
    Some(info)
}

fn apply(info: &mut AgentInfo, probe: ProbeStatus) {
    info.logged_in = probe.logged_in;
    if probe.detail.is_some() {
        info.tool.detail = probe.detail;
    }
}

/// Todos los agentes del catalogo, en orden.
pub async fn probe_all() -> Vec<AgentInfo> {
    let mut out = Vec::new();
    for s in CATALOG {
        if let Some(info) = probe_agent(s.kind).await {
            out.push(info);
        }
    }
    out
}
