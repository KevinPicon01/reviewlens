//! Contrato E4, caso 18.

use std::path::PathBuf;

use reviewlens_core::PrRef;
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

#[tokio::test]
async fn post_review_sends_json_on_stdin_without_shell() {
    let (_d, gh, root) = fake("post-ok");
    let payload = r#"{"body":"hola; rm -rf / $(whoami)","event":"COMMENT"}"#;
    let review = gh.post_review(&pr(), payload).await.unwrap();
    assert_eq!(review.id, 42);
    assert_eq!(review.user, "kevin");
    let args = std::fs::read_to_string(root.join(".args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        vec![
            "api",
            "--method",
            "POST",
            "repos/octo/demo/pulls/9/reviews",
            "--input",
            "-"
        ]
    );
    assert_eq!(
        std::fs::read_to_string(root.join(".stdin")).unwrap(),
        payload
    );
}

#[tokio::test]
async fn post_review_reports_github_errors() {
    let (_d, gh, _root) = fake("post-422");
    let err = gh.post_review(&pr(), "{}").await.unwrap_err();
    assert!(
        err.message.contains("422") || err.message.contains("diff"),
        "{}",
        err.message
    );
}

#[tokio::test]
async fn list_reviews_parses_remote_reviews() {
    let (_d, gh, root) = fake("list");
    let reviews = gh.list_reviews(&pr()).await.unwrap();
    assert_eq!(reviews.len(), 1);
    assert_eq!(
        (
            reviews[0].id,
            reviews[0].user.as_str(),
            reviews[0].commit_id.as_str()
        ),
        (7, "ana", "c1")
    );
    assert!(
        std::fs::read_to_string(root.join(".args"))
            .unwrap()
            .contains("repos/octo/demo/pulls/9/reviews?per_page=100")
    );
}
