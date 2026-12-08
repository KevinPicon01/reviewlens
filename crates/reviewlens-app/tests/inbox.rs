//! Contrato E5 bandeja (tmp/test-first/E5-bandeja/casos.md), casos 2 a 7.

mod support;

use std::collections::HashMap;
use std::sync::Mutex;

use reviewlens_app::{App, InboxSource};
use reviewlens_core::{AppError, ErrorCode, GhAccount, InboxItem, InboxScope, LocalReviewState};

fn item(owner: &str, repo: &str, number: u32, updated_at: &str) -> InboxItem {
    InboxItem {
        owner: owner.into(),
        repo: repo.into(),
        number,
        title: format!("PR {number}"),
        author: "ana".into(),
        author_is_bot: false,
        is_draft: false,
        state: "open".into(),
        updated_at: updated_at.into(),
        url: format!("https://github.com/{owner}/{repo}/pull/{number}"),
    }
}

#[derive(Default)]
struct FakeSource {
    results: HashMap<(String, InboxScope), Result<Vec<InboxItem>, AppError>>,
    calls: Mutex<Vec<(String, InboxScope)>>,
}

impl FakeSource {
    fn with(
        mut self,
        account: &str,
        scope: InboxScope,
        r: Result<Vec<InboxItem>, AppError>,
    ) -> Self {
        self.results.insert((account.into(), scope), r);
        self
    }
}

impl InboxSource for FakeSource {
    async fn accounts(&self) -> Result<Vec<GhAccount>, AppError> {
        Ok(vec![
            GhAccount {
                login: "trabajo".into(),
                active: true,
            },
            GhAccount {
                login: "personal".into(),
                active: false,
            },
        ])
    }
    async fn search(
        &self,
        account: &GhAccount,
        scope: InboxScope,
    ) -> Result<Vec<InboxItem>, AppError> {
        self.calls
            .lock()
            .unwrap()
            .push((account.login.clone(), scope));
        self.results
            .get(&(account.login.clone(), scope))
            .cloned()
            .unwrap_or(Ok(Vec::new()))
    }
}

async fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    (dir, App::new(store))
}

// Casos 2 y 5
#[tokio::test]
async fn merges_accounts_and_scopes_without_duplicates() {
    let (_d, app) = app().await;
    let source = FakeSource::default()
        .with(
            "trabajo",
            InboxScope::ReviewRequested,
            Ok(vec![item("octo", "demo", 1, "2026-12-01T00:00:00Z")]),
        )
        .with(
            "trabajo",
            InboxScope::ReviewedBy,
            Ok(vec![item("Octo", "Demo", 1, "2026-12-01T00:00:00Z")]),
        )
        .with(
            "personal",
            InboxScope::Authored,
            Ok(vec![item("kevin", "lens", 7, "2026-12-05T00:00:00Z")]),
        )
        .with(
            "personal",
            InboxScope::ReviewRequested,
            Ok(vec![item("octo", "demo", 1, "2026-12-01T00:00:00Z")]),
        );
    let inbox = app
        .sync_inbox(&source, "2026-12-08T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(source.calls.lock().unwrap().len(), 6);

    let keys: Vec<(String, u32)> = inbox
        .entries
        .iter()
        .map(|e| (e.item.repo.to_lowercase(), e.item.number))
        .collect();
    assert_eq!(keys, vec![("lens".into(), 7), ("demo".into(), 1)]);
    let demo = &inbox.entries[1];
    assert_eq!(
        demo.reasons,
        vec![InboxScope::ReviewRequested, InboxScope::ReviewedBy]
    );
    assert_eq!(demo.account, "trabajo");
    assert_eq!(inbox.entries[0].account, "personal");
    assert_eq!(inbox.synced_at.as_deref(), Some("2026-12-08T00:00:00Z"));
    assert!(inbox.warnings.is_empty(), "{:?}", inbox.warnings);
}

// Casos 3 y 4
#[tokio::test]
async fn partial_failure_keeps_other_results_and_warns() {
    let (_d, app) = app().await;
    let full: Vec<InboxItem> = (1..=100)
        .map(|n| item("octo", "demo", n, "2026-12-01T00:00:00Z"))
        .collect();
    let source = FakeSource::default()
        .with(
            "trabajo",
            InboxScope::ReviewRequested,
            Err(AppError::new(ErrorCode::Timeout, "lento")),
        )
        .with("personal", InboxScope::Authored, Ok(full));
    let inbox = app
        .sync_inbox(&source, "2026-12-08T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(inbox.entries.len(), 100);
    assert!(
        inbox
            .warnings
            .iter()
            .any(|w| w.contains("trabajo") && w.contains("por revisar")),
        "{:?}",
        inbox.warnings
    );
    assert!(
        inbox
            .warnings
            .iter()
            .any(|w| w.contains("personal") && w.contains("100")),
        "{:?}",
        inbox.warnings
    );
}

// Casos 6 y 7
#[tokio::test]
async fn local_state_and_offline_cache() {
    let (_d, app) = app().await;
    let f = support::fixture();

    // PR 7 de octo/demo: abierto en ReviewLens.
    let s = app.register_snapshot(support::snapshot(&f)).await.unwrap();
    let source = FakeSource::default().with(
        "trabajo",
        InboxScope::ReviewRequested,
        Ok(vec![
            item("octo", "demo", 7, "2026-12-01T00:00:00Z"),
            item("octo", "demo", 8, "2026-12-01T00:00:00Z"),
        ]),
    );
    let inbox = app
        .sync_inbox(&source, "2026-12-08T00:00:00Z")
        .await
        .unwrap();
    let state = |inbox: &reviewlens_core::Inbox, n: u32| {
        inbox
            .entries
            .iter()
            .find(|e| e.item.number == n)
            .map(|e| (e.local_state, e.snapshot_id.clone()))
            .unwrap()
    };
    assert_eq!(
        state(&inbox, 7),
        (LocalReviewState::InProgress, Some(s.id.clone()))
    );
    assert_eq!(state(&inbox, 8), (LocalReviewState::New, None));

    // Revision completa despues de la ultima actualizacion remota.
    app.mark_snapshot_reviewed(&s.id, None).await.unwrap();
    let cached = app.inbox().await.unwrap();
    assert_eq!(cached.synced_at.as_deref(), Some("2026-12-08T00:00:00Z"));
    assert_eq!(state(&cached, 7).0, LocalReviewState::Reviewed);

    // GitHub reporta una actualizacion posterior a la revision.
    let later = FakeSource::default().with(
        "trabajo",
        InboxScope::ReviewRequested,
        Ok(vec![item("octo", "demo", 7, "2999-01-01T00:00:00Z")]),
    );
    let inbox = app
        .sync_inbox(&later, "2999-01-02T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(state(&inbox, 7).0, LocalReviewState::UpdatedSinceReview);
}

#[tokio::test]
async fn empty_cache_before_first_sync() {
    let (_d, app) = app().await;
    let inbox = app.inbox().await.unwrap();
    assert!(inbox.entries.is_empty());
    assert_eq!(inbox.synced_at, None);
}
