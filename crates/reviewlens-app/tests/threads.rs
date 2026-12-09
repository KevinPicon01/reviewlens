//! Contrato E5 hilos, caso 4, y lectura de hilos agrupados.

mod support;

use std::sync::Mutex;

use reviewlens_app::{App, ThreadSource};
use reviewlens_core::{AppError, ErrorCode, PrRef, RemoteComment, Side};

#[derive(Default)]
struct FakeThreads {
    replies: Mutex<Vec<(u64, String)>>,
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
    let threads = app.threads(&FakeThreads::default(), &id).await.unwrap();
    assert_eq!(threads.len(), 1);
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
