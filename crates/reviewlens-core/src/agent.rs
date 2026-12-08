use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::AppError;

/// Evento de una ejecucion del agente. Toda ejecucion termina con exactamente un evento
/// terminal (`completed`, `error` o `cancelled`) y es el ultimo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase")]
#[ts(export)]
pub enum AgentEvent {
    Started {
        id: String,
    },
    TextDelta {
        text: String,
    },
    /// Uso de una herramienta de lectura, o un permiso denegado por la politica.
    ToolStatus {
        tool: String,
        detail: Option<String>,
        denied: bool,
    },
    Completed {
        text: String,
        #[ts(type = "unknown")]
        structured: Option<serde_json::Value>,
    },
    Error {
        error: AppError,
    },
    Cancelled,
}

impl AgentEvent {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Completed { .. } | Self::Error { .. } | Self::Cancelled
        )
    }
}
