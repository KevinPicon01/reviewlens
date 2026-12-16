//! Contrato E5 auditoria (tmp/test-first/E5-auditoria/casos.md), casos 1 a 6.

use std::collections::HashSet;

use reviewlens_analysis::{dedupe_findings, inventory, validate};
use reviewlens_core::{PrRef, PullRequestMeta, Scope, Severity, Snapshot};
use serde_json::{Value, json};

const DIFF: &str = "diff --git a/src/app.rs b/src/app.rs
index 1111111..2222222 100644
--- a/src/app.rs
+++ b/src/app.rs
@@ -1,3 +1,3 @@
 one
-two
+TWO
 three
@@ -10,2 +10,3 @@
 ten
+ten and a half
 eleven
";

fn snapshot(body: &str) -> Snapshot {
    Snapshot {
        id: "s".into(),
        pr: PrRef {
            owner: "o".into(),
            repo: "r".into(),
            number: 1,
        },
        meta: PullRequestMeta {
            title: "t".into(),
            body: body.into(),
            author: "a".into(),
            state: "OPEN".into(),
            is_draft: false,
            base_ref_name: "main".into(),
            head_ref_name: "f".into(),
            base_sha: "a".repeat(40),
            head_sha: "b".repeat(40),
            url: String::new(),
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

fn finding(hypothesis: &str, severity: &str, line: u32) -> Value {
    json!({
        "severity": severity,
        "hypothesis": hypothesis,
        "impact": "impacto",
        "confidence": "medium",
        "evidence": [{"path": "src/app.rs", "side": "RIGHT", "startLine": line, "endLine": line, "kind": "observation", "note": "n"}]
    })
}

fn block(fragment: &str, scope: Option<(&str, &str)>, findings: Vec<Value>) -> Value {
    let mut b = json!({
        "title": "t", "intent": "i", "category": "feature", "risk": "low", "riskReasons": [],
        "fragmentIds": [fragment], "evidence": [], "questions": [], "findings": findings
    });
    if let Some((scope, reason)) = scope {
        b["scope"] = json!(scope);
        b["scopeReason"] = json!(reason);
    }
    b
}

fn run(body: &str, blocks: Vec<Value>) -> (Vec<reviewlens_core::Block>, Vec<String>) {
    let s = snapshot(body);
    let ids: Vec<String> = inventory(&s).into_iter().map(|f| f.id).collect();
    let allowed: HashSet<&str> = ids.iter().map(String::as_str).collect();
    validate(&json!({ "blocks": blocks }), &s, &allowed).unwrap()
}

#[test]
fn caso1_2_3_scope_rules() {
    let (blocks, _) = run(
        "Agrega soporte para TWO.",
        vec![
            block(
                "f0h0",
                Some(("necessary", "La descripcion pide TWO")),
                vec![],
            ),
            block("f0h1", None, vec![]),
        ],
    );
    assert_eq!(blocks[0].scope, Some(Scope::Necessary));
    assert_eq!(blocks[0].scope_reason, "La descripcion pide TWO");
    assert_eq!(blocks[1].scope, Some(Scope::NoEvidence));

    let (blocks, _) = run(
        "   ",
        vec![block("f0h0", Some(("necessary", "Se nota")), vec![])],
    );
    assert_eq!(blocks[0].scope, Some(Scope::NoEvidence));
    assert!(
        blocks[0].scope_reason.contains("no describe"),
        "{}",
        blocks[0].scope_reason
    );

    let (blocks, _) = run(
        "Algo",
        vec![
            block("f0h0", Some(("justified", " ")), vec![]),
            block(
                "f0h1",
                Some(("doubtful", "No se relaciona con la descripcion")),
                vec![],
            ),
        ],
    );
    assert_eq!(blocks[0].scope, Some(Scope::NoEvidence));
    assert_eq!(blocks[1].scope, Some(Scope::Doubtful));
}

#[test]
fn caso4_5_stable_ids_and_dedupe() {
    let (mut blocks, _) = run(
        "x",
        vec![
            block(
                "f0h0",
                None,
                vec![
                    finding("Falta validar nulos.", "minor", 2),
                    finding("Otro problema", "info", 2),
                ],
            ),
            block(
                "f0h1",
                None,
                vec![
                    finding("  falta VALIDAR nulos ", "major", 2),
                    finding("Falta validar nulos.", "minor", 11),
                ],
            ),
        ],
    );
    let a = &blocks[0].findings[0];
    let b = &blocks[1].findings[0];
    assert!(!a.id.is_empty());
    assert_eq!(a.id, b.id, "misma causa y evidencia");
    assert_ne!(a.id, blocks[1].findings[1].id, "otra evidencia");
    assert_ne!(a.id, blocks[0].findings[1].id, "otra causa");

    let removed = dedupe_findings(&mut blocks);
    assert_eq!(removed, 1);
    assert_eq!(blocks[0].findings.len(), 2);
    assert_eq!(
        blocks[0].findings[0].severity,
        Severity::Major,
        "conserva la mas alta"
    );
    assert_eq!(blocks[1].findings.len(), 1);
    assert_eq!(blocks[1].findings[0].evidence[0].start_line, 11);
}

#[test]
fn caso6_claims_of_running_tests_are_flagged() {
    let (_, warnings) = run(
        "x",
        vec![block(
            "f0h0",
            None,
            vec![finding("Ejecute los tests y fallan", "major", 2)],
        )],
    );
    assert!(
        warnings.iter().any(|w| w.contains("solo lee")),
        "{warnings:?}"
    );
    let (_, warnings) = run(
        "x",
        vec![block(
            "f0h0",
            None,
            vec![finding("Los tests cubren el caso", "info", 2)],
        )],
    );
    assert!(
        !warnings.iter().any(|w| w.contains("solo lee")),
        "{warnings:?}"
    );
}

/// Caso 7: el esquema y el prompt piden titulo y sugerencia.
#[test]
fn caso7_schema_and_prompt_ask_for_title_and_suggestion() {
    let schema: Value = serde_json::from_str(&reviewlens_analysis::output_schema()).unwrap();
    let finding = &schema["properties"]["blocks"]["items"]["properties"]["findings"]["items"];
    let required: Vec<&str> = finding["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    for field in ["title", "suggestion", "hypothesis", "impact"] {
        assert!(required.contains(&field), "{field} en {required:?}");
        assert_eq!(finding["properties"][field]["type"], "string");
    }
    let s = snapshot("x");
    let frags = inventory(&s);
    let refs: Vec<&reviewlens_core::Fragment> = frags.iter().collect();
    let prompt = reviewlens_analysis::build_prompt(&s, &refs);
    for needle in [
        "title",
        "suggestion",
        "escenario",
        "maximo 2 frases",
        "12 palabras",
    ] {
        assert!(prompt.contains(needle), "prompt sin {needle}");
    }
    assert_eq!(reviewlens_analysis::PROMPT_VERSION, "analysis-v4");
}

/// Caso 8: titulo y sugerencia se conservan y una salida antigua sigue valiendo.
#[test]
fn caso8_title_and_suggestion_are_kept_and_optional() {
    let mut f = finding("Explicacion", "major", 2);
    f["title"] = json!("Titulo corto");
    f["suggestion"] = json!("x".repeat(5000));
    let (blocks, _) = run(
        "x",
        vec![block("f0h0", None, vec![f, finding("Vieja", "info", 2)])],
    );
    let kept = &blocks[0].findings[0];
    assert_eq!(kept.title, "Titulo corto");
    assert!(
        kept.suggestion.chars().count() <= 2001,
        "{}",
        kept.suggestion.len()
    );
    assert!(!kept.suggestion.is_empty());
    let old = &blocks[0].findings[1];
    assert_eq!((old.title.as_str(), old.suggestion.as_str()), ("", ""));
}

/// Caso 9: afirmar ejecucion en la sugerencia tambien se marca.
#[test]
fn caso9_claims_in_suggestion_are_flagged() {
    let mut f = finding("Algo falla", "major", 2);
    f["suggestion"] = json!("Corri los tests y fallan, agrega un guard");
    let (_, warnings) = run("x", vec![block("f0h0", None, vec![f])]);
    assert!(
        warnings.iter().any(|w| w.contains("solo lee")),
        "{warnings:?}"
    );
}
