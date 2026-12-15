//! Catalogo de agentes BYOA y su deteccion. La app no maneja credenciales: cada CLI
//! guarda su propia sesion, y el setup solo detecta y guia.

use reviewlens_core::{AgentInfo, AgentKind, SetupAction};
use reviewlens_process::tools;

use crate::claude_code::{ClaudeCode, ProbeStatus};
use crate::codex::Codex;

pub struct AgentSpec {
    pub kind: AgentKind,
    pub name: &'static str,
    pub executable: &'static str,
    /// Comando fijo que se abre en la Terminal para iniciar sesion.
    pub login_command: &'static str,
    /// Comando fijo que instala la CLI.
    pub install_command: &'static str,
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
        install_command: "npm install -g @anthropic-ai/claude-code",
        login_steps: "En la Terminal escribe /login, completa el inicio de sesion en el navegador y sal con /exit.",
        install_hint: "Instala Claude Code y verifica que `claude --version` funcione en la terminal.",
        supported: true,
    },
    AgentSpec {
        kind: AgentKind::Codex,
        name: "Codex CLI",
        executable: "codex",
        login_command: "codex login",
        install_command: "npm install -g @openai/codex",
        login_steps: "Completa el inicio de sesion en el navegador que se abre.",
        install_hint: "Instala Codex CLI (npm install -g @openai/codex o brew install codex).",
        supported: true,
    },
    AgentSpec {
        kind: AgentKind::Copilot,
        name: "GitHub Copilot CLI",
        executable: "copilot",
        login_command: "copilot",
        install_command: "npm install -g @github/copilot",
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
        install_command: spec.install_command.into(),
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

/// Comando fijo de una accion de la configuracion guiada. `None` si no aplica, por ejemplo
/// un agente sin adaptador.
pub fn setup_command(action: SetupAction) -> Option<String> {
    let agent = |kind: AgentKind| spec(kind).filter(|s| s.supported);
    match action {
        SetupAction::GhInstall => Some("brew install gh".into()),
        SetupAction::GhLogin => {
            Some("gh auth login --hostname github.com --git-protocol https --web".into())
        }
        SetupAction::GitInstall => Some("xcode-select --install".into()),
        SetupAction::AgentInstall { agent: kind } => agent(kind).map(|s| s.install_command.into()),
        SetupAction::AgentLogin { agent: kind } => agent(kind).map(|s| s.login_command.into()),
    }
}

/// AppleScript que abre la Terminal y ejecuta el comando. Solo recibe comandos del catalogo.
pub fn terminal_script(command: &str) -> String {
    format!("tell application \"Terminal\"\nactivate\ndo script \"{command}\"\nend tell")
}
