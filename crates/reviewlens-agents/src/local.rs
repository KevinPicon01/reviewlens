//! Agente local elegido por el usuario, detras de una interfaz comun.

use reviewlens_core::{AgentEvent, AgentKind, AppError, ErrorCode};
use tokio_util::sync::CancellationToken;

use crate::claude_code::{ClaudeCode, RunRequest};
use crate::codex::Codex;

#[derive(Debug, Clone)]
pub enum LocalAgent {
    Claude(ClaudeCode),
    Codex(Codex),
}

impl LocalAgent {
    /// Ubica la CLI del agente. Falla si no esta instalada o si no tiene adaptador.
    pub fn locate(kind: AgentKind) -> Result<Self, AppError> {
        match kind {
            AgentKind::ClaudeCode => ClaudeCode::locate()
                .map(Self::Claude)
                .ok_or_else(|| AppError::new(ErrorCode::ToolNotFound, ClaudeCode::install_hint())),
            AgentKind::Codex => Codex::locate()
                .map(Self::Codex)
                .ok_or_else(|| AppError::new(ErrorCode::ToolNotFound, Codex::install_hint())),
            AgentKind::Copilot => Err(AppError::new(
                ErrorCode::InvalidInput,
                "GitHub Copilot CLI todavia no es compatible con ReviewLens.",
            )),
        }
    }

    pub fn adapter(&self) -> &'static str {
        match self {
            Self::Claude(_) => "claude-code",
            Self::Codex(_) => "codex",
        }
    }

    pub async fn run(
        &self,
        req: RunRequest,
        cancel: CancellationToken,
        sink: &mut (dyn FnMut(AgentEvent) + Send),
    ) {
        match self {
            Self::Claude(agent) => agent.run(req, cancel, sink).await,
            Self::Codex(agent) => agent.run(req, cancel, sink).await,
        }
    }
}

impl From<ClaudeCode> for LocalAgent {
    fn from(agent: ClaudeCode) -> Self {
        Self::Claude(agent)
    }
}
