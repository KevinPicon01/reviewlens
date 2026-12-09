//! Contrato E5 identidad, caso 7: cuenta de gh por repositorio.

use reviewlens_app::App;

#[tokio::test]
async fn repo_account_is_saved_case_insensitively() {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store);
    assert_eq!(app.repo_account("Octo", "Demo").await.unwrap(), None);
    app.set_repo_account("Octo", "Demo", Some("KevinPicon01"))
        .await
        .unwrap();
    assert_eq!(
        app.repo_account("octo", "demo").await.unwrap().as_deref(),
        Some("KevinPicon01")
    );
    assert_eq!(app.repo_account("octo", "otro").await.unwrap(), None);
    app.set_repo_account("octo", "demo", None).await.unwrap();
    assert_eq!(app.repo_account("Octo", "Demo").await.unwrap(), None);
    assert!(
        app.set_repo_account("octo", "demo", Some("a b"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn retention_days_are_validated_and_persisted() {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store);
    assert_eq!(app.retention_days().await.unwrap(), 30);
    app.set_retention_days(7).await.unwrap();
    assert_eq!(app.retention_days().await.unwrap(), 7);
    assert!(app.set_retention_days(0).await.is_err());
    assert!(app.set_retention_days(366).await.is_err());
    assert_eq!(app.retention_days().await.unwrap(), 7);
}
