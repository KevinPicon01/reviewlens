//! Contrato del setup de agentes, casos 5 y 6.

use reviewlens_app::App;
use reviewlens_core::{AgentKind, ErrorCode};

async fn app(dir: &std::path::Path) -> App {
    let store = reviewlens_storage::Store::open(&dir.join("db.sqlite"))
        .await
        .unwrap();
    App::new(store)
}

// Caso 5
#[tokio::test]
async fn selected_agent_is_persisted_with_default() {
    let dir = tempfile::tempdir().unwrap();
    {
        let app = app(dir.path()).await;
        assert_eq!(app.selected_agent().await.unwrap(), AgentKind::ClaudeCode);
        app.set_selected_agent(AgentKind::Codex).await.unwrap();
    }
    let app = app(dir.path()).await;
    assert_eq!(app.selected_agent().await.unwrap(), AgentKind::Codex);
}

// Caso 6
#[tokio::test]
async fn unsupported_agent_cannot_run() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path()).await;
    assert_eq!(
        app.require_supported_agent().await.unwrap(),
        AgentKind::ClaudeCode
    );
    app.set_selected_agent(AgentKind::Copilot).await.unwrap();
    let err = app.require_supported_agent().await.unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    assert!(
        err.message.contains("GitHub Copilot CLI"),
        "{}",
        err.message
    );
}
