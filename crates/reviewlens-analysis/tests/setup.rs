//! Ayuda para configurar un agente: el ayudante recibe el diagnostico y solo explica.

use reviewlens_analysis::setup::build_setup_prompt;
use reviewlens_core::{AgentInfo, AgentKind, Role, SetupTurn, ToolStatus};

fn codex_broken() -> AgentInfo {
    AgentInfo {
        kind: AgentKind::Codex,
        name: "Codex CLI".into(),
        tool: ToolStatus {
            name: "codex".into(),
            found: true,
            path: Some("/opt/homebrew/bin/codex".into()),
            version: None,
            detail: Some("Responde con error: Error: spawn /opt/homebrew/lib/node_modules/@openai/codex/vendor/codex ENOENT".into()),
        },
        logged_in: None,
        supported: false,
        login_command: "codex login".into(),
        install_command: "npm install -g @openai/codex".into(),
        login_steps: "Completa el inicio de sesion en el navegador que se abre.".into(),
    }
}

#[test]
fn prompt_carries_diagnostic_and_rules() {
    let p = build_setup_prompt(&codex_broken(), "macos aarch64", &[], "Que hago?");
    for needle in [
        "Codex CLI",
        "/opt/homebrew/bin/codex",
        "ENOENT",
        "codex login",
        "macos aarch64",
        "Que hago?",
        // Reglas: solo explica, no pide secretos, no afirma haber ejecutado nada.
        "no ejecutas comandos",
        "nunca pidas",
        "token",
    ] {
        assert!(p.contains(needle), "falta {needle}");
    }
    // Adaptador pendiente: debe decirlo para no prometer que funcionara.
    assert!(p.contains("todavia no es compatible con ReviewLens"));
}

#[test]
fn supported_agent_does_not_get_the_pending_note() {
    let mut info = codex_broken();
    info.supported = true;
    let p = build_setup_prompt(&info, "macos", &[], "x");
    assert!(!p.contains("todavia no es compatible con ReviewLens"));
}

#[test]
fn history_is_kept_in_order_and_tool_output_is_bounded() {
    let mut info = codex_broken();
    info.tool.detail = Some("x".repeat(5000));
    let history = vec![
        SetupTurn {
            role: Role::User,
            content: "primera".into(),
        },
        SetupTurn {
            role: Role::Assistant,
            content: "respuesta".into(),
        },
    ];
    let p = build_setup_prompt(&info, "macos", &history, "segunda");
    let (a, b, c) = (
        p.find("primera").unwrap(),
        p.find("respuesta").unwrap(),
        p.rfind("segunda").unwrap(),
    );
    assert!(a < b && b < c);
    assert!(
        !p.contains(&"x".repeat(1001)),
        "el detalle externo va recortado"
    );
}
