//! Contrato E3, casos 3, 5 y 6 (tmp/test-first/E3-chat/casos.md).

use reviewlens_analysis::chat::{
    ChatContext, FindingFocus, HISTORY_LIMIT, build_chat_prompt, parse_references,
};
use reviewlens_analysis::inventory;
use reviewlens_core::{
    Block, Category, ChatMessage, Confidence, Evidence, EvidenceKind, Finding, MessageStatus,
    PrRef, PullRequestMeta, Risk, Role, Selection, Severity, Side, Snapshot,
};

const DIFF: &str = "diff --git a/src/app.rs b/src/app.rs
index 1111111..2222222 100644
--- a/src/app.rs
+++ b/src/app.rs
@@ -1,3 +1,3 @@
 one
-two
+TWO
 three
diff --git a/lib/old.rs b/lib/new.rs
similarity index 90%
rename from lib/old.rs
rename to lib/new.rs
index 3333333..4444444 100644
--- a/lib/old.rs
+++ b/lib/new.rs
@@ -1,1 +1,1 @@
-viejo
+nuevo
";

fn snapshot() -> Snapshot {
    Snapshot {
        id: "s1".into(),
        pr: PrRef {
            owner: "octo".into(),
            repo: "demo".into(),
            number: 3,
        },
        meta: PullRequestMeta {
            title: "Titulo".into(),
            body: "Descripcion del autor".into(),
            author: "ana".into(),
            state: "OPEN".into(),
            is_draft: false,
            base_ref_name: "main".into(),
            head_ref_name: "feat".into(),
            base_sha: "a".repeat(40),
            head_sha: "b".repeat(40),
            url: "https://github.com/octo/demo/pull/3".into(),
            additions: 2,
            deletions: 2,
            changed_files: 2,
        },
        files: reviewlens_diff::parse(DIFF.as_bytes()).unwrap(),
        diff_hash: "h".into(),
        merge_base: Some("c".repeat(40)),
        imported_at: "2026-12-08T00:00:00Z".into(),
    }
}

fn message(i: usize) -> ChatMessage {
    ChatMessage {
        id: format!("m{i}"),
        role: if i.is_multiple_of(2) {
            Role::User
        } else {
            Role::Assistant
        },
        content: format!("mensaje-numero-{i}"),
        selection: None,
        references: vec![],
        status: MessageStatus::Complete,
        created_at: String::new(),
    }
}

fn block() -> Block {
    Block {
        id: "b1".into(),
        title: "Renombre de lib".into(),
        intent: "Mueve old a new".into(),
        category: Category::Refactor,
        risk: Risk::Low,
        risk_reasons: vec![],
        fragment_ids: vec!["f1h0".into()],
        evidence: vec![],
        questions: vec![],
        findings: vec![],
        unclassified: false,
        scope: None,
        scope_reason: String::new(),
    }
}

// Caso 3
#[test]
fn references_are_parsed_and_validated() {
    let s = snapshot();
    let text = "Ver [ref:src/app.rs#L2-L3] y [ref:LEFT:lib/old.rs#L1-L1]. \
                Falsas: [ref:etc/passwd#L1-L2], [ref:src/app.rs#L5-L2], [ref:src/app.rs#L0-L1]. \
                Linea sola [ref:lib/new.rs#L1].";
    let refs = parse_references(text, &s);
    assert_eq!(refs.len(), 6);
    assert_eq!(refs[0].raw, "[ref:src/app.rs#L2-L3]");
    assert_eq!(
        (refs[0].side, refs[0].start_line, refs[0].end_line),
        (Side::Right, 2, 3)
    );
    assert_eq!(refs[0].sha.as_deref(), Some(s.meta.head_sha.as_str()));
    assert!(refs[0].valid);
    assert_eq!(refs[1].side, Side::Left);
    assert_eq!(refs[1].sha.as_deref(), s.merge_base.as_deref());
    assert!(refs[1].valid);
    assert!(!refs[2].valid, "ruta fuera del PR");
    assert!(!refs[3].valid, "rango invertido");
    assert!(!refs[4].valid, "linea 0");
    assert!(refs[5].valid);
    assert_eq!((refs[5].start_line, refs[5].end_line), (1, 1));
}

fn ctx<'a>(
    s: &'a Snapshot,
    frags: &'a [reviewlens_core::Fragment],
    block: Option<&'a Block>,
    selection: Option<&'a Selection>,
    lines: &'a [(u32, String)],
    history: &'a [ChatMessage],
) -> ChatContext<'a> {
    ChatContext {
        snapshot: s,
        fragments: frags,
        block,
        selection,
        selection_lines: lines,
        history,
        question: "Que hace esto?",
        focus: None,
    }
}

// Caso 5
#[test]
fn history_is_bounded() {
    let s = snapshot();
    let frags = inventory(&s);
    let history: Vec<ChatMessage> = (0..15).map(message).collect();
    let prompt = build_chat_prompt(&ctx(&s, &frags, None, None, &[], &history));
    assert!(!prompt.contains("mensaje-numero-4\n") && !prompt.contains("mensaje-numero-4<"));
    assert!(!prompt.contains("mensaje-numero-0"));
    for i in (15 - HISTORY_LIMIT)..15 {
        assert!(prompt.contains(&format!("mensaje-numero-{i}")), "falta {i}");
    }
}

// Caso 6
#[test]
fn prompt_includes_context_and_rules() {
    let s = snapshot();
    let frags = inventory(&s);
    let b = block();
    let selection = Selection {
        path: "src/app.rs".into(),
        side: Side::Right,
        start_line: 2,
        end_line: 2,
    };
    let lines = vec![(2, "TWO".to_string())];
    let prompt = build_chat_prompt(&ctx(&s, &frags, Some(&b), Some(&selection), &lines, &[]));
    assert!(prompt.contains("Descripcion del autor"));
    assert!(prompt.contains("Renombre de lib"));
    assert!(prompt.contains("+nuevo"), "diff del bloque");
    assert!(
        !prompt.contains("+TWO"),
        "fragmentos fuera del bloque no se incluyen"
    );
    assert!(
        prompt.contains("src/app.rs") && prompt.contains("2: TWO"),
        "seleccion"
    );
    assert!(prompt.to_lowercase().contains("no confiable"));
    assert!(prompt.contains("[ref:"));
    assert!(prompt.contains("Que hace esto?"));
    assert!(prompt.contains(&s.meta.head_sha));
}

// El hallazgo que el usuario tiene en pantalla llega al prompt con su codigo, y la pregunta se
// interpreta sobre el, no sobre el proyecto entero.
#[test]
fn prompt_focuses_on_the_finding_on_screen() {
    let s = snapshot();
    let frags = inventory(&s);
    let b = block();
    let finding = Finding {
        id: "h1".into(),
        severity: Severity::Major,
        title: "Sobrescribir response_body es fragil".into(),
        hypothesis: "send_file ya fija el body".into(),
        impact: "La descarga puede llegar vacia".into(),
        suggestion: "Usar un bloque ensure".into(),
        evidence: vec![Evidence {
            path: "src/app.rs".into(),
            side: Side::Right,
            start_line: 2,
            end_line: 2,
            kind: EvidenceKind::Inference,
            note: "linea que reemplaza el body".into(),
        }],
        confidence: Confidence::Medium,
        verification: "unverified".into(),
    };
    let lines = vec![vec![(2, "TWO".to_string())]];
    let mut context = ctx(&s, &frags, Some(&b), None, &[], &[]);
    context.focus = Some(FindingFocus {
        finding: &finding,
        evidence_lines: &lines,
    });
    let prompt = build_chat_prompt(&context);
    assert!(prompt.contains("EN PANTALLA"), "{prompt}");
    for text in [
        "Sobrescribir response_body es fragil",
        "send_file ya fija el body",
        "La descarga puede llegar vacia",
        "Usar un bloque ensure",
        "src/app.rs lineas 2-2",
        "2: TWO",
    ] {
        assert!(prompt.contains(text), "falta {text:?}");
    }
    let rule = prompt
        .find("se refiere a lo que esta EN PANTALLA")
        .expect("regla de foco");
    assert!(rule < prompt.find("Pregunta del usuario").unwrap());

    let without = build_chat_prompt(&ctx(&s, &frags, Some(&b), None, &[], &[]));
    assert!(!without.contains("<<<EN PANTALLA"));
}
