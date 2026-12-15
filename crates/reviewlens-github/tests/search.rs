//! Contrato E5 bandeja, casos 1 y 8.

use std::path::PathBuf;

use reviewlens_core::InboxScope;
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

#[tokio::test]
async fn search_builds_scoped_query_and_parses_items() {
    let (_d, gh, root) = fake("search");
    for (scope, qualifier) in [
        // Solo pedidos a la persona: `--review-requested` incluye los pedidos a sus equipos.
        (InboxScope::ReviewRequested, "user-review-requested:@me"),
        (InboxScope::Authored, "--author=@me"),
        (InboxScope::ReviewedBy, "--reviewed-by=@me"),
    ] {
        let items = gh.search_prs(scope).await.unwrap();
        let args: Vec<String> = std::fs::read_to_string(root.join(".args"))
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        assert_eq!(&args[..2], ["search", "prs"]);
        assert!(args.contains(&qualifier.to_string()), "{args:?}");
        assert!(
            !args.iter().any(|a| a.starts_with("--review-requested")),
            "{args:?}"
        );
        assert!(args.contains(&"--state=open".to_string()), "{args:?}");
        assert!(args.contains(&"--limit=100".to_string()), "{args:?}");
        assert_eq!(items.len(), 2);
    }
    let items = gh.search_prs(InboxScope::Authored).await.unwrap();
    let first = &items[0];
    assert_eq!(
        (first.owner.as_str(), first.repo.as_str(), first.number),
        ("Octo", "demo", 12)
    );
    assert_eq!(first.title, "Agrega login");
    assert_eq!(first.author, "ana");
    assert!(!first.author_is_bot && !first.is_draft);
    assert_eq!(first.updated_at, "2026-12-08T10:00:00Z");
    // Caso 8
    assert!(items[1].author_is_bot && items[1].is_draft);
}
