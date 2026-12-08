//! Contrato E1, casos 11 a 15 (tmp/test-first/E1-git-storage/casos.md).

use reviewlens_core::{FileChange, FileStatus, PrRef, PullRequestMeta, Snapshot};
use reviewlens_storage::Store;

fn snapshot(number: u32, head: &str, imported_at: &str) -> Snapshot {
    Snapshot {
        id: String::new(),
        pr: PrRef {
            owner: "octo".into(),
            repo: "demo".into(),
            number,
        },
        meta: PullRequestMeta {
            title: format!("PR {number}"),
            body: "cuerpo".into(),
            author: "ana".into(),
            state: "OPEN".into(),
            is_draft: false,
            base_ref_name: "main".into(),
            head_ref_name: "feat".into(),
            base_sha: "a".repeat(40),
            head_sha: head.repeat(40),
            url: format!("https://github.com/octo/demo/pull/{number}"),
            additions: 1,
            deletions: 0,
            changed_files: 1,
        },
        files: vec![FileChange {
            old_path: None,
            new_path: Some("x.rb".into()),
            status: FileStatus::Added,
            binary: false,
            mode_change: None,
            additions: 1,
            deletions: 0,
            hunks: vec![],
        }],
        diff_hash: format!("hash-{head}"),
        merge_base: Some("a".repeat(40)),
        imported_at: imported_at.into(),
    }
}

async fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("reviewlens.sqlite"))
        .await
        .unwrap();
    (dir, store)
}

#[tokio::test]
async fn saves_and_loads_snapshot() {
    let (_dir, store) = store().await;
    let mut s = snapshot(1, "b", "2026-12-08T10:00:00Z");
    store.save_snapshot(&mut s).await.unwrap();
    assert!(!s.id.is_empty());
    let loaded = store.get_snapshot(&s.id).await.unwrap().expect("snapshot");
    assert_eq!(loaded, s);
    assert!(store.get_snapshot("no-existe").await.unwrap().is_none());
}

#[tokio::test]
async fn snapshot_is_idempotent_by_head_and_hash() {
    let (_dir, store) = store().await;
    let mut first = snapshot(1, "b", "2026-12-08T10:00:00Z");
    store.save_snapshot(&mut first).await.unwrap();

    let mut again = snapshot(1, "b", "2026-12-08T11:00:00Z");
    store.save_snapshot(&mut again).await.unwrap();
    assert_eq!(again.id, first.id);

    let mut newer = snapshot(1, "c", "2026-12-08T12:00:00Z");
    store.save_snapshot(&mut newer).await.unwrap();
    assert_ne!(newer.id, first.id);
    assert!(
        store.get_snapshot(&first.id).await.unwrap().is_some(),
        "el anterior se conserva"
    );
}

#[tokio::test]
async fn recent_lists_latest_snapshot_per_pr() {
    let (_dir, store) = store().await;
    for (n, head, at) in [
        (1, "b", "2026-12-08T10:00:00Z"),
        (2, "d", "2026-12-08T11:00:00Z"),
        (1, "c", "2026-12-08T12:00:00Z"),
    ] {
        store
            .save_snapshot(&mut snapshot(n, head, at))
            .await
            .unwrap();
    }
    let recent = store.list_recent(10).await.unwrap();
    let got: Vec<(u32, String)> = recent
        .iter()
        .map(|r| (r.number, r.head_sha[..1].to_string()))
        .collect();
    assert_eq!(got, [(1, "c".to_string()), (2, "d".to_string())]);
    assert_eq!(recent[0].title, "PR 1");
    assert_eq!(store.list_recent(1).await.unwrap().len(), 1);
}

#[tokio::test]
async fn repo_path_is_persisted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db.sqlite");
    {
        let store = Store::open(&path).await.unwrap();
        assert_eq!(store.repo_path("octo", "demo").await.unwrap(), None);
        store
            .set_repo_path("octo", "demo", "/Users/x/demo")
            .await
            .unwrap();
        store
            .set_repo_path("octo", "demo", "/Users/x/demo2")
            .await
            .unwrap();
    }
    let store = Store::open(&path).await.unwrap();
    assert_eq!(
        store.repo_path("octo", "demo").await.unwrap().as_deref(),
        Some("/Users/x/demo2")
    );
    assert_eq!(store.repo_path("octo", "otro").await.unwrap(), None);
}

#[tokio::test]
async fn fresh_database_is_private_with_foreign_keys() {
    let (dir, store) = store().await;
    assert!(store.foreign_keys_enabled().await.unwrap());
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(dir.path().join("reviewlens.sqlite"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}
