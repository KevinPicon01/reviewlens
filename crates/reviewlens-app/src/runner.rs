//! Adaptador del agente local al contrato de lotes del analisis y al chat.

use std::path::PathBuf;
use std::time::Duration;

use reviewlens_agents::claude_code::RunRequest;
use reviewlens_agents::local::LocalAgent;
use reviewlens_analysis::BatchRunner;
use reviewlens_core::{AgentEvent, AnalysisActivity, AppError, ErrorCode};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

/// Tope por lote de analisis (seccion 06: 10 minutos).
pub const ANALYSIS_TIMEOUT: Duration = Duration::from_secs(600);

type ActivitySink = Box<dyn FnMut(AnalysisActivity) + Send>;

pub struct ClaudeRunner {
    agent: LocalAgent,
    workdir: PathBuf,
    cancel: CancellationToken,
    activity: Option<ActivitySink>,
}

impl ClaudeRunner {
    pub fn new(agent: impl Into<LocalAgent>, workdir: PathBuf, cancel: CancellationToken) -> Self {
        Self {
            agent: agent.into(),
            workdir,
            cancel,
            activity: None,
        }
    }

    /// Recibe cada herramienta que el agente usa, para mostrar actividad mientras analiza.
    pub fn with_activity(mut self, sink: impl FnMut(AnalysisActivity) + Send + 'static) -> Self {
        self.activity = Some(Box::new(sink));
        self
    }
}

impl BatchRunner for ClaudeRunner {
    fn adapter(&self) -> &str {
        self.agent.adapter()
    }

    async fn run(&mut self, prompt: String, schema: String) -> Result<Value, AppError> {
        let req = RunRequest {
            prompt,
            workdir: self.workdir.clone(),
            timeout: ANALYSIS_TIMEOUT,
            json_schema: Some(schema),
        };
        let mut terminal: Option<AgentEvent> = None;
        let activity = &mut self.activity;
        self.agent
            .run(req, self.cancel.clone(), &mut |event| {
                if let AgentEvent::ToolStatus {
                    tool,
                    detail,
                    denied,
                } = &event
                    && let Some(sink) = activity.as_mut()
                {
                    sink(AnalysisActivity {
                        tool: tool.clone(),
                        detail: detail.clone(),
                        denied: *denied,
                    });
                }
                if event.is_terminal() {
                    terminal = Some(event);
                }
            })
            .await;
        match terminal {
            Some(AgentEvent::Completed {
                structured: Some(value),
                ..
            }) => Ok(value),
            Some(AgentEvent::Completed { text, .. }) => parse_json_text(&text).ok_or_else(|| {
                AppError::new(
                    ErrorCode::ParseError,
                    "El agente no devolvio el JSON pedido.",
                )
            }),
            Some(AgentEvent::Error { error }) => Err(error),
            Some(AgentEvent::Cancelled) => {
                Err(AppError::new(ErrorCode::Cancelled, "Analisis cancelado."))
            }
            _ => Err(AppError::new(
                ErrorCode::Internal,
                "El agente termino sin resultado.",
            )),
        }
    }
}

/// Acepta JSON puro o dentro de un bloque ``` como respaldo de `structured_output`.
fn parse_json_text(text: &str) -> Option<Value> {
    let trimmed = text.trim();
    let inner = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|rest| rest.strip_suffix("```"))
        .unwrap_or(trimmed);
    serde_json::from_str::<Value>(inner.trim())
        .ok()
        .filter(Value::is_object)
}

/// Tope por respuesta de chat (seccion 06: 120 s).
pub const CHAT_TIMEOUT: Duration = Duration::from_secs(120);

/// Adaptador del agente local al chat: reenvia texto parcial y uso de herramientas.
pub struct ClaudeChatRunner {
    agent: LocalAgent,
    workdir: PathBuf,
    cancel: CancellationToken,
}

impl ClaudeChatRunner {
    pub fn new(agent: impl Into<LocalAgent>, workdir: PathBuf, cancel: CancellationToken) -> Self {
        Self {
            agent: agent.into(),
            workdir,
            cancel,
        }
    }
}

impl reviewlens_analysis::chat::ChatRunner for ClaudeChatRunner {
    async fn run(
        &mut self,
        prompt: String,
        on_delta: &mut (dyn FnMut(String) + Send),
        on_tool: &mut (dyn FnMut(String, Option<String>) + Send),
    ) -> Result<String, AppError> {
        let req = RunRequest {
            prompt,
            workdir: self.workdir.clone(),
            timeout: CHAT_TIMEOUT,
            json_schema: None,
        };
        let mut terminal: Option<AgentEvent> = None;
        self.agent
            .run(req, self.cancel.clone(), &mut |event| match event {
                AgentEvent::TextDelta { text } => on_delta(text),
                AgentEvent::ToolStatus { tool, detail, .. } => on_tool(tool, detail),
                other if other.is_terminal() => terminal = Some(other),
                _ => {}
            })
            .await;
        match terminal {
            Some(AgentEvent::Completed { text, .. }) => Ok(text),
            Some(AgentEvent::Error { error }) => Err(error),
            Some(AgentEvent::Cancelled) => {
                Err(AppError::new(ErrorCode::Cancelled, "Respuesta cancelada."))
            }
            _ => Err(AppError::new(
                ErrorCode::Internal,
                "El agente termino sin resultado.",
            )),
        }
    }
}
