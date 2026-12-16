//! Contrato E5 borradores (tmp/test-first/E5-borradores/casos.md).

use std::sync::{Arc, Mutex};

use reviewlens_app::{App, GitHub, ThreadSource};
use reviewlens_core::{
    AppError, DraftInput, DraftStatus, ErrorCode, PrRef, PullRequestMeta, RemoteComment,
    RemoteReview, ReviewEvent, Side, Snapshot,
};

const DIFF: &str = "diff --git a/src/app.rs b/src/app.rs
index 1111111..2222222 100644
--- a/src/app.rs
+++ b/src/app.rs
@@ -1,3 +1,3 @@
 one
-two
+TWO
 three
";
const DIFF2: &str = "diff --git a/src/app.rs b/src/app.rs
index 1111111..3333333 100644
--- a/src/app.rs
+++ b/src/app.rs
@@ -1,3 +1,3 @@
 one
-two
-three
+TWO
+THREE
";
const HEAD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const OTHER: &str = "cccccccccccccccccccccccccccccccccccccccc";

fn snapshot(diff: &str, head: &str) -> Snapshot {
    Snapshot {
        id: String::new(),
        pr: PrRef {
            owner: "octo".into(),
            repo: "demo".into(),
            number: 9,
        },
        meta: PullRequestMeta {
            title: "t".into(),
            body: String::new(),
            author: "ana".into(),
            state: "OPEN".into(),
            is_draft: false,
            base_ref_name: "main".into(),
            head_ref_name: "feat".into(),
            base_sha: "a".repeat(40),
            head_sha: head.into(),
            url: "https://github.com/octo/demo/pull/9".into(),
            additions: 2,
            deletions: 2,
            changed_files: 1,
        },
        files: reviewlens_diff::parse(diff.as_bytes()).unwrap(),
        diff_hash: format!("h-{head}"),
        merge_base: None,
        imported_at: "2026-12-08T00:00:00Z".into(),
    }
}

#[derive(Clone)]
struct Fake {
    head: Arc<Mutex<String>>,
    post: Arc<Mutex<Result<RemoteComment, AppError>>>,
    posted: Arc<Mutex<Vec<String>>>,
    remote: Arc<Mutex<Vec<RemoteComment>>>,
}

fn remote_comment(id: u64, author: &str, line: u32, body: &str) -> RemoteComment {
    RemoteComment {
        id,
        in_reply_to: None,
        author: author.into(),
        body: body.into(),
        path: "src/app.rs".into(),
        side: Some(Side::Right),
        line: Some(line),
        start_line: None,
        created_at: "2026-12-08T00:00:00Z".into(),
        html_url: Some(format!("https://github.com/c/{id}")),
    }
}

impl Fake {
    fn new() -> Self {
        Self {
            head: Arc::new(Mutex::new(HEAD.into())),
            post: Arc::new(Mutex::new(Ok(remote_comment(77, "kevin", 2, "x")))),
            posted: Arc::new(Mutex::new(Vec::new())),
            remote: Arc::new(Mutex::new(Vec::new())),
        }
    }
    fn posts(&self) -> Vec<String> {
        self.posted.lock().unwrap().clone()
    }
}

impl GitHub for Fake {
    async fn account(&self) -> Result<String, AppError> {
        Ok("kevin".into())
    }
    async fn head_sha(&self, _pr: &PrRef) -> Result<String, AppError> {
        Ok(self.head.lock().unwrap().clone())
    }
    async fn post_review(&self, _pr: &PrRef, _payload: &str) -> Result<RemoteReview, AppError> {
        unreachable!("no se usa")
    }
    async fn list_reviews(&self, _pr: &PrRef) -> Result<Vec<RemoteReview>, AppError> {
        Ok(Vec::new())
    }
}

impl ThreadSource for Fake {
    async fn list_review_comments(&self, _pr: &PrRef) -> Result<Vec<RemoteComment>, AppError> {
        Ok(self.remote.lock().unwrap().clone())
    }
    async fn reply_comment(
        &self,
        _pr: &PrRef,
        _id: u64,
        _body: &str,
    ) -> Result<RemoteComment, AppError> {
        unreachable!("no se usa")
    }
    async fn post_comment(&self, _pr: &PrRef, payload: &str) -> Result<RemoteComment, AppError> {
        self.posted.lock().unwrap().push(payload.to_string());
        self.post.lock().unwrap().clone()
    }
    async fn thread_states(
        &self,
        _pr: &PrRef,
    ) -> Result<Vec<reviewlens_core::ThreadState>, AppError> {
        Ok(vec![])
    }
    async fn set_thread_resolved(&self, _id: &str, _r: bool) -> Result<bool, AppError> {
        unreachable!("no se usa")
    }
}

async fn setup() -> (tempfile::TempDir, App, String) {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store);
    let id = app
        .register_snapshot(snapshot(DIFF, HEAD))
        .await
        .unwrap()
        .id;
    (dir, app, id)
}

fn at(line: u32, body: &str) -> DraftInput {
    DraftInput {
        path: Some("src/app.rs".into()),
        side: Side::Right,
        line: Some(line),
        start_line: None,
        body: body.into(),
    }
}

fn general(body: &str) -> DraftInput {
    DraftInput {
        path: None,
        side: Side::Right,
        line: None,
        start_line: None,
        body: body.into(),
    }
}

#[tokio::test]
async fn caso1_2_approval_and_edit_retracts_it() {
    let (_d, app, id) = setup().await;
    let d = app.create_draft(&id, at(2, "Por que?")).await.unwrap();
    let approved = app.approve_draft(&d.id, d.version).await.unwrap();
    assert_eq!(approved.status, DraftStatus::Approved);
    assert_eq!(approved.version, d.version + 1);
    assert_eq!(
        app.approve_draft(&d.id, d.version).await.unwrap_err().code,
        ErrorCode::Conflict
    );
    assert_eq!(
        app.approve_draft(&d.id, approved.version)
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    let edited = app
        .update_draft(&d.id, "Por que asi?", approved.version)
        .await
        .unwrap();
    assert_eq!(edited.status, DraftStatus::Pending);
}

#[tokio::test]
async fn caso3_discard_and_restore() {
    let (_d, app, id) = setup().await;
    let d = app.create_draft(&id, at(2, "x")).await.unwrap();
    let gone = app.discard_draft(&d.id, d.version).await.unwrap();
    assert_eq!(gone.status, DraftStatus::Discarded);
    assert_eq!(app.list_drafts(&id).await.unwrap().len(), 1, "se conserva");
    let back = app.restore_draft(&d.id, gone.version).await.unwrap();
    assert_eq!(back.status, DraftStatus::Pending);
}

#[tokio::test]
async fn caso4_final_review_only_includes_approved() {
    let (_d, app, id) = setup().await;
    let gh = Fake::new();
    let a = app.create_draft(&id, at(2, "aprobado")).await.unwrap();
    app.approve_draft(&a.id, a.version).await.unwrap();
    app.create_draft(&id, at(3, "sin aprobar")).await.unwrap();
    let preview = app
        .preview_review(&gh, &id, ReviewEvent::Comment, "")
        .await
        .unwrap();
    assert_eq!(preview.comments.len(), 1);
    assert_eq!(preview.comments[0].body, "aprobado");
    assert!(!preview.payload.contains("sin aprobar"));
    assert!(
        preview.warnings.iter().any(|w| w.contains("1 borrador")),
        "{:?}",
        preview.warnings
    );
}

#[tokio::test]
async fn caso5_6_single_comment_preview_and_publish() {
    let (_d, app, id) = setup().await;
    let gh = Fake::new();
    let d = app
        .create_draft(
            &id,
            DraftInput {
                start_line: Some(1),
                ..at(2, "Rango")
            },
        )
        .await
        .unwrap();
    let preview = app.preview_comment(&gh, &d.id).await.unwrap();
    assert_eq!(preview.identity, "kevin");
    let json: serde_json::Value = serde_json::from_str(&preview.payload).unwrap();
    assert_eq!(json["body"], "Rango");
    assert_eq!(json["commit_id"], HEAD);
    assert_eq!(json["path"], "src/app.rs");
    assert_eq!(json["line"], 2);
    assert_eq!(json["side"], "RIGHT");
    assert_eq!(json["start_line"], 1);
    assert_eq!(json["start_side"], "RIGHT");

    let err = app.publish_comment(&gh, &d.id, "otro").await.unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    *gh.head.lock().unwrap() = OTHER.into();
    let err = app
        .publish_comment(&gh, &d.id, &preview.payload_hash)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    assert!(gh.posts().is_empty());

    *gh.head.lock().unwrap() = HEAD.into();
    let done = app
        .publish_comment(&gh, &d.id, &preview.payload_hash)
        .await
        .unwrap();
    assert_eq!(done.status, DraftStatus::Published);
    assert_eq!(done.remote_url.as_deref(), Some("https://github.com/c/77"));
    assert_eq!(gh.posts().len(), 1);
    assert!(
        app.preview_comment(&gh, &d.id).await.is_err(),
        "ya publicado"
    );
}

#[tokio::test]
async fn caso7_timeout_is_reconciled_without_duplicates() {
    let (_d, app, id) = setup().await;
    let gh = Fake::new();
    *gh.post.lock().unwrap() = Err(AppError::new(ErrorCode::Timeout, "lento"));
    let d = app.create_draft(&id, at(2, "Hola")).await.unwrap();
    let hash = app.preview_comment(&gh, &d.id).await.unwrap().payload_hash;
    let unknown = app.publish_comment(&gh, &d.id, &hash).await.unwrap();
    assert_eq!(unknown.status, DraftStatus::Unconfirmed);
    assert_eq!(gh.posts().len(), 1);

    // Llego de verdad: el reintento lo encuentra y no vuelve a enviar.
    gh.remote.lock().unwrap().extend([
        remote_comment(5, "otra", 2, "Hola"),
        remote_comment(6, "kevin", 2, "Hola"),
    ]);
    let hash = app.preview_comment(&gh, &d.id).await.unwrap().payload_hash;
    let done = app.publish_comment(&gh, &d.id, &hash).await.unwrap();
    assert_eq!(done.status, DraftStatus::Published);
    assert_eq!(done.remote_url.as_deref(), Some("https://github.com/c/6"));
    assert_eq!(gh.posts().len(), 1);
}

#[tokio::test]
async fn caso8_drafts_follow_a_new_push() {
    let (_d, app, old) = setup().await;
    let same = app.create_draft(&old, at(1, "linea igual")).await.unwrap();
    app.approve_draft(&same.id, same.version).await.unwrap();
    app.create_draft(&old, at(3, "linea cambio")).await.unwrap();
    app.create_draft(&old, general("general")).await.unwrap();
    let pub_ = app.create_draft(&old, at(2, "descartado")).await.unwrap();
    app.discard_draft(&pub_.id, pub_.version).await.unwrap();

    let new = app
        .register_snapshot(snapshot(DIFF2, OTHER))
        .await
        .unwrap()
        .id;
    app.carry_drafts(&old, &new).await.unwrap();
    app.carry_drafts(&old, &new).await.unwrap();

    let moved = app.list_drafts(&new).await.unwrap();
    let summary: Vec<(&str, DraftStatus)> =
        moved.iter().map(|d| (d.body.as_str(), d.status)).collect();
    assert_eq!(
        summary,
        vec![
            ("linea igual", DraftStatus::Pending),
            ("linea cambio", DraftStatus::Obsolete),
            ("general", DraftStatus::Pending),
        ]
    );
    assert_eq!(
        app.list_drafts(&old).await.unwrap().len(),
        4,
        "historial intacto"
    );
}

#[tokio::test]
async fn caso9_reanchor_validates_and_resets() {
    let (_d, app, id) = setup().await;
    let d = app.create_draft(&id, at(2, "x")).await.unwrap();
    let err = app
        .reanchor_draft(&d.id, d.version, at(99, ""))
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    let moved = app
        .reanchor_draft(&d.id, d.version, at(3, ""))
        .await
        .unwrap();
    assert_eq!(moved.line, Some(3));
    assert_eq!(moved.body, "x");
    assert_eq!(moved.status, DraftStatus::Pending);
}
