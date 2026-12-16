//! Contrato del setup de agentes, casos 1 a 4.

use std::os::unix::fs::PermissionsExt;

use reviewlens_agents::catalog::{CATALOG, spec};
use reviewlens_core::AgentKind;
use reviewlens_process::tools::probe_path;

// Caso 1
#[test]
fn catalog_lists_known_agents_and_only_verified_ones_are_supported() {
    let kinds: Vec<AgentKind> = CATALOG.iter().map(|s| s.kind).collect();
    assert_eq!(
        kinds,
        vec![AgentKind::ClaudeCode, AgentKind::Codex, AgentKind::Copilot]
    );
    assert!(spec(AgentKind::ClaudeCode).unwrap().supported);
    assert!(spec(AgentKind::Codex).unwrap().supported);
    assert!(!spec(AgentKind::Copilot).unwrap().supported);
    assert!(!spec(AgentKind::Copilot).unwrap().supported);
}

// Caso 2
#[test]
fn login_commands_are_fixed_and_simple() {
    assert_eq!(spec(AgentKind::ClaudeCode).unwrap().login_command, "claude");
    assert_eq!(spec(AgentKind::Codex).unwrap().login_command, "codex login");
    assert_eq!(spec(AgentKind::Copilot).unwrap().login_command, "copilot");
    for s in CATALOG {
        assert!(
            s.login_command
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b' '),
            "{} contiene caracteres no permitidos",
            s.login_command
        );
        assert!(!s.login_steps.is_empty() && !s.install_hint.is_empty());
    }
}

fn script(dir: &std::path::Path, body: &str) -> std::path::PathBuf {
    let path = dir.join("agente");
    std::fs::write(&path, format!("#!/bin/bash\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

// Caso 3
#[tokio::test]
async fn installed_but_broken_agent_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = script(dir.path(), "echo 'Error: spawn codex ENOENT' >&2; exit 1");
    let status = probe_path("codex", Some(path), &["--version"], "instala").await;
    assert!(status.found);
    assert_eq!(status.version, None);
    assert!(status.detail.unwrap().contains("ENOENT"));
}

// Caso 4
#[tokio::test]
async fn missing_agent_shows_install_hint() {
    let status = probe_path("copilot", None, &["--version"], "Instala Copilot CLI").await;
    assert!(!status.found);
    assert_eq!(status.detail.as_deref(), Some("Instala Copilot CLI"));
}
