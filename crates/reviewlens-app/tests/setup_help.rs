//! Ayuda de configuracion: validacion de la pregunta y limite del historial.

use reviewlens_analysis::chat::ChatRunner;
use reviewlens_core::{AgentInfo, AgentKind, AppError, Role, SetupTurn, ToolStatus};

struct Capture(Vec<String>);

impl ChatRunner for Capture {
    async fn run(
        &mut self,
        prompt: String,
        on_delta: &mut (dyn FnMut(String) + Send),
        _on_tool: &mut (dyn FnMut(String, Option<String>) + Send),
    ) -> Result<String, AppError> {
        self.0.push(prompt);
        on_delta("Paso 1".into());
        Ok("Paso 1".into())
    }
}

fn target() -> AgentInfo {
    AgentInfo {
        kind: AgentKind::Codex,
        name: "Codex CLI".into(),
        tool: ToolStatus {
            name: "codex".into(),
            found: false,
            path: None,
            version: None,
            detail: None,
        },
        logged_in: None,
        supported: false,
        login_command: "codex login".into(),
        install_command: "npm install -g @openai/codex".into(),
        login_steps: String::new(),
    }
}

#[tokio::test]
async fn empty_question_is_rejected_without_calling_the_agent() {
    let mut runner = Capture(vec![]);
    let err =
        reviewlens_app::agent_setup_help(&target(), "macos", &[], "   ", &mut runner, &mut |_| {})
            .await
            .unwrap_err();
    assert!(err.message.contains("vacia"));
    assert!(runner.0.is_empty());
}

#[tokio::test]
async fn only_recent_history_is_sent_and_text_is_streamed() {
    let history: Vec<SetupTurn> = (0..30)
        .map(|i| SetupTurn {
            role: if i % 2 == 0 {
                Role::User
            } else {
                Role::Assistant
            },
            content: format!("turno-{i:02}"),
        })
        .collect();
    let mut runner = Capture(vec![]);
    let mut streamed = String::new();
    let answer = reviewlens_app::agent_setup_help(
        &target(),
        "macos",
        &history,
        "y ahora?",
        &mut runner,
        &mut |t| streamed.push_str(&t),
    )
    .await
    .unwrap();
    assert_eq!(answer, "Paso 1");
    assert_eq!(streamed, "Paso 1");
    let prompt = &runner.0[0];
    assert!(!prompt.contains("turno-17"));
    assert!(prompt.contains("turno-18") && prompt.contains("turno-29"));
}
