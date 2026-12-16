//! Contrato E4, casos 1 a 6 (tmp/test-first/E4-publicacion/casos.md).

use reviewlens_core::{Draft, DraftStatus, PrRef, PullRequestMeta, ReviewEvent, Side, Snapshot};
use reviewlens_review::{build_payload, validate_anchor};
use serde_json::{Value, json};

const DIFF: &str = "diff --git a/src/app.rs b/src/app.rs
index 1111111..2222222 100644
--- a/src/app.rs
+++ b/src/app.rs
@@ -1,4 +1,4 @@
 one
-two
+TWO
 three
 four
@@ -20,2 +20,3 @@
 twenty
+twenty and a half
 twenty one
";

fn snapshot() -> Snapshot {
    Snapshot {
        id: "s1".into(),
        pr: PrRef {
            owner: "octo".into(),
            repo: "demo".into(),
            number: 9,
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
            url: "https://github.com/octo/demo/pull/9".into(),
            additions: 2,
            deletions: 1,
            changed_files: 1,
        },
        files: reviewlens_diff::parse(DIFF.as_bytes()).unwrap(),
        diff_hash: "h".into(),
        merge_base: None,
        imported_at: String::new(),
    }
}

fn draft(
    id: &str,
    path: Option<&str>,
    side: Side,
    line: Option<u32>,
    start: Option<u32>,
    body: &str,
) -> Draft {
    Draft {
        id: id.into(),
        snapshot_id: "s1".into(),
        path: path.map(String::from),
        side,
        line,
        start_line: start,
        body: body.into(),
        status: DraftStatus::Pending,
        version: 1,
        created_at: String::new(),
        updated_at: String::new(),
        remote_url: None,
        carried_from: None,
    }
}

// Caso 1
#[test]
fn anchors_on_added_or_context_lines() {
    let s = snapshot();
    assert!(
        validate_anchor(&s, "src/app.rs", Side::Right, 2, None).is_ok(),
        "agregada"
    );
    assert!(
        validate_anchor(&s, "src/app.rs", Side::Right, 3, None).is_ok(),
        "contexto"
    );
    assert!(
        validate_anchor(&s, "src/app.rs", Side::Left, 2, None).is_ok(),
        "borrada en LEFT"
    );
    assert!(
        validate_anchor(&s, "src/app.rs", Side::Left, 21, None).is_ok(),
        "contexto LEFT"
    );
    assert!(validate_anchor(&s, "src/app.rs", Side::Right, 21, None).is_ok());
    assert!(
        validate_anchor(&s, "src/app.rs", Side::Left, 22, None).is_err(),
        "LEFT 22 no existe"
    );
}

// Caso 2
#[test]
fn anchors_outside_the_diff_are_rejected() {
    let s = snapshot();
    assert!(
        validate_anchor(&s, "src/app.rs", Side::Right, 10, None).is_err(),
        "entre hunks"
    );
    assert!(validate_anchor(&s, "src/otro.rs", Side::Right, 2, None).is_err());
    assert!(validate_anchor(&s, "src/app.rs", Side::Right, 0, None).is_err());
}

// Caso 3
#[test]
fn multiline_ranges_stay_inside_one_hunk() {
    let s = snapshot();
    assert!(validate_anchor(&s, "src/app.rs", Side::Right, 4, Some(1)).is_ok());
    assert!(
        validate_anchor(&s, "src/app.rs", Side::Right, 21, Some(3)).is_err(),
        "cruza hunks"
    );
    assert!(
        validate_anchor(&s, "src/app.rs", Side::Right, 3, Some(3)).is_err(),
        "start == line"
    );
    assert!(
        validate_anchor(&s, "src/app.rs", Side::Right, 2, Some(4)).is_err(),
        "start > line"
    );
}

// Caso 4
#[test]
fn payload_matches_github_contract() {
    let s = snapshot();
    let drafts = vec![
        draft(
            "d1",
            Some("src/app.rs"),
            Side::Right,
            Some(2),
            None,
            "Por que mayusculas?",
        ),
        draft(
            "d2",
            Some("src/app.rs"),
            Side::Right,
            Some(4),
            Some(1),
            "Bloque entero",
        ),
        draft("d3", None, Side::Right, None, None, "Comentario general"),
    ];
    let p = build_payload(&s, ReviewEvent::Comment, "Resumen", &drafts).unwrap();
    let v: Value = serde_json::from_str(&p.json).unwrap();
    assert_eq!(v["commit_id"], json!("b".repeat(40)));
    assert_eq!(v["event"], json!("COMMENT"));
    assert_eq!(v["body"], json!("Resumen\n\nComentario general"));
    assert_eq!(p.body, "Resumen\n\nComentario general");
    assert_eq!(
        v["comments"],
        json!([
            {"path": "src/app.rs", "line": 2, "side": "RIGHT", "body": "Por que mayusculas?"},
            {"path": "src/app.rs", "line": 4, "side": "RIGHT", "start_line": 1, "start_side": "RIGHT", "body": "Bloque entero"}
        ])
    );
}

// Caso 5
#[test]
fn event_rules() {
    let s = snapshot();
    assert!(build_payload(&s, ReviewEvent::RequestChanges, "  ", &[]).is_err());
    assert!(build_payload(&s, ReviewEvent::Comment, "", &[]).is_err());
    assert!(build_payload(&s, ReviewEvent::Approve, "", &[]).is_ok());
    let only_comment = [draft(
        "d1",
        Some("src/app.rs"),
        Side::Right,
        Some(2),
        None,
        "x",
    )];
    assert!(build_payload(&s, ReviewEvent::Comment, "", &only_comment).is_ok());
    let invalid = [draft(
        "d1",
        Some("src/app.rs"),
        Side::Right,
        Some(10),
        None,
        "x",
    )];
    assert!(
        build_payload(&s, ReviewEvent::Comment, "ok", &invalid).is_err(),
        "anclaje invalido"
    );
    let empty = [draft(
        "d1",
        Some("src/app.rs"),
        Side::Right,
        Some(2),
        None,
        "  ",
    )];
    assert!(
        build_payload(&s, ReviewEvent::Comment, "ok", &empty).is_err(),
        "borrador vacio"
    );
}

// Caso 6
#[test]
fn hash_is_stable_and_content_sensitive() {
    let s = snapshot();
    let a = [draft(
        "d1",
        Some("src/app.rs"),
        Side::Right,
        Some(2),
        None,
        "x",
    )];
    let b = [draft(
        "d1",
        Some("src/app.rs"),
        Side::Right,
        Some(2),
        None,
        "y",
    )];
    let h1 = build_payload(&s, ReviewEvent::Comment, "r", &a)
        .unwrap()
        .hash;
    let h2 = build_payload(&s, ReviewEvent::Comment, "r", &a)
        .unwrap()
        .hash;
    let h3 = build_payload(&s, ReviewEvent::Comment, "r", &b)
        .unwrap()
        .hash;
    let h4 = build_payload(&s, ReviewEvent::Approve, "r", &a)
        .unwrap()
        .hash;
    assert_eq!(h1, h2);
    assert_ne!(h1, h3);
    assert_ne!(h1, h4);
    assert_eq!(h1.len(), 64);
}

// E5 borradores, apoyo de los casos 5 y 8.
#[test]
fn anchor_text_reads_the_anchored_side() {
    let s = snapshot();
    for (side, line) in [(Side::Right, 1), (Side::Left, 1)] {
        let text = reviewlens_review::anchor_text(
            &s,
            &s.files[0].new_path.clone().unwrap(),
            side,
            line,
            None,
        );
        assert_eq!(text.map(|t| t.len()), Some(1), "{side:?}:{line}");
    }
    assert_eq!(
        reviewlens_review::anchor_text(&s, "nope.rs", Side::Right, 1, None),
        None
    );
}
