//! Contrato E5 auditoria, caso 7.

use reviewlens_app::App;
use reviewlens_core::{
    Analysis, Block, Category, Confidence, Coverage, ErrorCode, Finding, FindingState, PrRef,
    PullRequestMeta, Risk, Severity, Snapshot,
};

fn snapshot() -> Snapshot {
    Snapshot {
        id: String::new(),
        pr: PrRef {
            owner: "o".into(),
            repo: "r".into(),
            number: 1,
        },
        meta: PullRequestMeta {
            title: "t".into(),
            body: String::new(),
            author: "a".into(),
            state: "OPEN".into(),
            is_draft: false,
            base_ref_name: "main".into(),
            head_ref_name: "f".into(),
            base_sha: "a".repeat(40),
            head_sha: "b".repeat(40),
            url: String::new(),
            additions: 0,
            deletions: 0,
            changed_files: 0,
        },
        files: vec![],
        diff_hash: "h".into(),
        merge_base: None,
        imported_at: String::new(),
    }
}

fn analysis(id: &str, finding_ids: &[&str]) -> Analysis {
    Analysis {
        snapshot_id: id.into(),
        adapter: "fake".into(),
        prompt_version: "v".into(),
        created_at: String::new(),
        fragments: vec![],
        blocks: vec![Block {
            id: "b1".into(),
            title: "t".into(),
            intent: String::new(),
            category: Category::Fix,
            risk: Risk::Low,
            risk_reasons: vec![],
            fragment_ids: vec![],
            evidence: vec![],
            questions: vec![],
            findings: finding_ids
                .iter()
                .map(|fid| Finding {
                    id: fid.to_string(),
                    severity: Severity::Minor,
                    title: String::new(),
                    hypothesis: "h".into(),
                    impact: "i".into(),
                    suggestion: String::new(),
                    evidence: vec![],
                    confidence: Confidence::Low,
                    verification: "unverified".into(),
                })
                .collect(),
            unclassified: false,
            scope: None,
            scope_reason: String::new(),
        }],
        coverage: Coverage {
            total_lines: 0,
            covered_lines: 0,
            unclassified_lines: 0,
        },
        warnings: vec![],
    }
}

#[tokio::test]
async fn finding_states_are_human_and_follow_reanalysis() {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store);
    let id = app.register_snapshot(snapshot()).await.unwrap().id;
    app.store()
        .save_analysis(&analysis(&id, &["ha", "hb"]))
        .await
        .unwrap();

    app.set_finding_state(&id, "ha", FindingState::Reproduced)
        .await
        .unwrap();
    app.set_finding_state(&id, "hb", FindingState::Discarded)
        .await
        .unwrap();
    app.set_finding_state(&id, "hb", FindingState::StaticallyVerified)
        .await
        .unwrap();
    let err = app
        .set_finding_state(&id, "hz", FindingState::Discarded)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
    let states: Vec<(String, FindingState)> = app
        .finding_states(&id)
        .await
        .unwrap()
        .into_iter()
        .map(|r| (r.finding_id, r.state))
        .collect();
    assert_eq!(
        states,
        vec![
            ("ha".into(), FindingState::Reproduced),
            ("hb".into(), FindingState::StaticallyVerified)
        ]
    );

    // Reanalisis: "hb" ya no existe y su estado deja de mostrarse.
    app.store()
        .save_analysis(&analysis(&id, &["ha", "hc"]))
        .await
        .unwrap();
    let ids: Vec<String> = app
        .finding_states(&id)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.finding_id)
        .collect();
    assert_eq!(ids, vec!["ha".to_string()]);
}
