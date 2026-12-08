//! Contrato E4b (tmp/test-first/E4b-delta/casos.md): checkpoints, delta y refs.

mod support;

use std::path::{Path, PathBuf};

use reviewlens_app::App;
use reviewlens_core::{DeltaMode, PrRef, PullRequestMeta, Snapshot};
use support::git;

struct Repo {
    _root: tempfile::TempDir,
    origin: PathBuf,
    local: PathBuf,
    b0: String,
    h1: String,
}

fn write(dir: &Path, path: &str, content: &str) {
    std::fs::write(dir.join(path), content).unwrap();
}

/// Escribe archivos (contenido vacio = borrar) y hace commit en la rama actual.
fn commit(dir: &Path, files: &[(&str, &str)], msg: &str) -> String {
    for (path, content) in files {
        if content.is_empty() {
            git(dir, &["rm", "-q", path]);
        } else {
            write(dir, path, content);
        }
    }
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", msg]);
    git(dir, &["rev-parse", "HEAD"])
}

/// origin: main con B0; el PR 7 apunta a H1 (modifica a.rb, agrega b.rb y d.rb).
fn repo() -> Repo {
    let root = tempfile::tempdir().unwrap();
    let origin = root.path().join("origin");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "-b", "main"]);
    let b0 = commit(&origin, &[("a.rb", "uno\n2\n3\n"), ("c.rb", "x\n")], "base");
    git(&origin, &["checkout", "-q", "--detach"]);
    let h1 = commit(
        &origin,
        &[("a.rb", "uno\ndos\n3\n"), ("b.rb", "b1\n"), ("d.rb", "d\n")],
        "pr",
    );
    git(&origin, &["update-ref", "refs/pull/7/head", &h1]);
    git(&origin, &["checkout", "-q", "main"]);

    let local = root.path().join("local");
    git(
        root.path(),
        &[
            "clone",
            "-q",
            "--no-local",
            origin.to_str().unwrap(),
            "local",
        ],
    );
    git(
        &local,
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/octo/demo.git",
        ],
    );
    git(
        &local,
        &[
            "config",
            &format!("url.{}.insteadOf", origin.display()),
            "https://github.com/octo/demo.git",
        ],
    );
    Repo {
        _root: root,
        origin,
        local,
        b0,
        h1,
    }
}

/// Nuevo head del PR en origin, partiendo de `parent`.
fn push(r: &Repo, parent: &str, files: &[(&str, &str)]) -> String {
    git(&r.origin, &["checkout", "-q", "--detach", parent]);
    let head = commit(&r.origin, files, "push");
    git(&r.origin, &["update-ref", "refs/pull/7/head", &head]);
    git(&r.origin, &["checkout", "-q", "main"]);
    head
}

/// Snapshot como lo entregaria GitHub: diff merge-base..head.
fn snap(r: &Repo, base: &str, head: &str, merge_base: &str, base_ref: &str) -> Snapshot {
    let out = std::process::Command::new("git")
        .args(["diff", "--no-color", "-M", merge_base, head])
        .current_dir(&r.origin)
        .output()
        .unwrap();
    let files = reviewlens_diff::parse(&out.stdout).unwrap();
    Snapshot {
        id: String::new(),
        pr: PrRef {
            owner: "octo".into(),
            repo: "demo".into(),
            number: 7,
        },
        meta: PullRequestMeta {
            title: "t".into(),
            body: String::new(),
            author: "ana".into(),
            state: "OPEN".into(),
            is_draft: false,
            base_ref_name: base_ref.into(),
            head_ref_name: "feature".into(),
            base_sha: base.into(),
            head_sha: head.into(),
            url: "https://github.com/octo/demo/pull/7".into(),
            additions: 0,
            deletions: 0,
            changed_files: files.len() as u32,
        },
        files,
        diff_hash: reviewlens_diff::diff_hash(&out.stdout),
        merge_base: None,
        imported_at: "2026-12-08T10:00:00Z".into(),
    }
}

async fn app(r: &Repo, link: bool) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store);
    if link {
        app.link_repo("octo", "demo", &r.local).await.unwrap();
    }
    (dir, app)
}

/// Importa y descarga commits, como haria la UI.
async fn import(app: &App, s: Snapshot) -> String {
    let id = app.register_snapshot(s).await.unwrap().id;
    app.fetch_objects(&id).await.unwrap();
    id
}

fn paths(files: &[reviewlens_core::FileChange]) -> Vec<String> {
    files.iter().map(|f| f.display_path().to_string()).collect()
}

fn refs(dir: &Path, prefix: &str) -> Vec<String> {
    let out = git(dir, &["for-each-ref", "--format=%(refname)", prefix]);
    out.lines().map(str::to_string).collect()
}

// Caso 1
#[tokio::test]
async fn without_checkpoint_shows_full_diff() {
    let r = repo();
    let (_d, app) = app(&r, true).await;
    let s1 = import(&app, snap(&r, &r.b0, &r.h1, &r.b0, "main")).await;
    let delta = app.review_delta(&s1).await.unwrap();
    assert_eq!(delta.mode, DeltaMode::Full);
    assert!(delta.checkpoint.is_none());
    assert_eq!(paths(&delta.files), vec!["a.rb", "b.rb", "d.rb"]);
    assert!(!delta.warnings.is_empty());
}

// Casos 2 y 10
#[tokio::test]
async fn checkpoint_on_same_head_is_empty_delta() {
    let r = repo();
    let (_d, app) = app(&r, true).await;
    let s1 = import(&app, snap(&r, &r.b0, &r.h1, &r.b0, "main")).await;
    let cp = app
        .mark_snapshot_reviewed(&s1, Some("kevin".into()))
        .await
        .unwrap();
    assert_eq!(cp.snapshot_id, s1);
    assert_eq!(cp.head_sha, r.h1);
    assert_eq!(cp.base_sha, r.b0);
    assert_eq!(cp.merge_base.as_deref(), Some(r.b0.as_str()));
    assert_eq!(cp.identity.as_deref(), Some("kevin"));
    assert!(!cp.diff_hash.is_empty() && !cp.reviewed_at.is_empty());

    let delta = app.review_delta(&s1).await.unwrap();
    assert_eq!(delta.mode, DeltaMode::Same);
    assert!(delta.files.is_empty());
    assert_eq!(delta.checkpoint, Some(cp));
}

// Casos 3 y 9
#[tokio::test]
async fn new_push_shows_only_changes_between_heads() {
    let r = repo();
    let (_d, app) = app(&r, true).await;
    let s1 = import(&app, snap(&r, &r.b0, &r.h1, &r.b0, "main")).await;
    app.mark_snapshot_reviewed(&s1, None).await.unwrap();

    let h2 = push(&r, &r.h1, &[("a.rb", "uno\ndos\ntres\n")]);
    let s2 = import(&app, snap(&r, &r.b0, &h2, &r.b0, "main")).await;
    let delta = app.review_delta(&s2).await.unwrap();
    assert_eq!(delta.mode, DeltaMode::Head);
    assert_eq!(paths(&delta.files), vec!["a.rb"]);
    let added: Vec<_> = delta.files[0]
        .hunks
        .iter()
        .flat_map(|h| &h.lines)
        .filter(|l| l.kind == reviewlens_core::LineKind::Add)
        .map(|l| l.content.as_str())
        .collect();
    assert_eq!(added, vec!["tres"]);
    assert_eq!(delta.unchanged_paths, vec!["b.rb", "d.rb"]);
    assert!(delta.warnings.is_empty(), "{:?}", delta.warnings);
}

// Caso 4
#[tokio::test]
async fn force_push_warns_rewritten_history() {
    let r = repo();
    let (_d, app) = app(&r, true).await;
    let s1 = import(&app, snap(&r, &r.b0, &r.h1, &r.b0, "main")).await;
    app.mark_snapshot_reviewed(&s1, None).await.unwrap();

    let h2 = push(
        &r,
        &r.b0,
        &[("a.rb", "uno\nDOS\n3\n"), ("b.rb", "b1\n"), ("d.rb", "d\n")],
    );
    let s2 = import(&app, snap(&r, &r.b0, &h2, &r.b0, "main")).await;
    let delta = app.review_delta(&s2).await.unwrap();
    assert_eq!(delta.mode, DeltaMode::Head);
    assert_eq!(paths(&delta.files), vec!["a.rb"]);
    assert!(
        delta.warnings.iter().any(|w| w.contains("reescrit")),
        "{:?}",
        delta.warnings
    );
}

// Casos 5 y 9
#[tokio::test]
async fn rebase_uses_interdiff_of_patches() {
    let r = repo();
    let (_d, app) = app(&r, true).await;
    let s1 = import(&app, snap(&r, &r.b0, &r.h1, &r.b0, "main")).await;
    app.mark_snapshot_reviewed(&s1, None).await.unwrap();

    let m1 = commit(&r.origin, &[("c.rb", "y\n")], "main avanza");
    let h3 = push(&r, &m1, &[("a.rb", "uno\ndos\n3\n"), ("b.rb", "b2\n")]);
    let s3 = import(&app, snap(&r, &m1, &h3, &m1, "main")).await;
    let delta = app.review_delta(&s3).await.unwrap();
    assert_eq!(delta.mode, DeltaMode::Interdiff);
    assert_eq!(paths(&delta.files), vec!["b.rb"]);
    assert_eq!(delta.unchanged_paths, vec!["a.rb"]);
    assert_eq!(delta.removed_paths, vec!["d.rb"]);
    assert!(
        delta.warnings.iter().any(|w| w.contains("base")),
        "{:?}",
        delta.warnings
    );
}

// Caso 6
#[tokio::test]
async fn missing_objects_fall_back_to_full() {
    let r = repo();
    let (_d, app) = app(&r, true).await;
    let s1 = import(&app, snap(&r, &r.b0, &r.h1, &r.b0, "main")).await;
    app.mark_snapshot_reviewed(&s1, None).await.unwrap();

    let h2 = push(&r, &r.h1, &[("a.rb", "uno\ndos\ntres\n")]);
    let mut s = snap(&r, &r.b0, &h2, &r.b0, "main");
    s.merge_base = Some(r.b0.clone());
    let s2 = app.register_snapshot(s).await.unwrap().id; // sin descargar H2
    let delta = app.review_delta(&s2).await.unwrap();
    assert_eq!(delta.mode, DeltaMode::Full);
    assert_eq!(delta.files.len(), 3);
    assert!(
        delta.warnings.iter().any(|w| w.contains("Descarga")),
        "{:?}",
        delta.warnings
    );
}

// Caso 7
#[tokio::test]
async fn changed_target_branch_falls_back_to_full() {
    let r = repo();
    let (_d, app) = app(&r, true).await;
    let s1 = import(&app, snap(&r, &r.b0, &r.h1, &r.b0, "main")).await;
    app.mark_snapshot_reviewed(&s1, None).await.unwrap();

    let h2 = push(&r, &r.h1, &[("a.rb", "uno\ndos\ntres\n")]);
    let mut s = snap(&r, &r.b0, &h2, &r.b0, "main");
    s.meta.base_ref_name = "develop".into();
    s.merge_base = Some(r.b0.clone());
    let s2 = app.register_snapshot(s).await.unwrap().id;
    let delta = app.review_delta(&s2).await.unwrap();
    assert_eq!(delta.mode, DeltaMode::Full);
    assert!(
        delta.warnings.iter().any(|w| w.contains("destino")),
        "{:?}",
        delta.warnings
    );
    assert_eq!(delta.unchanged_paths, vec!["b.rb", "d.rb"]);
}

// Caso 8
#[tokio::test]
async fn unknown_merge_base_falls_back_to_full() {
    let r = repo();
    let (_d, app) = app(&r, false).await;
    let s1 = app
        .register_snapshot(snap(&r, &r.b0, &r.h1, &r.b0, "main"))
        .await
        .unwrap()
        .id;
    app.mark_snapshot_reviewed(&s1, None).await.unwrap();
    let h2 = push(&r, &r.h1, &[("a.rb", "uno\ndos\ntres\n")]);
    let s2 = app
        .register_snapshot(snap(&r, &r.b0, &h2, &r.b0, "main"))
        .await
        .unwrap()
        .id;
    let delta = app.review_delta(&s2).await.unwrap();
    assert_eq!(delta.mode, DeltaMode::Full);
    assert!(!delta.warnings.is_empty());
}

// Caso 11
#[tokio::test]
async fn fetching_objects_pins_the_head() {
    let r = repo();
    let (_d, app) = app(&r, true).await;
    import(&app, snap(&r, &r.b0, &r.h1, &r.b0, "main")).await;
    assert_eq!(
        refs(&r.local, "refs/reviewlens/pr/7/sha/"),
        vec![format!("refs/reviewlens/pr/7/sha/{}", r.h1)]
    );
}

// Caso 12
#[tokio::test]
async fn marking_reviewed_prunes_only_own_older_refs() {
    let r = repo();
    let (_d, app) = app(&r, true).await;
    import(&app, snap(&r, &r.b0, &r.h1, &r.b0, "main")).await;
    let h2 = push(&r, &r.h1, &[("a.rb", "uno\ndos\ntres\n")]);
    let s2 = import(&app, snap(&r, &r.b0, &h2, &r.b0, "main")).await;
    git(
        &r.local,
        &[
            "update-ref",
            &format!("refs/reviewlens/pr/8/sha/{}", r.h1),
            &r.h1,
        ],
    );
    git(&r.local, &["update-ref", "refs/heads/mia", &r.h1]);

    app.mark_snapshot_reviewed(&s2, None).await.unwrap();
    assert_eq!(
        refs(&r.local, "refs/reviewlens/pr/7/sha/"),
        vec![format!("refs/reviewlens/pr/7/sha/{h2}")]
    );
    assert_eq!(refs(&r.local, "refs/reviewlens/pr/8/").len(), 1);
    assert_eq!(refs(&r.local, "refs/heads/mia").len(), 1);
    assert_eq!(refs(&r.local, "refs/reviewlens/pr/7/head").len(), 1);
}
