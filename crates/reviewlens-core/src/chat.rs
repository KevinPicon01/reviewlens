//! Contrato del chat contextual.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::Side;
use crate::error::AppError;

/// Rango elegido por el usuario en el diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Selection {
    pub path: String,
    pub side: Side,
    pub start_line: u32,
    pub end_line: u32,
}

/// Cita del agente a lineas de un archivo. Solo `valid` se muestra como enlace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Reference {
    /// Texto exacto de la cita en la respuesta, para reemplazarlo en la UI.
    pub raw: String,
    pub path: String,
    pub side: Side,
    pub start_line: u32,
    pub end_line: u32,
    /// SHA del lado citado, si se conoce.
    pub sha: Option<String>,
    pub valid: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum MessageStatus {
    Complete,
    Cancelled,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChatMessage {
    pub id: String,
    pub role: Role,
    pub content: String,
    pub selection: Option<Selection>,
    pub references: Vec<Reference>,
    pub status: MessageStatus,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChatSession {
    pub id: String,
    pub snapshot_id: String,
    /// None = conversacion global del PR.
    pub block_id: Option<String>,
    pub messages: Vec<ChatMessage>,
}

/// Eventos de una respuesta en curso, por Channel de Tauri.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ChatEvent {
    /// Mensaje del usuario ya guardado.
    Accepted {
        message: ChatMessage,
    },
    TextDelta {
        text: String,
    },
    ToolStatus {
        tool: String,
        detail: Option<String>,
    },
    /// Respuesta final guardada, con referencias validadas.
    Done {
        message: ChatMessage,
    },
    Failed {
        error: AppError,
        message: Option<ChatMessage>,
    },
}

/// Turno de la conversacion de ayuda para configurar un agente. No se guarda.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SetupTurn {
    pub role: Role,
    pub content: String,
}
