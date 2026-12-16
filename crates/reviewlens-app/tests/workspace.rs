//! Contrato E1, casos 16 a 23 (tmp/test-first/E1-git-storage/casos.md).

mod support;

use reviewlens_app::App;
use reviewlens_core::{ErrorCode, Side};
use support::{Fixture, fixture, snapshot};

async fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    (dir, App::new(store))
}

async fn linked(f: &Fixture, app: &App) {
    app.link_repo("octo", "demo", &f.local).await.unwrap();
}

#[tokio::test]
async fn register_without_linked_repo() {
    let f = fixture();
    let (_d, app) = app().await;
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    assert!(!saved.id.is_empty());
    assert_eq!(saved.merge_base, None);
    let status = app.workspace_status(&saved.id).await.unwrap();
    assert_eq!(status.repo_path, None);
    assert!(!status.objects_available);
}

#[tokio::test]
async fn link_rejects_foreign_remote() {
    let f = fixture();
    let (_d, app) = app().await;
    let err = app.link_repo("octo", "otro", &f.local).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    assert!(err.message.contains("no corresponde"), "{}", err.message);
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    assert_eq!(
        app.workspace_status(&saved.id).await.unwrap().repo_path,
        None
    );
}

#[tokio::test]
async fn link_stores_repository_root() {
    let f = fixture();
    let (_d, app) = app().await;
    let root = app
        .link_repo("octo", "demo", &f.local.join("app"))
        .await
        .unwrap();
    assert_eq!(
        std::fs::canonicalize(&root).unwrap(),
        std::fs::canonicalize(&f.local).unwrap()
    );
}

#[tokio::test]
async fn fetch_objects_computes_merge_base_and_keeps_id() {
    let f = fixture();
    let (_d, app) = app().await;
    linked(&f, &app).await;
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    let before = app.workspace_status(&saved.id).await.unwrap();
    assert!(before.repo_path.is_some());
    assert!(!before.objects_available);

    let updated = app.fetch_objects(&saved.id).await.unwrap();
    assert_eq!(updated.id, saved.id);
    assert_eq!(updated.merge_base.as_deref(), Some(f.base.as_str()));
    let after = app.workspace_status(&saved.id).await.unwrap();
    assert!(after.objects_available);
    assert_eq!(after.merge_base.as_deref(), Some(f.base.as_str()));
}

#[tokio::test]
async fn register_with_objects_present_computes_merge_base() {
    let f = fixture();
    support::git(&f.local, &["fetch", "-q", "origin", "refs/pull/7/head"]);
    let (_d, app) = app().await;
    linked(&f, &app).await;
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    assert_eq!(saved.merge_base.as_deref(), Some(f.base.as_str()));
}

#[tokio::test]
async fn code_context_by_index_and_side() {
    let f = fixture();
    let (_d, app) = app().await;
    linked(&f, &app).await;
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    app.fetch_objects(&saved.id).await.unwrap();

    let right = app
        .code_context(&saved.id, 0, Side::Right, 3, 3)
        .await
        .unwrap();
    assert_eq!(right.path, "app/models/user.rb");
    assert_eq!(right.lines[0].content, "    'b'");

    let left = app
        .code_context(&saved.id, 1, Side::Left, 1, 1)
        .await
        .unwrap();
    assert_eq!(left.path, "lib/old_name.rb");
    assert_eq!(left.sha, f.base);
    assert_eq!(left.lines[0].content, "uno");
}

#[tokio::test]
async fn code_context_rejects_missing_index_or_side() {
    let f = fixture();
    let (_d, app) = app().await;
    linked(&f, &app).await;
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    app.fetch_objects(&saved.id).await.unwrap();

    assert_eq!(
        app.code_context(&saved.id, 99, Side::Right, 1, 5)
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    // Indice 2: archivo nuevo, no tiene lado LEFT.
    assert_eq!(
        app.code_context(&saved.id, 2, Side::Left, 1, 5)
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    assert_eq!(
        app.code_context("no-existe", 0, Side::Right, 1, 5)
            .await
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
}

#[tokio::test]
async fn code_context_explains_missing_repo_or_objects() {
    let f = fixture();
    let (_d, app) = app().await;
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    let err = app
        .code_context(&saved.id, 0, Side::Right, 1, 5)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    assert!(err.message.contains("Vincula"), "{}", err.message);

    linked(&f, &app).await;
    let err = app
        .code_context(&saved.id, 0, Side::Right, 1, 5)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    assert!(err.message.contains("Descarga"), "{}", err.message);
}

// Contrato E5 simbolos, caso 6.
#[tokio::test]
async fn symbol_context_reads_the_side_by_sha() {
    use reviewlens_core::CodeSymbolKind;
    let f = fixture();
    let (_d, app) = app().await;
    linked(&f, &app).await;
    let saved = app.register_snapshot(snapshot(&f)).await.unwrap();
    app.fetch_objects(&saved.id).await.unwrap();

    let right = app
        .symbol_context(&saved.id, 0, Side::Right, 3, Some(CodeSymbolKind::Method))
        .await
        .unwrap();
    let symbol = right.symbol.unwrap();
    assert_eq!(
        (symbol.name.as_str(), symbol.start_line, symbol.end_line),
        ("name", 2, 4)
    );
    let context = right.context.unwrap();
    assert_eq!(context.lines.len(), 3);
    assert_eq!(context.lines[1].content, "    'b'");

    let left = app
        .symbol_context(&saved.id, 0, Side::Left, 3, Some(CodeSymbolKind::Method))
        .await
        .unwrap();
    assert_eq!(left.context.unwrap().lines[1].content, "    'a'");

    let class = app
        .symbol_context(&saved.id, 0, Side::Right, 3, Some(CodeSymbolKind::Class))
        .await
        .unwrap();
    assert_eq!(class.symbol.unwrap().end_line, 5);

    // Linea fuera de todo metodo: sin simbolo ni contexto, sin error.
    let none = app
        .symbol_context(&saved.id, 2, Side::Right, 1, Some(CodeSymbolKind::Method))
        .await
        .unwrap();
    assert!(none.symbol.is_none() && none.context.is_none());
}
