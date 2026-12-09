//! Contrato E5 apilados (tmp/test-first/E5-apilados/casos.md), casos 1 a 5.

mod support;

use std::sync::Mutex;

use reviewlens_app::{App, StackSource};
use reviewlens_core::{AppError, ErrorCode, ParentPr, PrRef, StackStatus};

struct Fake(Mutex<Result<Vec<ParentPr>, AppError>>, Mutex<Vec<String>>);

impl StackSource for Fake {
    async fn prs_with_head(&self, _pr: &PrRef, branch: &str) -> Result<Vec<ParentPr>, AppError> {
        self.1.lock().unwrap().push(branch.to_string());
        self.0.lock().unwrap().clone()
    }
}

fn parent(number: u32, sha: &str) -> ParentPr {
    ParentPr {
        number,
        title: format!("Base {number}"),
        url: format!("https://github.com/o/r/pull/{number}"),
        head_sha: sha.into(),
    }
}

async fn setup() -> (tempfile::TempDir, App, String, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store);
    let f = support::fixture();
    let snap = app.register_snapshot(support::snapshot(&f)).await.unwrap();
    let (base_ref, base_sha) = (snap.meta.base_ref_name.clone(), snap.meta.base_sha.clone());
    (dir, app, snap.id, base_ref, base_sha)
}

#[tokio::test]
async fn detects_parent_and_compares_sha() {
    let (_d, app, id, base_ref, base_sha) = setup().await;
    let fake = Fake(Mutex::new(Ok(vec![parent(7, &base_sha)])), Mutex::default());
    let stack = app.stack(&fake, &id).await;
    assert_eq!(*fake.1.lock().unwrap(), vec![base_ref.clone()]);
    assert_eq!(stack.status, StackStatus::Dependent);
    assert_eq!(stack.base_ref, base_ref);
    assert_eq!(stack.parent.as_ref().unwrap().number, 7);
    assert!(stack.sha_matches);
    assert!(stack.note.is_none());

    *fake.0.lock().unwrap() = Ok(vec![parent(7, &"f".repeat(40))]);
    let stack = app.stack(&fake, &id).await;
    assert_eq!(stack.status, StackStatus::Dependent);
    assert!(!stack.sha_matches);
    assert!(stack.note.unwrap().contains("ffffff"));
}

#[tokio::test]
async fn independent_ambiguous_and_failure() {
    let (_d, app, id, _, sha) = setup().await;
    let fake = Fake(Mutex::new(Ok(vec![])), Mutex::default());
    assert_eq!(app.stack(&fake, &id).await.status, StackStatus::Independent);

    *fake.0.lock().unwrap() = Ok(vec![parent(7, &sha), parent(8, &sha)]);
    let stack = app.stack(&fake, &id).await;
    assert_eq!(stack.status, StackStatus::Unknown);
    assert!(stack.parent.is_none());
    assert!(stack.note.unwrap().contains("#7"));

    *fake.0.lock().unwrap() = Err(AppError::new(ErrorCode::ExternalCommandFailed, "sin red"));
    let stack = app.stack(&fake, &id).await;
    assert_eq!(stack.status, StackStatus::Unknown);
    assert!(stack.note.unwrap().contains("sin red"));
}
