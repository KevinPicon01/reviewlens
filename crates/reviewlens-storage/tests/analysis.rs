//! Contrato E2, casos 16 y 17 (tmp/test-first/E2-analisis/casos.md).

use reviewlens_core::{
    Analysis, Block, Category, Coverage, FileChange, FileStatus, Fragment, PrRef, PullRequestMeta,
    Risk, Snapshot,
};
use reviewlens_storage::Store;
use sqlx::Row;

async fn store_with_snapshot() -> (tempfile::TempDir, Store, String) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("db.sqlite")).await.unwrap();
    let mut snapshot = Snapshot {
        id: String::new(),
        pr: PrRef {
            owner: "octo".into(),
            repo: "demo".into(),
            number: 1,
        },
        meta: PullRequestMeta {
            title: "t".into(),
            body: String::new(),
            author: "ana".into(),
            state: "OPEN".into(),
            is_draft: false,
            base_ref_name: "main".into(),
            head_ref_name: "feat".into(),
            base_sha: "a".repeat(40),
            head_sha: "b".repeat(40),
            url: "https://github.com/octo/demo/pull/1".into(),
            additions: 2,
            deletions: 0,
            changed_files: 2,
        },
        files: vec![
            FileChange {
                old_path: None,
                new_path: Some("a.rs".into()),
                status: FileStatus::Added,
                binary: false,
                mode_change: None,
                additions: 1,
                deletions: 0,
                hunks: vec![],
            };
            2
        ],
        diff_hash: "h".into(),
        merge_base: None,
        imported_at: "2026-12-08T00:00:00Z".into(),
    };
    store.save_snapshot(&mut snapshot).await.unwrap();
    (dir, store, snapshot.id)
}

fn fragment(id: &str, file_index: u32) -> Fragment {
    Fragment {
        id: id.into(),
        file_index,
        hunk_index: None,
        path: "a.rs".into(),
        additions: 1,
        deletions: 0,
    }
}

fn block(id: &str, fragment_ids: &[&str], risk: Risk) -> Block {
    Block {
        id: id.into(),
        title: format!("Bloque {id}"),
        intent: "i".into(),
        category: Category::Feature,
        risk,
        risk_reasons: vec![],
        fragment_ids: fragment_ids.iter().map(|s| s.to_string()).collect(),
        evidence: vec![],
        questions: vec!["por que?".into()],
        findings: vec![],
        unclassified: false,
        scope: None,
        scope_reason: String::new(),
    }
}

fn analysis(snapshot_id: &str, blocks: Vec<Block>) -> Analysis {
    Analysis {
        snapshot_id: snapshot_id.into(),
        adapter: "claude-code".into(),
        prompt_version: "analysis-v1".into(),
        created_at: "2026-12-08T00:00:00Z".into(),
        fragments: vec![fragment("f0m", 0), fragment("f1m", 1)],
        blocks,
        coverage: Coverage {
            total_lines: 2,
            covered_lines: 2,
            unclassified_lines: 0,
        },
        warnings: vec!["aviso".into()],
    }
}

async fn count(store: &Store, table: &'static str) -> i64 {
    let sql = match table {
        "blocks" => "SELECT COUNT(*) AS n FROM blocks",
        "block_fragments" => "SELECT COUNT(*) AS n FROM block_fragments",
        _ => "SELECT COUNT(*) AS n FROM analyses",
    };
    sqlx::query(sql)
        .fetch_one(store.pool())
        .await
        .unwrap()
        .get("n")
}

// Caso 16
#[tokio::test]
async fn save_and_read_analysis() {
    let (_dir, store, id) = store_with_snapshot().await;
    assert!(store.get_analysis(&id).await.unwrap().is_none());
    let a = analysis(
        &id,
        vec![
            block("b1", &["f0m"], Risk::Low),
            block("b2", &["f1m"], Risk::High),
        ],
    );
    store.save_analysis(&a).await.unwrap();
    assert_eq!(store.get_analysis(&id).await.unwrap(), Some(a));
    assert_eq!(count(&store, "blocks").await, 2);
    assert_eq!(count(&store, "block_fragments").await, 2);
}

// Caso 16b: el analisis exige un snapshot existente y fragmentos con un solo bloque.
#[tokio::test]
async fn analysis_integrity_is_enforced() {
    let (_dir, store, id) = store_with_snapshot().await;
    assert!(
        store
            .save_analysis(&analysis(
                "no-existe",
                vec![block("b1", &["f0m"], Risk::Low)]
            ))
            .await
            .is_err()
    );
    let dup = analysis(
        &id,
        vec![
            block("b1", &["f0m"], Risk::Low),
            block("b2", &["f0m", "f1m"], Risk::Low),
        ],
    );
    assert!(store.save_analysis(&dup).await.is_err());
    assert!(
        store.get_analysis(&id).await.unwrap().is_none(),
        "nada a medias tras un error"
    );
}

// Caso 17
#[tokio::test]
async fn reanalysis_replaces_previous() {
    let (_dir, store, id) = store_with_snapshot().await;
    store
        .save_analysis(&analysis(
            &id,
            vec![
                block("b1", &["f0m"], Risk::Low),
                block("b2", &["f1m"], Risk::Low),
            ],
        ))
        .await
        .unwrap();
    let second = analysis(&id, vec![block("b1", &["f0m", "f1m"], Risk::Medium)]);
    store.save_analysis(&second).await.unwrap();
    assert_eq!(store.get_analysis(&id).await.unwrap(), Some(second));
    assert_eq!(count(&store, "blocks").await, 1);
    assert_eq!(count(&store, "block_fragments").await, 2);
    assert_eq!(count(&store, "analyses").await, 1);
}
