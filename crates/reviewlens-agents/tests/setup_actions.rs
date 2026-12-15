//! Contrato de las acciones de la configuracion guiada: cada una abre la Terminal con un
//! comando fijo del catalogo, nunca con texto recibido de la interfaz.

use reviewlens_agents::catalog::{CATALOG, setup_command, terminal_script};
use reviewlens_core::{AgentKind, SetupAction};

#[test]
fn tool_actions_map_to_fixed_commands() {
    assert_eq!(
        setup_command(SetupAction::GhInstall).as_deref(),
        Some("brew install gh")
    );
    assert_eq!(
        setup_command(SetupAction::GhLogin).as_deref(),
        Some("gh auth login --hostname github.com --git-protocol https --web")
    );
    assert_eq!(
        setup_command(SetupAction::GitInstall).as_deref(),
        Some("xcode-select --install")
    );
}

#[test]
fn agent_actions_use_the_catalog() {
    use SetupAction::{AgentInstall, AgentLogin};
    assert_eq!(
        setup_command(AgentInstall {
            agent: AgentKind::ClaudeCode
        })
        .as_deref(),
        Some("npm install -g @anthropic-ai/claude-code")
    );
    assert_eq!(
        setup_command(AgentInstall {
            agent: AgentKind::Codex
        })
        .as_deref(),
        Some("npm install -g @openai/codex")
    );
    assert_eq!(
        setup_command(AgentLogin {
            agent: AgentKind::Codex
        })
        .as_deref(),
        Some("codex login")
    );
    assert_eq!(
        setup_command(AgentLogin {
            agent: AgentKind::ClaudeCode
        })
        .as_deref(),
        Some("claude")
    );
    // Sin adaptador no se ofrece instalar ni iniciar sesion.
    assert_eq!(
        setup_command(AgentInstall {
            agent: AgentKind::Copilot
        }),
        None
    );
    assert_eq!(
        setup_command(AgentLogin {
            agent: AgentKind::Copilot
        }),
        None
    );
}

#[test]
fn every_command_is_safe_inside_applescript() {
    let mut all: Vec<String> = [
        SetupAction::GhInstall,
        SetupAction::GhLogin,
        SetupAction::GitInstall,
    ]
    .into_iter()
    .filter_map(setup_command)
    .collect();
    for s in CATALOG {
        all.push(s.install_command.to_string());
        all.push(s.login_command.to_string());
    }
    for cmd in all {
        assert!(
            cmd.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || " -@/._".contains(c)),
            "caracter no permitido en {cmd:?}"
        );
    }
}

#[test]
fn terminal_script_runs_the_command_in_terminal() {
    let script = terminal_script("brew install gh");
    assert!(script.contains("tell application \"Terminal\""));
    assert!(script.contains("do script \"brew install gh\""));
}
