//! Pipeline de analisis semantico (seccion 05 de la especificacion):
//! inventario de fragmentos sin IA, agrupacion por lotes con el agente, validacion estricta,
//! consolidacion con cobertura total, reglas de riesgo que solo elevan.

pub mod chat;
mod prompt;
mod rules;
pub mod setup;

use std::collections::HashSet;
use std::future::Future;

use reviewlens_core::{
    Analysis, AnalysisProgress, AppError, Block, Category, Coverage, ErrorCode, Evidence, Finding,
    Fragment, Risk, Scope, Snapshot,
};
use serde::Deserialize;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

pub use prompt::{build_prompt, output_schema};
pub use rules::apply_rules;

/// Cambia cuando cambia el prompt o el esquema; se guarda con cada analisis.
pub const PROMPT_VERSION: &str = "analysis-v4";
pub const UNCLASSIFIED_TITLE: &str = "Sin clasificar";

#[derive(Debug, Clone, Copy)]
pub struct BatchLimits {
    /// Lineas modificadas por lote (un fragmento mas grande va solo).
    pub max_lines: u32,
    pub max_fragments: usize,
}

impl Default for BatchLimits {
    fn default() -> Self {
        Self {
            max_lines: 1200,
            max_fragments: 80,
        }
    }
}

/// Ejecuta un lote contra el agente y devuelve su salida estructurada.
pub trait BatchRunner {
    /// Nombre del adaptador, guardado con el analisis.
    fn adapter(&self) -> &str {
        "desconocido"
    }

    fn run(
        &mut self,
        prompt: String,
        schema: String,
    ) -> impl Future<Output = Result<Value, AppError>> + Send;
}

/// Inventario determinista: un fragmento por hunk; un fragmento meta por archivo sin hunks.
pub fn inventory(snapshot: &Snapshot) -> Vec<Fragment> {
    let mut out = Vec::new();
    for (fi, file) in snapshot.files.iter().enumerate() {
        let path = file.display_path().to_string();
        if file.hunks.is_empty() {
            out.push(Fragment {
                id: format!("f{fi}m"),
                file_index: fi as u32,
                hunk_index: None,
                path,
                additions: file.additions,
                deletions: file.deletions,
            });
            continue;
        }
        for (hi, hunk) in file.hunks.iter().enumerate() {
            let (mut additions, mut deletions) = (0, 0);
            for line in &hunk.lines {
                match line.kind {
                    reviewlens_core::LineKind::Add => additions += 1,
                    reviewlens_core::LineKind::Delete => deletions += 1,
                    reviewlens_core::LineKind::Context => {}
                }
            }
            out.push(Fragment {
                id: format!("f{fi}h{hi}"),
                file_index: fi as u32,
                hunk_index: Some(hi as u32),
                path: path.clone(),
                additions,
                deletions,
            });
        }
    }
    out
}

/// Agrupa fragmentos consecutivos en lotes acotados, conservando el orden.
pub fn batches(fragments: &[Fragment], limits: BatchLimits) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut lines = 0u32;
    for (i, f) in fragments.iter().enumerate() {
        let w = f.weight();
        let full = !current.is_empty()
            && (lines + w > limits.max_lines || current.len() >= limits.max_fragments.max(1));
        if full {
            groups.push(std::mem::take(&mut current));
            lines = 0;
        }
        current.push(i);
        lines += w;
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProposedOutput {
    blocks: Vec<ProposedBlock>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProposedBlock {
    title: String,
    intent: String,
    category: Category,
    risk: Risk,
    #[serde(default)]
    risk_reasons: Vec<String>,
    fragment_ids: Vec<String>,
    #[serde(default)]
    evidence: Vec<Evidence>,
    #[serde(default)]
    questions: Vec<String>,
    #[serde(default)]
    findings: Vec<Finding>,
    #[serde(default)]
    scope: Option<Scope>,
    #[serde(default)]
    scope_reason: String,
}

const MAX_TEXT: usize = 2000;

/// Valida la salida de un lote. Cualquier referencia fuera del lote o del snapshot la rechaza.
/// Devuelve bloques sin id definitivo y avisos no fatales.
pub fn validate(
    raw: &Value,
    snapshot: &Snapshot,
    allowed: &HashSet<&str>,
) -> Result<(Vec<Block>, Vec<String>), String> {
    let output: ProposedOutput = serde_json::from_value(raw.clone())
        .map_err(|e| format!("Salida con formato invalido: {e}"))?;
    let paths: HashSet<&str> = snapshot
        .files
        .iter()
        .flat_map(|f| [f.old_path.as_deref(), f.new_path.as_deref()])
        .flatten()
        .collect();
    let check_evidence = |e: &Evidence| -> Result<(), String> {
        if !paths.contains(e.path.as_str()) {
            return Err(format!("Evidencia fuera del PR: {}", e.path));
        }
        if e.start_line == 0 || e.start_line > e.end_line {
            return Err(format!(
                "Rango invalido en {}: {}-{}",
                e.path, e.start_line, e.end_line
            ));
        }
        Ok(())
    };

    let mut seen: HashSet<String> = HashSet::new();
    let mut warnings = Vec::new();
    let mut blocks = Vec::new();
    for proposed in output.blocks {
        for id in &proposed.fragment_ids {
            if !allowed.contains(id.as_str()) {
                return Err(format!("Fragmento desconocido: {id}"));
            }
        }
        for e in proposed
            .evidence
            .iter()
            .chain(proposed.findings.iter().flat_map(|f| f.evidence.iter()))
        {
            check_evidence(e)?;
        }
        let mut fragment_ids = Vec::new();
        for id in proposed.fragment_ids {
            if seen.insert(id.clone()) {
                fragment_ids.push(id);
            } else {
                warnings.push(format!(
                    "El fragmento {id} aparecia en mas de un bloque; se conserva el primero."
                ));
            }
        }
        if fragment_ids.is_empty() {
            continue;
        }
        let (scope, scope_reason) =
            resolve_scope(proposed.scope, &proposed.scope_reason, &snapshot.meta.body);
        for f in &proposed.findings {
            if claims_execution(f) {
                warnings.push(format!(
                    "Un hallazgo dice que se ejecutaron pruebas (\"{}\"), pero el agente solo lee archivos: tratalo como hipotesis.",
                    clip_to(&f.hypothesis, 80)
                ));
            }
        }
        blocks.push(Block {
            id: String::new(),
            title: clip(&proposed.title),
            intent: clip(&proposed.intent),
            category: proposed.category,
            risk: proposed.risk,
            risk_reasons: proposed.risk_reasons.iter().map(|r| clip(r)).collect(),
            fragment_ids,
            evidence: proposed.evidence,
            questions: proposed.questions.iter().map(|q| clip(q)).collect(),
            findings: proposed
                .findings
                .into_iter()
                .map(|f| Finding {
                    id: finding_id(&f),
                    verification: "unverified".into(),
                    title: clip(&f.title),
                    suggestion: clip(&f.suggestion),
                    ..f
                })
                .collect(),
            unclassified: false,
            scope: Some(scope),
            scope_reason,
        });
    }
    Ok((blocks, warnings))
}

fn clip(text: &str) -> String {
    clip_to(text, MAX_TEXT)
}

fn clip_to(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

const NO_REQUIREMENT: &str =
    "El PR no describe un requerimiento contra el cual comparar este cambio.";

/// Alcance final: sin descripcion no hay requisito que cumplir, y un alcance positivo
/// necesita un motivo.
fn resolve_scope(proposed: Option<Scope>, reason: &str, body: &str) -> (Scope, String) {
    let reason = clip(reason.trim());
    match proposed {
        None => (Scope::NoEvidence, reason),
        Some(Scope::Necessary) if body.trim().is_empty() => {
            (Scope::NoEvidence, NO_REQUIREMENT.to_string())
        }
        Some(Scope::Necessary | Scope::Justified) if reason.is_empty() => {
            (Scope::NoEvidence, reason)
        }
        Some(scope) => (scope, reason),
    }
}

/// Texto normalizado para comparar causas: minusculas, sin puntuacion ni espacios extra.
fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Id estable por causa (hipotesis normalizada) y evidencia (ruta, lado, rango).
pub fn finding_id(f: &Finding) -> String {
    let mut evidence: Vec<String> = f
        .evidence
        .iter()
        .map(|e| format!("{}|{:?}|{}|{}", e.path, e.side, e.start_line, e.end_line))
        .collect();
    evidence.sort();
    let key = format!("{}\n{}", normalize(&f.hypothesis), evidence.join("\n"));
    let hash = reviewlens_diff::diff_hash(key.as_bytes());
    format!("h{}", &hash[..hash.len().min(12)])
}

/// Unifica hallazgos con la misma causa y evidencia en todo el analisis: queda el primero,
/// con la severidad mas alta. Devuelve cuantos se quitaron.
pub fn dedupe_findings(blocks: &mut [Block]) -> usize {
    let mut first: std::collections::HashMap<String, (usize, usize)> = Default::default();
    let mut removed = 0;
    for bi in 0..blocks.len() {
        let findings = std::mem::take(&mut blocks[bi].findings);
        let mut kept = Vec::new();
        for f in findings {
            match first.get(&f.id) {
                Some(&(b, i)) if !f.id.is_empty() => {
                    let target = if b == bi {
                        &mut kept[i]
                    } else {
                        &mut blocks[b].findings[i]
                    };
                    let target: &mut Finding = target;
                    if f.severity > target.severity {
                        target.severity = f.severity;
                    }
                    removed += 1;
                }
                _ => {
                    first.insert(f.id.clone(), (bi, kept.len()));
                    kept.push(f);
                }
            }
        }
        blocks[bi].findings = kept;
    }
    removed
}

/// El agente solo lee archivos: afirmar que corrio pruebas no tiene respaldo.
fn claims_execution(f: &Finding) -> bool {
    const CLAIMS: [&str; 10] = [
        "ejecute los",
        "ejecute las",
        "corri los",
        "corri las",
        "los tests pasan",
        "las pruebas pasan",
        "tests fallan al ejecutar",
        "al ejecutar los tests",
        "i ran the",
        "tests pass",
    ];
    let texts = [
        f.title.as_str(),
        f.hypothesis.as_str(),
        f.impact.as_str(),
        f.suggestion.as_str(),
    ]
    .into_iter()
    .chain(f.evidence.iter().map(|e| e.note.as_str()));
    texts
        .map(|t| normalize(&strip_accents(t)))
        .any(|t| CLAIMS.iter().any(|c| t.contains(c)))
}

fn strip_accents(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'á' | 'Á' => 'a',
            'é' | 'É' => 'e',
            'í' | 'Í' => 'i',
            'ó' | 'Ó' => 'o',
            'ú' | 'Ú' => 'u',
            _ => c,
        })
        .collect()
}

/// Errores del agente que no se resuelven reintentando ni degradando a "Sin clasificar".
fn is_fatal(error: &AppError) -> bool {
    matches!(
        error.code,
        ErrorCode::Cancelled
            | ErrorCode::NotAuthenticated
            | ErrorCode::ToolNotFound
            | ErrorCode::PolicyViolation
    )
}

fn cancelled() -> AppError {
    AppError::new(ErrorCode::Cancelled, "Analisis cancelado.")
}

/// Ejecuta el pipeline completo. No persiste: el llamador guarda el resultado.
pub async fn analyze<R: BatchRunner>(
    snapshot: &Snapshot,
    runner: &mut R,
    limits: BatchLimits,
    adapter: &str,
    cancel: &CancellationToken,
    progress: &mut (dyn FnMut(AnalysisProgress) + Send),
) -> Result<Analysis, AppError> {
    let fragments = inventory(snapshot);
    let groups = batches(&fragments, limits);
    let schema = output_schema();
    let mut blocks: Vec<Block> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    for (bi, group) in groups.iter().enumerate() {
        let members: Vec<&Fragment> = group.iter().map(|&i| &fragments[i]).collect();
        let allowed: HashSet<&str> = members.iter().map(|f| f.id.as_str()).collect();
        let prompt = build_prompt(snapshot, &members);
        let mut last_error = String::new();
        let mut accepted = None;
        for attempt in 1..=2u32 {
            if cancel.is_cancelled() {
                return Err(cancelled());
            }
            let partial = (attempt == 1 && !blocks.is_empty()).then(|| {
                assemble(
                    snapshot,
                    &fragments,
                    blocks.clone(),
                    Vec::new(),
                    adapter,
                    false,
                )
            });
            progress(AnalysisProgress {
                batch: bi as u32 + 1,
                batches: groups.len() as u32,
                attempt,
                partial,
                message: if attempt == 1 {
                    format!("Analizando lote {} de {}", bi + 1, groups.len())
                } else {
                    format!("Reintentando lote {}: {last_error}", bi + 1)
                },
            });
            let reply = tokio_util::future::FutureExt::with_cancellation_token(
                runner.run(prompt.clone(), schema.clone()),
                cancel,
            )
            .await
            .ok_or_else(cancelled)?;
            match reply {
                Ok(value) => match validate(&value, snapshot, &allowed) {
                    Ok(result) => {
                        accepted = Some(result);
                        break;
                    }
                    Err(e) => last_error = e,
                },
                Err(e) if is_fatal(&e) => return Err(e),
                Err(e) => last_error = e.message,
            }
        }
        match accepted {
            Some((batch_blocks, batch_warnings)) => {
                blocks.extend(batch_blocks);
                warnings.extend(batch_warnings);
            }
            None => warnings.push(format!(
                "El lote {} no se pudo clasificar ({last_error}); sus fragmentos quedan en \"{UNCLASSIFIED_TITLE}\".",
                bi + 1
            )),
        }
    }
    if cancel.is_cancelled() {
        return Err(cancelled());
    }

    Ok(assemble(
        snapshot, &fragments, blocks, warnings, adapter, true,
    ))
}

/// Arma el analisis a partir de los bloques validados. Con `complete`, lo que ningun bloque
/// cubre va a "Sin clasificar"; sin el, es un resultado parcial y eso sigue pendiente.
fn assemble(
    snapshot: &Snapshot,
    fragments: &[Fragment],
    mut blocks: Vec<Block>,
    mut warnings: Vec<String>,
    adapter: &str,
    complete: bool,
) -> Analysis {
    let merged = dedupe_findings(&mut blocks);
    if merged > 0 {
        warnings.push(format!(
            "{merged} hallazgo(s) repetido(s) con la misma causa y evidencia se unificaron."
        ));
    }

    let covered: HashSet<&str> = blocks
        .iter()
        .flat_map(|b| b.fragment_ids.iter().map(String::as_str))
        .collect();
    let missing: Vec<String> = fragments
        .iter()
        .filter(|f| !covered.contains(f.id.as_str()))
        .map(|f| f.id.clone())
        .collect();
    let unclassified_lines: u32 = if complete {
        fragments
            .iter()
            .filter(|f| missing.contains(&f.id))
            .map(Fragment::weight)
            .sum()
    } else {
        0
    };
    if complete && !missing.is_empty() {
        blocks.push(Block {
            id: String::new(),
            title: UNCLASSIFIED_TITLE.into(),
            intent: "Fragmentos que el agente no clasifico. Revisalos en el diff.".into(),
            category: Category::Other,
            risk: Risk::Unknown,
            risk_reasons: vec!["Sin analisis del agente.".into()],
            fragment_ids: missing,
            evidence: vec![],
            questions: vec![],
            findings: vec![],
            unclassified: true,
            scope: None,
            scope_reason: String::new(),
        });
    }
    for (i, block) in blocks.iter_mut().enumerate() {
        block.id = if block.unclassified {
            "unclassified".into()
        } else {
            format!("b{}", i + 1)
        };
        apply_rules(snapshot, fragments, block);
    }

    let total_lines: u32 = fragments.iter().map(Fragment::weight).sum();
    let covered_lines: u32 = blocks
        .iter()
        .flat_map(|b| b.fragment_ids.iter())
        .filter_map(|id| fragments.iter().find(|f| &f.id == id))
        .map(Fragment::weight)
        .sum();
    Analysis {
        snapshot_id: snapshot.id.clone(),
        adapter: adapter.into(),
        prompt_version: PROMPT_VERSION.into(),
        created_at: now_rfc3339(),
        fragments: fragments.to_vec(),
        blocks,
        coverage: Coverage {
            total_lines,
            covered_lines,
            unclassified_lines,
        },
        warnings,
    }
}

fn now_rfc3339() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}
