//! Contrato E2, casos 19 a 22 (tmp/test-first/E2-analisis/casos.md).

mod support;

use std::path::PathBuf;

use reviewlens_agents::claude_code::ClaudeCode;
use reviewlens_analysis::{BatchRunner, inventory};
use reviewlens_app::{App, ClaudeRunner};
use reviewlens_core::{AppError, ErrorCode};
use serde_json::{Value, json};
use support::{fixture, snapshot};
use tokio_util::sync::CancellationToken;

struct AllInOne;

impl BatchRunner for AllInOne {
    async fn run(&mut self, prompt: String, _schema: String) -> Result<Value, AppError> {
        let ids: Vec<String> = ["f0m", "f1m", "f2m"]
            .iter()
            .filter(|id| prompt.contains(*id))
            .map(|s| s.to_string())
            .collect();
        Ok(
            json!({"blocks": [{"title": "Todo", "intent": "i", "category": "refactor", "risk": "low",
            "riskReasons": [], "fragmentIds": ids, "evidence": [], "questions": [], "findings": []}]}),
        )
    }
}

struct Failing;

impl BatchRunner for Failing {
    async fn run(&mut self, _prompt: String, _schema: String) -> Result<Value, AppError> {
        Err(AppError::new(ErrorCode::NotAuthenticated, "login"))
    }
}

async fn app(work: &std::path::Path) -> App {
    let store = reviewlens_storage::Store::open(&work.join("db.sqlite"))
        .await
        .unwrap();
    App::new(store).with_work_dir(work.join("work"))
}

// Caso 19
#[tokio::test]
async fn analyze_without_repo_uses_empty_view() {
    let f = fixture();
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path()).await;
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    let view = app.prepare_agent_view(&saved).await.unwrap();
    assert!(view.path.is_dir());
    assert_eq!(std::fs::read_dir(&view.path).unwrap().count(), 0);
    let analysis = app
        .analyze(
            &saved.id,
            &mut AllInOne,
            view.warnings,
            &CancellationToken::new(),
            &mut |_| {},
        )
        .await
        .unwrap();
    assert!(
        analysis
            .warnings
            .iter()
            .any(|w| w.contains("solo ve el diff")),
        "{:?}",
        analysis.warnings
    );
    assert_eq!(analysis.coverage.unclassified_lines, 0);
    assert_eq!(app.analysis(&saved.id).await.unwrap(), Some(analysis));
}

// Caso 20
#[tokio::test]
async fn agent_view_contains_changed_files_at_head() {
    let f = fixture();
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path()).await;
    app.link_repo("octo", "demo", &f.local).await.unwrap();
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    let saved = app.fetch_objects(&saved.id).await.unwrap();
    let view = app.prepare_agent_view(&saved).await.unwrap();
    let user = std::fs::read_to_string(view.path.join("app/models/user.rb")).unwrap();
    let head_user = support::git(
        &f.origin,
        &["show", &format!("{}:app/models/user.rb", f.head)],
    );
    assert_eq!(user.trim_end(), head_user.trim_end());
    assert!(view.path.join("lib/new_name.rb").exists());
    assert!(!view.warnings.iter().any(|w| w.contains("solo ve el diff")));
}

// Caso 22
#[tokio::test]
async fn failed_analysis_keeps_previous() {
    let f = fixture();
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path()).await;
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    let first = app
        .analyze(
            &saved.id,
            &mut AllInOne,
            vec![],
            &CancellationToken::new(),
            &mut |_| {},
        )
        .await
        .unwrap();
    let err = app
        .analyze(
            &saved.id,
            &mut Failing,
            vec![],
            &CancellationToken::new(),
            &mut |_| {},
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAuthenticated);
    assert_eq!(app.analysis(&saved.id).await.unwrap(), Some(first));
    assert_eq!(inventory(&saved).len(), 3);
}

fn fake_claude() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../reviewlens-agents/tests/fixtures/fake-claude")
}

async fn run_fake(mode: &str) -> Result<Value, AppError> {
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join(".fake-mode"), mode).unwrap();
    let agent = ClaudeCode::with_executable(fake_claude());
    let mut runner = ClaudeRunner::new(agent, work.path().to_path_buf(), CancellationToken::new());
    runner.run("prompt".into(), "{}".into()).await
}

// Caso 21
#[tokio::test]
async fn claude_runner_maps_results() {
    assert_eq!(
        run_fake("structured").await.unwrap(),
        json!({"blocks": [{"id": "b1"}]})
    );
    assert_eq!(
        run_fake("auth").await.unwrap_err().code,
        ErrorCode::NotAuthenticated
    );
    assert_eq!(
        run_fake("success").await.unwrap_err().code,
        ErrorCode::ParseError
    );
}

// La actividad del agente (herramientas de lectura) llega a quien muestra el progreso.
#[tokio::test]
async fn claude_runner_reports_agent_activity() {
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join(".fake-mode"), "tool").unwrap();
    let agent = ClaudeCode::with_executable(fake_claude());
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = seen.clone();
    let mut runner = ClaudeRunner::new(agent, work.path().to_path_buf(), CancellationToken::new())
        .with_activity(move |a| sink.lock().unwrap().push(a));
    let _ = runner.run("prompt".into(), "{}".into()).await;
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!(seen[0].tool, "Read");
    assert!(!seen[0].denied);
    assert!(
        seen[0]
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("hello.txt"))
    );
}
