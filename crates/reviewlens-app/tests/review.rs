//! Contrato E4, casos 7 a 17 (tmp/test-first/E4-publicacion/casos.md).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use reviewlens_app::{App, GitHub};
use reviewlens_core::{
    Analysis, AppError, Block, BlockState, Category, Coverage, DraftInput, DraftStatus, ErrorCode,
    Fragment, PrRef, PublicationStatus, PullRequestMeta, RemoteReview, ReviewEvent, Risk, Side,
    Snapshot,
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
const HEAD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const OTHER: &str = "cccccccccccccccccccccccccccccccccccccccc";

fn snapshot() -> Snapshot {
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
            head_sha: HEAD.into(),
            url: "https://github.com/octo/demo/pull/9".into(),
            additions: 1,
            deletions: 1,
            changed_files: 1,
        },
        files: reviewlens_diff::parse(DIFF.as_bytes()).unwrap(),
        diff_hash: "h".into(),
        merge_base: None,
        imported_at: "2026-12-08T00:00:00Z".into(),
    }
}

#[derive(Clone, Default)]
struct FakeGitHub {
    heads: Arc<Mutex<VecDeque<String>>>,
    post: Arc<Mutex<Option<Result<RemoteReview, AppError>>>>,
    remote: Arc<Mutex<Vec<RemoteReview>>>,
    posted: Arc<Mutex<Vec<String>>>,
}

impl FakeGitHub {
    fn new(heads: &[&str], post: Result<RemoteReview, AppError>) -> Self {
        let gh = Self::default();
        *gh.heads.lock().unwrap() = heads.iter().map(|s| s.to_string()).collect();
        *gh.post.lock().unwrap() = Some(post);
        gh
    }
    fn posts(&self) -> Vec<String> {
        self.posted.lock().unwrap().clone()
    }
    fn set_post(&self, post: Result<RemoteReview, AppError>) {
        *self.post.lock().unwrap() = Some(post);
    }
    fn set_reviews(&self, reviews: Vec<RemoteReview>) {
        *self.remote.lock().unwrap() = reviews;
    }
}

impl GitHub for FakeGitHub {
    async fn account(&self) -> Result<String, AppError> {
        Ok("kevin".into())
    }
    async fn head_sha(&self, _pr: &PrRef) -> Result<String, AppError> {
        let mut heads = self.heads.lock().unwrap();
        Ok(if heads.len() > 1 {
            heads.pop_front().unwrap()
        } else {
            heads.front().cloned().unwrap_or_else(|| HEAD.into())
        })
    }
    async fn post_review(&self, _pr: &PrRef, payload: &str) -> Result<RemoteReview, AppError> {
        self.posted.lock().unwrap().push(payload.to_string());
        self.post.lock().unwrap().clone().expect("post configurado")
    }
    async fn list_reviews(&self, _pr: &PrRef) -> Result<Vec<RemoteReview>, AppError> {
        Ok(self.remote.lock().unwrap().clone())
    }
}

fn remote(id: u64, user: &str, commit: &str, body: &str) -> RemoteReview {
    RemoteReview {
        id,
        user: user.into(),
        commit_id: commit.into(),
        body: body.into(),
        html_url: Some(format!("https://github.com/r/{id}")),
    }
}

async fn setup() -> (tempfile::TempDir, App, String) {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store);
    let saved = app.register_snapshot(snapshot()).await.unwrap();
    (dir, app, saved.id)
}

fn anchored(line: u32, body: &str) -> DraftInput {
    DraftInput {
        path: Some("src/app.rs".into()),
        side: Side::Right,
        line: Some(line),
        start_line: None,
        body: body.into(),
    }
}

async fn with_blocks(app: &App, id: &str) {
    let block = |bid: &str| Block {
        id: bid.into(),
        title: bid.into(),
        intent: String::new(),
        category: Category::Feature,
        risk: Risk::Low,
        risk_reasons: vec![],
        fragment_ids: if bid == "b1" {
            vec!["f0h0".into()]
        } else {
            vec![]
        },
        evidence: vec![],
        questions: vec![],
        findings: vec![],
        unclassified: false,
        scope: None,
        scope_reason: String::new(),
    };
    app.store()
        .save_analysis(&Analysis {
            snapshot_id: id.into(),
            adapter: "fake".into(),
            prompt_version: "v".into(),
            created_at: String::new(),
            fragments: vec![Fragment {
                id: "f0h0".into(),
                file_index: 0,
                hunk_index: Some(0),
                path: "src/app.rs".into(),
                additions: 1,
                deletions: 1,
            }],
            blocks: vec![block("b1"), block("b2")],
            coverage: Coverage {
                total_lines: 2,
                covered_lines: 2,
                unclassified_lines: 0,
            },
            warnings: vec![],
        })
        .await
        .unwrap();
}

// Caso 7
#[tokio::test]
async fn draft_crud_with_validation_and_versions() {
    let (_d, app, id) = setup().await;
    let d = app
        .create_draft(&id, anchored(2, "Por que?"))
        .await
        .unwrap();
    assert_eq!((d.status, d.version), (DraftStatus::Pending, 1));
    let general = app
        .create_draft(
            &id,
            DraftInput {
                path: None,
                side: Side::Right,
                line: None,
                start_line: None,
                body: "General".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        app.create_draft(&id, anchored(99, "x"))
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    assert_eq!(
        app.create_draft(&id, anchored(2, "   "))
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );

    let updated = app.update_draft(&d.id, "Editado", 1).await.unwrap();
    assert_eq!((updated.body.as_str(), updated.version), ("Editado", 2));
    assert_eq!(
        app.update_draft(&d.id, "Viejo", 1).await.unwrap_err().code,
        ErrorCode::Conflict
    );

    let list = app.list_drafts(&id).await.unwrap();
    assert_eq!(
        list.iter().map(|x| x.id.clone()).collect::<Vec<_>>(),
        vec![d.id.clone(), general.id.clone()]
    );
    app.delete_draft(&general.id).await.unwrap();
    assert_eq!(app.list_drafts(&id).await.unwrap().len(), 1);
}

// Caso 8
#[tokio::test]
async fn block_state_is_persisted() {
    let (_d, app, id) = setup().await;
    with_blocks(&app, &id).await;
    app.set_block_state(&id, "b1", BlockState::Reviewed)
        .await
        .unwrap();
    let states = app.block_states(&id).await.unwrap();
    assert_eq!(states.len(), 1);
    assert_eq!(
        (states[0].block_id.as_str(), states[0].state),
        ("b1", BlockState::Reviewed)
    );
    assert!(
        app.set_block_state(&id, "b99", BlockState::Reviewed)
            .await
            .is_err()
    );
    app.set_block_state(&id, "b1", BlockState::Unreviewed)
        .await
        .unwrap();
    assert_eq!(
        app.block_states(&id).await.unwrap()[0].state,
        BlockState::Unreviewed
    );
}

// Caso 9
#[tokio::test]
async fn preview_shows_exact_payload_and_warnings() {
    let (_d, app, id) = setup().await;
    with_blocks(&app, &id).await;
    app.set_block_state(&id, "b1", BlockState::Reviewed)
        .await
        .unwrap();
    approved(&app, &id, anchored(2, "Por que?")).await;
    let gh = FakeGitHub::new(&[HEAD], Ok(remote(1, "kevin", HEAD, "")));
    let preview = app
        .preview_review(&gh, &id, ReviewEvent::Comment, "Resumen")
        .await
        .unwrap();
    assert_eq!(
        (
            preview.identity.as_str(),
            preview.repo.as_str(),
            preview.number
        ),
        ("kevin", "octo/demo", 9)
    );
    assert_eq!(preview.head_sha, HEAD);
    assert_eq!(preview.comments.len(), 1);
    assert!(preview.payload.contains("\"commit_id\":\"bbbb"));
    assert_eq!(preview.payload_hash.len(), 64);
    assert!(
        preview.warnings.iter().any(|w| w.contains("1 bloque")),
        "{:?}",
        preview.warnings
    );
}

// Caso 10
#[tokio::test]
async fn publish_requires_matching_hash() {
    let (_d, app, id) = setup().await;
    approved(&app, &id, anchored(2, "x")).await;
    let gh = FakeGitHub::new(&[HEAD], Ok(remote(1, "kevin", HEAD, "")));
    let err = app
        .publish_review(&gh, &id, ReviewEvent::Comment, "r", &"0".repeat(64))
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    assert!(gh.posts().is_empty());
}

/// Desde R14 solo los borradores aprobados entran en la revision final.
async fn approved(app: &App, id: &str, input: DraftInput) {
    let d = app.create_draft(id, input).await.unwrap();
    app.approve_draft(&d.id, d.version).await.unwrap();
}

async fn confirmed(app: &App, gh: &FakeGitHub, id: &str) -> String {
    approved(app, id, anchored(2, "Por que?")).await;
    app.preview_review(gh, id, ReviewEvent::Comment, "Resumen")
        .await
        .unwrap()
        .payload_hash
}

// Caso 11
#[tokio::test]
async fn head_change_blocks_publication() {
    let (_d, app, id) = setup().await;
    let gh = FakeGitHub::new(&[OTHER], Ok(remote(1, "kevin", HEAD, "")));
    let hash = confirmed(&app, &gh, &id).await;
    let err = app
        .publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap_err();
    assert!(err.message.contains("cambio"), "{}", err.message);
    assert!(gh.posts().is_empty());
    assert!(
        app.publications(&id)
            .await
            .unwrap()
            .iter()
            .all(|p| p.status != PublicationStatus::Published)
    );
}

// Caso 12
#[tokio::test]
async fn successful_publication() {
    let (_d, app, id) = setup().await;
    let gh = FakeGitHub::new(&[HEAD], Ok(remote(42, "kevin", HEAD, "Resumen")));
    let hash = confirmed(&app, &gh, &id).await;
    let preview = app
        .preview_review(&gh, &id, ReviewEvent::Comment, "Resumen")
        .await
        .unwrap();
    let publication = app
        .publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap();
    assert_eq!(publication.status, PublicationStatus::Published);
    assert_eq!(publication.remote_id, Some(42));
    assert_eq!(gh.posts(), vec![preview.payload]);
    assert!(
        app.list_drafts(&id)
            .await
            .unwrap()
            .iter()
            .all(|d| d.status == DraftStatus::Published)
    );
    assert_eq!(app.publications(&id).await.unwrap(), vec![publication]);
    // Publicar la revision cuenta como revision completa del commit publicado.
    let checkpoint = app.last_review_checkpoint(&id).await.unwrap().unwrap();
    assert_eq!(checkpoint.head_sha, HEAD);
}

// Caso 13
#[tokio::test]
async fn github_error_keeps_drafts() {
    let (_d, app, id) = setup().await;
    let gh = FakeGitHub::new(
        &[HEAD],
        Err(AppError::new(
            ErrorCode::ExternalCommandFailed,
            "HTTP 422: line must be part of the diff",
        )),
    );
    let hash = confirmed(&app, &gh, &id).await;
    let publication = app
        .publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap();
    assert_eq!(publication.status, PublicationStatus::Failed);
    assert!(publication.message.unwrap().contains("422"));
    assert!(
        app.list_drafts(&id)
            .await
            .unwrap()
            .iter()
            .all(|d| d.status == DraftStatus::Approved)
    );
}

// Caso 14
#[tokio::test]
async fn timeout_is_reconciled_with_remote_review() {
    let (_d, app, id) = setup().await;
    let gh = FakeGitHub::new(&[HEAD], Err(AppError::new(ErrorCode::Timeout, "lento")));
    let hash = confirmed(&app, &gh, &id).await;
    let preview = app
        .preview_review(&gh, &id, ReviewEvent::Comment, "Resumen")
        .await
        .unwrap();
    gh.remote.lock().unwrap().extend([
        remote(5, "otro", HEAD, &preview.body),
        remote(77, "kevin", HEAD, &preview.body),
    ]);
    let publication = app
        .publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap();
    assert_eq!(publication.status, PublicationStatus::Published);
    assert_eq!(publication.remote_id, Some(77));
    assert_eq!(gh.posts().len(), 1);
    assert!(
        app.list_drafts(&id)
            .await
            .unwrap()
            .iter()
            .all(|d| d.status == DraftStatus::Published)
    );
}

// Caso 15
#[tokio::test]
async fn timeout_without_match_is_unknown() {
    let (_d, app, id) = setup().await;
    let gh = FakeGitHub::new(&[HEAD], Err(AppError::new(ErrorCode::Timeout, "lento")));
    let hash = confirmed(&app, &gh, &id).await;
    let publication = app
        .publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap();
    assert_eq!(publication.status, PublicationStatus::Unknown);
    assert!(publication.message.unwrap().contains("GitHub"));
    assert_eq!(gh.posts().len(), 1);
    assert!(
        app.list_drafts(&id)
            .await
            .unwrap()
            .iter()
            .all(|d| d.status == DraftStatus::Approved)
    );
}

// Caso 16
#[tokio::test]
async fn head_change_after_publishing_is_warned() {
    let (_d, app, id) = setup().await;
    let gh = FakeGitHub::new(&[HEAD, OTHER], Ok(remote(9, "kevin", HEAD, "")));
    let hash = confirmed(&app, &gh, &id).await;
    let publication = app
        .publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap();
    assert_eq!(publication.status, PublicationStatus::Published);
    assert!(
        publication
            .warnings
            .iter()
            .any(|w| w.contains("nuevo commit")),
        "{:?}",
        publication.warnings
    );
}

// Caso 17
#[tokio::test]
async fn same_review_is_not_published_twice() {
    let (_d, app, id) = setup().await;
    let gh = FakeGitHub::new(&[HEAD], Ok(remote(9, "kevin", HEAD, "")));
    let hash = confirmed(&app, &gh, &id).await;
    app.publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap();
    let err = app
        .publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    assert_eq!(gh.posts().len(), 1);
}

// Caso 19
#[tokio::test]
async fn pending_publications_become_unknown_on_startup() {
    let (_d, app, id) = setup().await;
    let gh = FakeGitHub::new(&[HEAD], Ok(remote(9, "kevin", HEAD, "")));
    let hash = confirmed(&app, &gh, &id).await;
    app.publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap();
    let stuck = reviewlens_core::Publication {
        id: "stuck".into(),
        snapshot_id: id.clone(),
        payload_hash: "h".into(),
        event: ReviewEvent::Comment,
        status: PublicationStatus::Pending,
        remote_id: None,
        html_url: None,
        message: None,
        warnings: Vec::new(),
        created_at: "2026-01-01T00:00:00Z".into(),
    };
    app.store().save_publication(&stuck).await.unwrap();

    assert_eq!(app.recover_publications().await.unwrap(), 1);
    let all = app.publications(&id).await.unwrap();
    let recovered = all.iter().find(|p| p.id == "stuck").unwrap();
    assert_eq!(recovered.status, PublicationStatus::Unknown);
    assert!(recovered.message.is_some());
    assert_eq!(
        all.iter()
            .filter(|p| p.status == PublicationStatus::Published)
            .count(),
        1
    );
    assert_eq!(app.recover_publications().await.unwrap(), 0);
}

// Caso 20
#[tokio::test]
async fn unknown_publication_is_reconciled_before_posting_again() {
    let (_d, app, id) = setup().await;
    let gh = FakeGitHub::new(&[HEAD], Err(AppError::new(ErrorCode::Timeout, "lento")));
    let hash = confirmed(&app, &gh, &id).await;
    let first = app
        .publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap();
    assert_eq!(first.status, PublicationStatus::Unknown);

    // Ahora GitHub si muestra la review: se reconcilia sin enviar de nuevo.
    gh.set_reviews(vec![remote(
        77,
        "kevin",
        HEAD,
        &first_body(&app, &id).await,
    )]);
    gh.set_post(Err(AppError::new(
        ErrorCode::Internal,
        "no deberia enviarse",
    )));
    let second = app
        .publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap();
    assert_eq!(second.status, PublicationStatus::Published);
    assert_eq!(second.remote_id, Some(77));
    assert_eq!(gh.posts().len(), 1);
    assert_eq!(app.publications(&id).await.unwrap().len(), 1);
}

// Caso 20, sin review remota
#[tokio::test]
async fn unknown_publication_without_remote_publishes_normally() {
    let (_d, app, id) = setup().await;
    let gh = FakeGitHub::new(&[HEAD], Err(AppError::new(ErrorCode::Timeout, "lento")));
    let hash = confirmed(&app, &gh, &id).await;
    app.publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap();
    gh.set_post(Ok(remote(78, "kevin", HEAD, "")));
    let second = app
        .publish_review(&gh, &id, ReviewEvent::Comment, "Resumen", &hash)
        .await
        .unwrap();
    assert_eq!(second.status, PublicationStatus::Published);
    assert_eq!(second.remote_id, Some(78));
    assert_eq!(gh.posts().len(), 2);
}

async fn first_body(app: &App, id: &str) -> String {
    let gh = FakeGitHub::new(&[HEAD], Ok(remote(1, "kevin", HEAD, "")));
    app.preview_review(&gh, id, ReviewEvent::Comment, "Resumen")
        .await
        .unwrap()
        .body
}
