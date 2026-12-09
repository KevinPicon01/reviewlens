//! Contrato E5 hilos, caso 4, y lectura de hilos agrupados.

mod support;

use std::sync::Mutex;

use reviewlens_app::{App, ThreadSource};
use reviewlens_core::{AppError, ErrorCode, PrRef, RemoteComment, Side, ThreadState};

#[derive(Default)]
struct FakeThreads {
    replies: Mutex<Vec<(u64, String)>>,
    /// `None`: la consulta de estados falla.
    states: Option<Vec<ThreadState>>,
    mutations: Mutex<Vec<(String, bool)>>,
}

fn state(root: u64, resolved: bool, can_resolve: bool, can_unresolve: bool) -> ThreadState {
    ThreadState {
        node_id: format!("PRRT_{root}"),
        root_id: root,
        resolved,
        resolved_by: None,
        can_resolve,
        can_unresolve,
    }
}

fn with_states(states: Vec<ThreadState>) -> FakeThreads {
    FakeThreads {
        states: Some(states),
        ..FakeThreads::default()
    }
}

fn comment(id: u64, reply_to: Option<u64>, body: &str) -> RemoteComment {
    RemoteComment {
        id,
        in_reply_to: reply_to,
        author: "ana".into(),
        body: body.into(),
        path: "app/models/user.rb".into(),
        side: Some(Side::Right),
        line: Some(3),
        start_line: None,
        created_at: format!("2026-12-0{id}T00:00:00Z"),
        html_url: None,
    }
}

impl ThreadSource for FakeThreads {
    async fn list_review_comments(&self, _pr: &PrRef) -> Result<Vec<RemoteComment>, AppError> {
        Ok(vec![
            comment(2, Some(1), "respuesta"),
            comment(1, None, "raiz"),
        ])
    }
    async fn reply_comment(
        &self,
        _pr: &PrRef,
        id: u64,
        body: &str,
    ) -> Result<RemoteComment, AppError> {
        self.replies.lock().unwrap().push((id, body.to_string()));
        Ok(comment(3, Some(id), body))
    }
    async fn post_comment(&self, _pr: &PrRef, _payload: &str) -> Result<RemoteComment, AppError> {
        unreachable!("no se usa")
    }
    async fn thread_states(&self, _pr: &PrRef) -> Result<Vec<ThreadState>, AppError> {
        self.states
            .clone()
            .ok_or_else(|| AppError::new(ErrorCode::ExternalCommandFailed, "graphql caido"))
    }
    async fn set_thread_resolved(&self, node_id: &str, resolved: bool) -> Result<bool, AppError> {
        self.mutations
            .lock()
            .unwrap()
            .push((node_id.to_string(), resolved));
        Ok(resolved)
    }
}

async fn setup() -> (tempfile::TempDir, App, String) {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store);
    let f = support::fixture();
    let id = app
        .register_snapshot(support::snapshot(&f))
        .await
        .unwrap()
        .id;
    (dir, app, id)
}

#[tokio::test]
async fn threads_are_grouped() {
    let (_d, app, id) = setup().await;
    let list = app
        .threads(&with_states(vec![state(1, true, false, true)]), &id)
        .await
        .unwrap();
    assert_eq!(list.warning, None);
    let threads = list.threads;
    assert_eq!(threads.len(), 1);
    assert!(threads[0].resolved);
    assert_eq!(threads[0].node_id.as_deref(), Some("PRRT_1"));
    assert_eq!(threads[0].comments.len(), 2);
    assert_eq!(threads[0].comments[0].body, "raiz");
}

#[tokio::test]
async fn reply_validates_body_before_sending() {
    let (_d, app, id) = setup().await;
    let fake = FakeThreads::default();
    for bad in ["", "   ", &"x".repeat(65_001)] {
        let err = app.reply_thread(&fake, &id, 1, bad).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidInput);
    }
    assert!(fake.replies.lock().unwrap().is_empty());

    let created = app
        .reply_thread(&fake, &id, 1, "  De acuerdo  ")
        .await
        .unwrap();
    assert_eq!(created.in_reply_to, Some(1));
    assert_eq!(
        *fake.replies.lock().unwrap(),
        vec![(1, "De acuerdo".to_string())]
    );
}

/// Caso 8: si fallan los estados, la conversacion se muestra igual, con aviso.
#[tokio::test]
async fn threads_survive_state_failure_with_warning() {
    let (_d, app, id) = setup().await;
    let list = app.threads(&FakeThreads::default(), &id).await.unwrap();
    assert_eq!(list.threads.len(), 1);
    assert!(!list.threads[0].resolved);
    assert!(!list.threads[0].can_resolve);
    let warning = list.warning.expect("aviso");
    assert!(warning.contains("graphql caido"), "{warning}");
}

/// Caso 9: resuelve con estados frescos y valida antes de mutar.
#[tokio::test]
async fn set_thread_resolved_checks_fresh_state() {
    let (_d, app, id) = setup().await;

    let fake = with_states(vec![state(1, false, true, false)]);
    let st = app.set_thread_resolved(&fake, &id, 1, true).await.unwrap();
    assert!(st.resolved);
    assert_eq!(
        *fake.mutations.lock().unwrap(),
        vec![("PRRT_1".to_string(), true)]
    );

    // Ya en el estado pedido: no muta.
    let fake = with_states(vec![state(1, true, false, true)]);
    let st = app.set_thread_resolved(&fake, &id, 1, true).await.unwrap();
    assert!(st.resolved);
    assert!(fake.mutations.lock().unwrap().is_empty());

    // Reabrir.
    let fake = with_states(vec![state(1, true, false, true)]);
    let st = app.set_thread_resolved(&fake, &id, 1, false).await.unwrap();
    assert!(!st.resolved);
    assert_eq!(
        *fake.mutations.lock().unwrap(),
        vec![("PRRT_1".to_string(), false)]
    );

    // Sin permiso.
    let fake = with_states(vec![state(1, false, false, false)]);
    let err = app
        .set_thread_resolved(&fake, &id, 1, true)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    let fake = with_states(vec![state(1, true, true, false)]);
    let err = app
        .set_thread_resolved(&fake, &id, 1, false)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    assert!(fake.mutations.lock().unwrap().is_empty());

    // Hilo inexistente.
    let fake = with_states(vec![state(1, false, true, false)]);
    let err = app
        .set_thread_resolved(&fake, &id, 7, true)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
    assert!(fake.mutations.lock().unwrap().is_empty());
}
