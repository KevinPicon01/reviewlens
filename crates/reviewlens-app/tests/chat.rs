//! Contrato E3, casos 1, 2, 4 y 7 a 11 (tmp/test-first/E3-chat/casos.md).

mod support;

use std::sync::{Arc, Mutex};

use reviewlens_analysis::chat::ChatRunner;
use reviewlens_app::App;
use reviewlens_core::{AppError, ChatEvent, ErrorCode, MessageStatus, Role, Selection, Side};
use support::{fixture, snapshot};

enum Reply {
    Text(&'static str),
    CancelAfter(&'static str),
    FailAfter(&'static str),
}

struct Scripted {
    reply: Reply,
    prompts: Arc<Mutex<Vec<String>>>,
}

impl ChatRunner for Scripted {
    async fn run(
        &mut self,
        prompt: String,
        on_delta: &mut (dyn FnMut(String) + Send),
        _on_tool: &mut (dyn FnMut(String, Option<String>) + Send),
    ) -> Result<String, AppError> {
        self.prompts.lock().unwrap().push(prompt);
        match self.reply {
            Reply::Text(t) => {
                let (a, b) = t.split_at(t.len() / 2);
                on_delta(a.into());
                on_delta(b.into());
                Ok(t.into())
            }
            Reply::CancelAfter(t) => {
                on_delta(t.into());
                Err(AppError::new(ErrorCode::Cancelled, "cancelado"))
            }
            Reply::FailAfter(t) => {
                on_delta(t.into());
                Err(AppError::new(ErrorCode::Timeout, "lento"))
            }
        }
    }
}

fn runner(reply: Reply) -> Scripted {
    Scripted {
        reply,
        prompts: Arc::default(),
    }
}

async fn setup() -> (tempfile::TempDir, support::Fixture, App, String) {
    let f = fixture();
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store).with_work_dir(dir.path().join("work"));
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    (dir, f, app, saved.id)
}

// Caso 1
#[tokio::test]
async fn sessions_are_idempotent_per_scope() {
    let (_d, _f, app, id) = setup().await;
    let global = app.open_session(&id, None).await.unwrap();
    assert_eq!(app.open_session(&id, None).await.unwrap().id, global.id);
    let block = app.open_session(&id, Some("b1")).await.unwrap();
    assert_ne!(block.id, global.id);
    assert_eq!(block.block_id.as_deref(), Some("b1"));
    assert_eq!(
        app.open_session(&id, Some("b1")).await.unwrap().id,
        block.id
    );
}

// Caso 2
#[tokio::test]
async fn answered_question_is_persisted() {
    let (_d, _f, app, id) = setup().await;
    let session = app.open_session(&id, None).await.unwrap();
    let mut events = Vec::new();
    let mut r = runner(Reply::Text("Respuesta completa"));
    let answer = app
        .chat(&session.id, "Que cambia?", None, &mut r, &mut |e| {
            events.push(e)
        })
        .await
        .unwrap();
    assert_eq!(answer.role, Role::Assistant);
    assert_eq!(answer.status, MessageStatus::Complete);
    assert_eq!(answer.content, "Respuesta completa");
    assert!(matches!(events.first(), Some(ChatEvent::Accepted { .. })));
    let deltas: String = events
        .iter()
        .filter_map(|e| match e {
            ChatEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(deltas, "Respuesta completa");
    assert!(matches!(events.last(), Some(ChatEvent::Done { .. })));
    let stored = app.open_session(&id, None).await.unwrap();
    assert_eq!(stored.messages.len(), 2);
    assert_eq!(stored.messages[0].content, "Que cambia?");
    assert_eq!(stored.messages[1], answer);
}

// Caso 4
#[tokio::test]
async fn references_are_checked_against_the_file_when_repo_is_available() {
    let (_d, f, app, id) = setup().await;
    app.link_repo("octo", "demo", &f.local).await.unwrap();
    app.fetch_objects(&id).await.unwrap();
    let session = app.open_session(&id, None).await.unwrap();
    let mut r = runner(Reply::Text(
        "[ref:app/models/user.rb#L1-L2] y [ref:app/models/user.rb#L1-L99]",
    ));
    let answer = app
        .chat(&session.id, "x", None, &mut r, &mut |_| {})
        .await
        .unwrap();
    assert_eq!(answer.references.len(), 2);
    assert!(answer.references[0].valid);
    assert!(!answer.references[1].valid, "fin mas alla del archivo");
}

// Caso 7
#[tokio::test]
async fn cancelled_answer_keeps_partial_text() {
    let (_d, _f, app, id) = setup().await;
    let session = app.open_session(&id, None).await.unwrap();
    let mut r = runner(Reply::CancelAfter("a medias"));
    let err = app
        .chat(&session.id, "pregunta", None, &mut r, &mut |_| {})
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Cancelled);
    let stored = app.open_session(&id, None).await.unwrap();
    assert_eq!(stored.messages.len(), 2);
    assert_eq!(stored.messages[1].content, "a medias");
    assert_eq!(stored.messages[1].status, MessageStatus::Cancelled);
}

// Caso 8
#[tokio::test]
async fn agent_error_is_not_saved_as_complete() {
    let (_d, _f, app, id) = setup().await;
    let session = app.open_session(&id, None).await.unwrap();
    let mut events = Vec::new();
    let mut r = runner(Reply::FailAfter("parcial"));
    let err = app
        .chat(&session.id, "pregunta", None, &mut r, &mut |e| {
            events.push(e)
        })
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Timeout);
    let stored = app.open_session(&id, None).await.unwrap();
    assert_eq!(stored.messages[0].role, Role::User);
    assert_eq!(stored.messages[1].status, MessageStatus::Error);
    assert!(matches!(events.last(), Some(ChatEvent::Failed { .. })));
}

// Caso 9 y 11
#[tokio::test]
async fn invalid_input_is_rejected_without_saving() {
    let (_d, _f, app, id) = setup().await;
    let session = app.open_session(&id, None).await.unwrap();
    let bad = |path: &str, start: u32, end: u32| Selection {
        path: path.into(),
        side: Side::Right,
        start_line: start,
        end_line: end,
    };
    let mut r = runner(Reply::Text("no deberia llamarse"));
    for selection in [
        bad("/etc/passwd", 1, 1),
        bad("app/models/user.rb", 3, 1),
        bad("app/models/user.rb", 0, 1),
    ] {
        let err = app
            .chat(&session.id, "x", Some(selection), &mut r, &mut |_| {})
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidInput);
    }
    for question in ["   ".to_string(), "x".repeat(20_001)] {
        let err = app
            .chat(&session.id, &question, None, &mut r, &mut |_| {})
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidInput);
    }
    assert!(r.prompts.lock().unwrap().is_empty());
    assert!(
        app.open_session(&id, None)
            .await
            .unwrap()
            .messages
            .is_empty()
    );
}

// Caso 6 en la capa de app: la seleccion y el historial llegan al prompt.
#[tokio::test]
async fn selection_and_history_reach_the_prompt() {
    let (_d, f, app, id) = setup().await;
    app.link_repo("octo", "demo", &f.local).await.unwrap();
    app.fetch_objects(&id).await.unwrap();
    let session = app.open_session(&id, None).await.unwrap();
    let mut first = runner(Reply::Text("primera respuesta"));
    app.chat(
        &session.id,
        "primera pregunta",
        None,
        &mut first,
        &mut |_| {},
    )
    .await
    .unwrap();
    let mut second = runner(Reply::Text("ok"));
    let selection = Selection {
        path: "app/models/user.rb".into(),
        side: Side::Right,
        start_line: 1,
        end_line: 1,
    };
    app.chat(
        &session.id,
        "segunda",
        Some(selection),
        &mut second,
        &mut |_| {},
    )
    .await
    .unwrap();
    let prompt = second.prompts.lock().unwrap()[0].clone();
    assert!(prompt.contains("primera respuesta"));
    assert!(prompt.contains("1: class User"), "{prompt}");
}

// Caso 10
#[tokio::test]
async fn delete_session_removes_history() {
    let (_d, _f, app, id) = setup().await;
    let session = app.open_session(&id, None).await.unwrap();
    let mut r = runner(Reply::Text("hola"));
    app.chat(&session.id, "x", None, &mut r, &mut |_| {})
        .await
        .unwrap();
    app.delete_session(&session.id).await.unwrap();
    let fresh = app.open_session(&id, None).await.unwrap();
    assert_ne!(fresh.id, session.id);
    assert!(fresh.messages.is_empty());
}

// El id del hallazgo en pantalla se resuelve en el analisis guardado y su codigo llega al prompt.
#[tokio::test]
async fn focused_finding_reaches_the_prompt() {
    use reviewlens_core::{
        Analysis, Block, Category, Confidence, Coverage, Evidence, EvidenceKind, Finding, Risk,
        Severity,
    };
    let (_d, f, app, id) = setup().await;
    app.link_repo("octo", "demo", &f.local).await.unwrap();
    app.fetch_objects(&id).await.unwrap();
    let finding = Finding {
        id: "h1".into(),
        severity: Severity::Major,
        title: "Hallazgo en pantalla".into(),
        hypothesis: "explicacion".into(),
        impact: "impacto".into(),
        suggestion: String::new(),
        evidence: vec![Evidence {
            path: "app/models/user.rb".into(),
            side: Side::Right,
            start_line: 1,
            end_line: 1,
            kind: EvidenceKind::Observation,
            note: String::new(),
        }],
        confidence: Confidence::High,
        verification: "unverified".into(),
    };
    app.store()
        .save_analysis(&Analysis {
            snapshot_id: id.clone(),
            adapter: "fake".into(),
            prompt_version: "v".into(),
            created_at: String::new(),
            fragments: vec![],
            blocks: vec![Block {
                id: "b1".into(),
                title: "Bloque".into(),
                intent: String::new(),
                category: Category::Fix,
                risk: Risk::Low,
                risk_reasons: vec![],
                fragment_ids: vec![],
                evidence: vec![],
                questions: vec![],
                findings: vec![finding],
                unclassified: false,
                scope: None,
                scope_reason: String::new(),
            }],
            coverage: Coverage {
                total_lines: 0,
                covered_lines: 0,
                unclassified_lines: 0,
            },
            warnings: vec![],
        })
        .await
        .unwrap();
    let session = app.open_session(&id, Some("b1")).await.unwrap();
    let mut r = runner(Reply::Text("ok"));
    app.chat_about(
        &session.id,
        "aca puede fallar?",
        None,
        Some("h1"),
        &mut r,
        &mut |_| {},
    )
    .await
    .unwrap();
    let prompt = r.prompts.lock().unwrap()[0].clone();
    assert!(prompt.contains("Hallazgo en pantalla"), "{prompt}");
    assert!(prompt.contains("1: class User"), "{prompt}");

    // Un id que no existe no rompe la pregunta: se responde sin foco.
    let mut other = runner(Reply::Text("ok"));
    app.chat_about(
        &session.id,
        "y esto?",
        None,
        Some("nope"),
        &mut other,
        &mut |_| {},
    )
    .await
    .unwrap();
    assert!(!other.prompts.lock().unwrap()[0].contains("<<<EN PANTALLA"));
}
