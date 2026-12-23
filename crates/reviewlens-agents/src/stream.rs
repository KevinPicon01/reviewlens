//! Interpretacion del formato `stream-json` de Claude Code.
//!
//! Cada linea es un objeto JSON. Las lineas que no son JSON o de tipos desconocidos se
//! ignoran: la CLI puede agregar eventos nuevos entre versiones.

use reviewlens_core::{AgentEvent, AppError, ErrorCode};
use serde_json::Value;

pub const AUTH_MESSAGE: &str =
    "Claude Code no tiene una sesion valida. Ejecuta `claude` en la terminal y luego /login.";

/// Herramienta que la CLI entrega por su cuenta, aunque no este en `--tools`. Solo permite al
/// modelo terminar la conversacion: no lee, no escribe ni usa la red.
const BUILTIN_HARMLESS: &str = "EndConversation";

/// Convierte una linea en cero o mas eventos. Si alguno es terminal, la ejecucion acaba.
pub fn parse_line(line: &str, allowed_tools: &[&str]) -> Vec<AgentEvent> {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return Vec::new();
    };
    match value["type"].as_str() {
        Some("system") if value["subtype"] == "init" => check_init(&value, allowed_tools),
        Some("stream_event") => text_delta(&value).into_iter().collect(),
        Some("assistant") => tool_uses(&value),
        Some("result") => result(&value),
        _ => Vec::new(),
    }
}

/// El evento init informa las herramientas efectivas. Si la CLI ignora `--tools` (por
/// ejemplo, en otra version), la ejecucion se detiene antes de que el modelo actue.
fn check_init(value: &Value, allowed_tools: &[&str]) -> Vec<AgentEvent> {
    let tools: Vec<&str> = value["tools"]
        .as_array()
        .map(|tools| tools.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let extra: Vec<&str> = tools
        .into_iter()
        .filter(|t| *t != BUILTIN_HARMLESS && !allowed_tools.contains(t))
        .collect();
    if extra.is_empty() {
        return Vec::new();
    }
    vec![AgentEvent::Error {
        error: AppError::new(
            ErrorCode::PolicyViolation,
            format!(
                "El agente inicio con herramientas no permitidas ({}). Se detuvo la ejecucion.",
                extra.join(", ")
            ),
        ),
    }]
}

fn text_delta(value: &Value) -> Option<AgentEvent> {
    let event = &value["event"];
    if event["type"] != "content_block_delta" || event["delta"]["type"] != "text_delta" {
        return None;
    }
    let text = event["delta"]["text"].as_str()?;
    Some(AgentEvent::TextDelta {
        text: text.to_string(),
    })
}

fn tool_uses(value: &Value) -> Vec<AgentEvent> {
    let Some(content) = value["message"]["content"].as_array() else {
        return Vec::new();
    };
    content
        .iter()
        .filter(|item| item["type"] == "tool_use")
        .filter_map(|item| {
            Some(AgentEvent::ToolStatus {
                tool: item["name"].as_str()?.to_string(),
                detail: input_summary(&item["input"]),
                denied: false,
            })
        })
        .collect()
}

fn result(value: &Value) -> Vec<AgentEvent> {
    let mut events: Vec<AgentEvent> = value["permission_denials"]
        .as_array()
        .map(|denials| {
            denials
                .iter()
                .filter_map(|d| {
                    Some(AgentEvent::ToolStatus {
                        tool: d["tool_name"].as_str()?.to_string(),
                        detail: input_summary(&d["tool_input"]),
                        denied: true,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let text = value["result"].as_str().unwrap_or_default();
    let failed = value["is_error"].as_bool().unwrap_or(false)
        || value["subtype"]
            .as_str()
            .is_some_and(|s| s.starts_with("error"));

    events.push(if failed {
        AgentEvent::Error {
            error: classify_error(text),
        }
    } else {
        let structured = match &value["structured_output"] {
            Value::Null => None,
            other => Some(other.clone()),
        };
        AgentEvent::Completed {
            text: text.to_string(),
            structured,
        }
    });
    events
}

fn classify_error(text: &str) -> AppError {
    let lower = text.to_lowercase();
    if lower.contains("authenticate")
        || lower.contains("oauth")
        || lower.contains("/login")
        || lower.contains("invalid api key")
    {
        return AppError::new(ErrorCode::NotAuthenticated, AUTH_MESSAGE);
    }
    let detail: String = text.chars().take(300).collect();
    AppError::new(
        ErrorCode::ExternalCommandFailed,
        format!("El agente reporto un error: {detail}"),
    )
}

/// Resumen corto de la entrada de una herramienta: la ruta o el patron consultado.
fn input_summary(input: &Value) -> Option<String> {
    ["file_path", "path", "pattern"]
        .iter()
        .find_map(|key| input[key].as_str())
        .map(|s| s.chars().take(200).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALLOWED: &[&str] = &["Read", "Grep", "Glob"];

    #[test]
    fn ignores_non_json_and_unknown_types() {
        assert!(parse_line("no json", ALLOWED).is_empty());
        assert!(parse_line(r#"{"type":"nuevo"}"#, ALLOWED).is_empty());
        assert!(parse_line(r#"{"type":"user","message":{}}"#, ALLOWED).is_empty());
    }

    #[test]
    fn error_subtype_without_is_error_is_still_error() {
        let events = parse_line(
            r#"{"type":"result","subtype":"error_max_turns","result":""}"#,
            ALLOWED,
        );
        assert!(matches!(events.last(), Some(AgentEvent::Error { .. })));
    }

    #[test]
    fn init_with_subset_of_allowed_tools_is_fine() {
        assert!(
            parse_line(
                r#"{"type":"system","subtype":"init","tools":["Read"]}"#,
                ALLOWED
            )
            .is_empty()
        );
    }
}
