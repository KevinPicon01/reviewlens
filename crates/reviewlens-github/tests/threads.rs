//! Contrato E5 hilos (tmp/test-first/E5-hilos/casos.md), casos 1 y 3.

use std::path::PathBuf;

use reviewlens_core::{PrRef, Side};
use reviewlens_github::Gh;

fn fake(mode: &str) -> (tempfile::TempDir, Gh, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("gh");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-gh"),
        &script,
    )
    .unwrap();
    std::fs::write(dir.path().join(".mode"), mode).unwrap();
    let root = dir.path().to_path_buf();
    (dir, Gh::with_executable(script), root)
}

fn pr() -> PrRef {
    PrRef {
        owner: "octo".into(),
        repo: "demo".into(),
        number: 9,
    }
}

fn args(root: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(root.join(".args"))
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[tokio::test]
async fn lists_review_comments_with_pagination() {
    let (_d, gh, root) = fake("comments");
    let comments = gh.list_review_comments(&pr()).await.unwrap();
    let a = args(&root);
    assert_eq!(a[0], "api");
    assert!(a.contains(&"--paginate".to_string()), "{a:?}");
    assert!(
        a.contains(&"repos/octo/demo/pulls/9/comments?per_page=100".to_string()),
        "{a:?}"
    );
    assert_eq!(comments.len(), 3);
    let reply = &comments[1];
    assert_eq!(reply.id, 2);
    assert_eq!(reply.in_reply_to, Some(1));
    assert_eq!(reply.author, "kevin");
    assert_eq!(reply.path, "src/a.rs");
    assert_eq!(reply.side, Some(Side::Right));
    assert_eq!(reply.line, Some(10));
    assert_eq!(comments[2].line, None);
    assert_eq!(comments[2].side, None);
}

#[tokio::test]
async fn reply_goes_through_stdin() {
    let (_d, gh, root) = fake("reply-ok");
    let created = gh
        .reply_comment(&pr(), 1, "hola $(whoami); \"x\"")
        .await
        .unwrap();
    assert_eq!(created.id, 9);
    assert_eq!(created.author, "kevin");
    assert_eq!(
        args(&root),
        vec![
            "api",
            "--method",
            "POST",
            "repos/octo/demo/pulls/9/comments/1/replies",
            "--input",
            "-"
        ]
    );
    let stdin = std::fs::read_to_string(root.join(".stdin")).unwrap();
    let body: serde_json::Value = serde_json::from_str(&stdin).unwrap();
    assert_eq!(body["body"], "hola $(whoami); \"x\"");
}

// Contrato E5 apilados, caso 6.
#[tokio::test]
async fn lists_prs_by_head_branch() {
    let (_d, gh, root) = fake("stack");
    let found = gh.prs_with_head(&pr(), "feat/base").await.unwrap();
    assert_eq!(
        args(&root),
        vec![
            "pr",
            "list",
            "--repo",
            "octo/demo",
            "--head",
            "feat/base",
            "--state",
            "open",
            "--json",
            "number,title,url,headRefOid"
        ]
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].number, 7);
    assert_eq!(found[0].head_sha, "abc");
    assert!(gh.prs_with_head(&pr(), "--exec=x").await.is_err());
    assert!(gh.prs_with_head(&pr(), "a b").await.is_err());
}
