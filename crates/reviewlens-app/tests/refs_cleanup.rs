//! Contrato E5 (tmp/test-first/E5-limpieza-refs/casos.md): limpieza de refs propias.

mod support;

use std::path::Path;

use reviewlens_app::App;
use support::{fixture, git, snapshot};

const OLD: &str = "2026-01-01T00:00:00Z";
const NOW: &str = "2026-12-08T00:00:00Z";
const RECENT: &str = "2026-12-01T00:00:00Z";

fn refs(dir: &Path, prefix: &str) -> Vec<String> {
    git(dir, &["for-each-ref", "--format=%(refname)", prefix])
        .lines()
        .map(str::to_string)
        .collect()
}

fn own_refs(dir: &Path, number: u32, sha: &str) {
    for name in ["head", "base", &format!("sha/{sha}")] {
        git(
            dir,
            &[
                "update-ref",
                &format!("refs/reviewlens/pr/{number}/{name}"),
                sha,
            ],
        );
    }
}

async fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    (dir, App::new(store))
}

/// Registra el PR `number` con estado y fecha de importacion dados.
async fn register(app: &App, f: &support::Fixture, number: u32, state: &str, at: &str) {
    let mut s = snapshot(f);
    s.pr.number = number;
    s.meta.state = state.into();
    s.imported_at = at.into();
    s.diff_hash = format!("hash-{number}");
    app.register_snapshot(s).await.unwrap();
}

// Casos 1, 2, 4 y 7
#[tokio::test]
async fn closed_prs_past_retention_lose_their_refs() {
    let f = fixture();
    let (_d, app) = app().await;
    app.link_repo("octo", "demo", &f.local).await.unwrap();
    register(&app, &f, 1, "MERGED", OLD).await;
    register(&app, &f, 2, "CLOSED", OLD).await;
    register(&app, &f, 3, "OPEN", OLD).await;
    register(&app, &f, 4, "CLOSED", RECENT).await;
    for n in 1..=4 {
        own_refs(&f.local, n, &f.base);
    }
    git(&f.local, &["update-ref", "refs/heads/mia", &f.base]);
    git(&f.local, &["tag", "v1", &f.base]);

    let cleaned = app.cleanup_refs(NOW, 30).await.unwrap();
    assert_eq!(cleaned, 2);
    assert!(refs(&f.local, "refs/reviewlens/pr/1/").is_empty());
    assert!(refs(&f.local, "refs/reviewlens/pr/2/").is_empty());
    assert_eq!(refs(&f.local, "refs/reviewlens/pr/3/").len(), 3);
    assert_eq!(refs(&f.local, "refs/reviewlens/pr/4/").len(), 3);
    assert_eq!(refs(&f.local, "refs/heads/mia").len(), 1);
    assert_eq!(refs(&f.local, "refs/tags/v1").len(), 1);
    assert!(!refs(&f.local, "refs/heads/").is_empty());

    // Idempotente.
    assert_eq!(app.cleanup_refs(NOW, 30).await.unwrap(), 0);
}

// Caso 3
#[tokio::test]
async fn orphan_refs_are_removed() {
    let f = fixture();
    let (_d, app) = app().await;
    app.link_repo("octo", "demo", &f.local).await.unwrap();
    register(&app, &f, 3, "OPEN", RECENT).await;
    own_refs(&f.local, 3, &f.base);
    own_refs(&f.local, 99, &f.base);

    assert_eq!(app.cleanup_refs(NOW, 30).await.unwrap(), 1);
    assert!(refs(&f.local, "refs/reviewlens/pr/99/").is_empty());
    assert_eq!(refs(&f.local, "refs/reviewlens/pr/3/").len(), 3);
}

// Caso 5
#[tokio::test]
async fn missing_repository_is_skipped() {
    let f = fixture();
    let (_d, app) = app().await;
    app.link_repo("octo", "demo", &f.local).await.unwrap();
    register(&app, &f, 1, "MERGED", OLD).await;
    std::fs::remove_dir_all(&f.local).unwrap();
    assert_eq!(app.cleanup_refs(NOW, 30).await.unwrap(), 0);
}

// Caso 6
#[tokio::test]
async fn unreadable_date_keeps_refs() {
    let f = fixture();
    let (_d, app) = app().await;
    app.link_repo("octo", "demo", &f.local).await.unwrap();
    register(&app, &f, 1, "MERGED", "ayer").await;
    own_refs(&f.local, 1, &f.base);
    assert_eq!(app.cleanup_refs(NOW, 30).await.unwrap(), 0);
    assert_eq!(refs(&f.local, "refs/reviewlens/pr/1/").len(), 3);
}
