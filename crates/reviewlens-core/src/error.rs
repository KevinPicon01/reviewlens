use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum ErrorCode {
    InvalidInput,
    ToolNotFound,
    NotAuthenticated,
    NotFound,
    Timeout,
    Cancelled,
    /// El recurso cambio desde que se leyo (version vieja).
    Conflict,
    OutputTooLarge,
    ExternalCommandFailed,
    ParseError,
    /// El agente intento operar fuera de la politica de solo lectura.
    PolicyViolation,
    Internal,
}

/// Error serializable hacia la UI. `message` es accionable y no incluye secretos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
#[error("{code:?}: {message}")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        let retryable = matches!(code, ErrorCode::Timeout | ErrorCode::ExternalCommandFailed);
        Self {
            code,
            message: message.into(),
            retryable,
        }
    }
}
