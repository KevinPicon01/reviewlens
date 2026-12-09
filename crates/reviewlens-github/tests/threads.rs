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

/// Caso 5: estados por GraphQL paginado, con variables y sin hilos vacios.
#[tokio::test]
async fn thread_states_use_paginated_graphql() {
    let (_d, gh, root) = fake("thread-states");
    let states = gh.thread_states(&pr()).await.unwrap();
    let a = args(&root);
    assert_eq!(&a[..3], &["api", "graphql", "--paginate"], "{a:?}");
    for v in ["owner=octo", "repo=demo", "number=9"] {
        assert!(a.contains(&v.to_string()), "{v} en {a:?}");
    }
    let query = a.iter().find(|x| x.starts_with("query=")).expect("query");
    assert!(query.contains("reviewThreads"), "{query}");
    assert!(query.contains("$endCursor"), "{query}");
    assert_eq!(states.len(), 2);
    assert_eq!(states[0].node_id, "PRRT_a");
    assert_eq!(states[0].root_id, 1);
    assert!(!states[0].resolved && states[0].can_resolve && !states[0].can_unresolve);
    assert_eq!(states[1].resolved_by.as_deref(), Some("ana"));
    assert!(states[1].resolved && states[1].can_unresolve);
}

/// Caso 6: mutacion segun el estado pedido, id como variable.
#[tokio::test]
async fn resolve_and_unresolve_use_matching_mutation() {
    let (_d, gh, root) = fake("resolve-ok");
    assert!(gh.set_thread_resolved("PRRT_kw-DO_x=", true).await.unwrap());
    let a = args(&root);
    assert_eq!(&a[..2], &["api", "graphql"]);
    assert!(a.contains(&"threadId=PRRT_kw-DO_x=".to_string()), "{a:?}");
    let query = a.iter().find(|x| x.starts_with("query=")).unwrap();
    assert!(query.contains("resolveReviewThread") && !query.contains("unresolveReviewThread"));

    let (_d2, gh2, root2) = fake("unresolve-ok");
    assert!(!gh2.set_thread_resolved("PRRT_b", false).await.unwrap());
    let a2 = args(&root2);
    let query2 = a2.iter().find(|x| x.starts_with("query=")).unwrap();
    assert!(query2.contains("unresolveReviewThread"), "{query2}");
}

/// Caso 6: id invalido no ejecuta gh.
#[tokio::test]
async fn invalid_thread_id_is_rejected_before_gh() {
    let (_d, gh, root) = fake("resolve-ok");
    for bad in ["", "PRRT x", "a;b", "$(id)", "-f"] {
        let err = gh.set_thread_resolved(bad, true).await.unwrap_err();
        assert_eq!(err.code, reviewlens_core::ErrorCode::InvalidInput, "{bad}");
    }
    assert!(!root.join(".args").exists());
}
