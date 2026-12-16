//! Contrato E5 (tmp/test-first/E5-identidad/casos.md): cuenta de gh por repositorio.

use std::path::PathBuf;

use reviewlens_core::{ErrorCode, PrRef};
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

fn calls(root: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(root.join(".calls"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn pr() -> PrRef {
    PrRef {
        owner: "octo".into(),
        repo: "demo".into(),
        number: 9,
    }
}

// Caso 1
#[tokio::test]
async fn lists_github_com_accounts() {
    let (_d, gh, _root) = fake("");
    let accounts = gh.accounts().await.unwrap();
    let pairs: Vec<(&str, bool)> = accounts
        .iter()
        .map(|a| (a.login.as_str(), a.active))
        .collect();
    assert_eq!(pairs, vec![("kpicon-a11y", true), ("KevinPicon01", false)]);
}

// Caso 2
#[test]
fn invalid_logins_are_rejected() {
    let gh = Gh::with_executable(PathBuf::from("/bin/false"));
    for bad in ["", "-x", "a b", "a;b", "--hostname", &"a".repeat(40)] {
        assert_eq!(
            gh.clone().with_account(bad).unwrap_err().code,
            ErrorCode::InvalidInput,
            "{bad}"
        );
    }
    assert!(gh.with_account("Kevin-Picon01").is_ok());
}

// Casos 3 y 4
#[tokio::test]
async fn account_token_goes_to_each_command_without_switching() {
    let (_d, gh, root) = fake("list");
    gh.list_reviews(&pr()).await.unwrap();
    assert_eq!(
        calls(&root).last().unwrap().split(" | ").nth(1),
        Some("token=none")
    );

    let gh = gh.with_account("KevinPicon01").unwrap();
    gh.list_reviews(&pr()).await.unwrap();
    let all = calls(&root);
    let n = all.len();
    assert_eq!(
        all[n - 2],
        "auth token -u KevinPicon01 --hostname github.com | token=none"
    );
    assert!(all[n - 1].starts_with("api "), "{all:?}");
    assert!(all[n - 1].ends_with("token=tok-SECRETO-123"), "{all:?}");
    assert!(!all.iter().any(|c| c.starts_with("auth switch")));
}

// Caso 5
#[tokio::test]
async fn account_without_session_is_not_authenticated() {
    let (_d, gh, _root) = fake("list");
    let err = gh
        .with_account("otra-cuenta")
        .unwrap()
        .list_reviews(&pr())
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAuthenticated);
    assert!(err.message.contains("otra-cuenta"), "{}", err.message);
}

// Caso 6
#[tokio::test]
async fn token_never_appears_in_errors() {
    let (_d, gh, _root) = fake("leak");
    let err = gh
        .with_account("KevinPicon01")
        .unwrap()
        .list_reviews(&pr())
        .await
        .unwrap_err();
    assert!(!err.message.contains("tok-SECRETO-123"), "{}", err.message);
}
