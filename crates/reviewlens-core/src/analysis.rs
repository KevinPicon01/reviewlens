//! Contrato del analisis semantico: fragmentos del diff agrupados en bloques revisables.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::Side;

/// Unidad minima de cobertura: un hunk, o un archivo sin hunks (binario, renombre, modo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Fragment {
    /// `f{archivo}h{hunk}` o `f{archivo}m`.
    pub id: String,
    pub file_index: u32,
    /// None para fragmentos meta.
    pub hunk_index: Option<u32>,
    pub path: String,
    pub additions: u32,
    pub deletions: u32,
}

impl Fragment {
    /// Lineas modificadas que cuenta para la cobertura (al menos 1 en fragmentos meta).
    pub fn weight(&self) -> u32 {
        (self.additions + self.deletions).max(1)
    }
}

/// Nivel de riesgo. El orden permite elevar con `max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Risk {
    Unknown,
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Category {
    Feature,
    Fix,
    Refactor,
    Tests,
    Config,
    Docs,
    Dependencies,
    Migration,
    Security,
    Style,
    Other,
}

/// Naturaleza de una afirmacion: lo visto en el codigo, lo deducido o lo supuesto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum EvidenceKind {
    Observation,
    Inference,
    Hypothesis,
}

/// Referencia navegable a lineas de un archivo del PR.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Evidence {
    pub path: String,
    pub side: Side,
    pub start_line: u32,
    pub end_line: u32,
    pub kind: EvidenceKind,
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Severity {
    Info,
    Minor,
    Major,
    Critical,
}

/// Confianza cualitativa del agente; no es una probabilidad calibrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Finding {
    /// Estable para la misma causa y evidencia; permite guardar su estado humano.
    #[serde(default)]
    pub id: String,
    pub severity: Severity,
    /// El problema en una frase. Vacio en analisis anteriores a analysis-v3.
    #[serde(default)]
    pub title: String,
    /// Explicacion del problema con un escenario concreto.
    pub hypothesis: String,
    pub impact: String,
    /// Que cambiar para resolverlo y que test agregar. Vacio en analisis anteriores.
    #[serde(default)]
    pub suggestion: String,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    pub confidence: Confidence,
    /// Siempre "unverified" hasta que el humano lo confirme.
    #[serde(default = "unverified")]
    pub verification: String,
}

fn unverified() -> String {
    "unverified".into()
}

/// Grupo de fragmentos con una intencion comun, la unidad de revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Block {
    pub id: String,
    pub title: String,
    pub intent: String,
    pub category: Category,
    pub risk: Risk,
    pub risk_reasons: Vec<String>,
    pub fragment_ids: Vec<String>,
    pub evidence: Vec<Evidence>,
    pub questions: Vec<String>,
    pub findings: Vec<Finding>,
    /// Bloque de respaldo con los fragmentos que el agente no clasifico.
    pub unclassified: bool,
    /// Alcance respecto al requerimiento descrito en el PR. `None` en analisis antiguos y
    /// en "Sin clasificar".
    #[serde(default)]
    pub scope: Option<Scope>,
    #[serde(default)]
    pub scope_reason: String,
}

/// Alcance de un bloque frente a lo que pide el PR. No se infieren requisitos ausentes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Scope {
    Necessary,
    Justified,
    Doubtful,
    NoEvidence,
}

/// Estado que la persona da a un hallazgo. El agente nunca lo cambia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FindingState {
    Hypothesis,
    StaticallyVerified,
    Reproduced,
    Discarded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FindingReview {
    pub finding_id: String,
    pub state: FindingState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Coverage {
    pub total_lines: u32,
    pub covered_lines: u32,
    pub unclassified_lines: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Analysis {
    pub snapshot_id: String,
    pub adapter: String,
    pub prompt_version: String,
    pub created_at: String,
    pub fragments: Vec<Fragment>,
    pub blocks: Vec<Block>,
    pub coverage: Coverage,
    pub warnings: Vec<String>,
}

/// Progreso de un analisis en curso, emitido por lote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AnalysisProgress {
    pub batch: u32,
    pub batches: u32,
    pub attempt: u32,
    pub message: String,
    /// Bloques de los lotes ya terminados, al empezar el siguiente. No incluye "Sin
    /// clasificar": lo que falta todavia se esta analizando.
    pub partial: Option<Analysis>,
}

/// Herramienta que el agente usa durante el analisis (leer, buscar), para mostrar actividad.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AnalysisActivity {
    pub tool: String,
    pub detail: Option<String>,
    /// La politica de solo lectura la rechazo.
    pub denied: bool,
}

/// Imagen de la descripcion del PR, lista para mostrar o con el motivo por el que no se pudo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrImage {
    /// URL tal como aparece en la descripcion.
    pub src: String,
    pub data_url: Option<String>,
    pub error: Option<String>,
}
