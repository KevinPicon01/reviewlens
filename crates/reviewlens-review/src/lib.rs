//! Reglas puras de revision: anclajes contra el diff oficial y payload exacto de GitHub.

use reviewlens_core::{Draft, LineKind, ReviewEvent, Side, Snapshot};
use serde_json::{Map, Value, json};

pub const MAX_COMMENT_CHARS: usize = 65_000;

/// JSON exacto a enviar, su hash (confirmacion) y el cuerpo final.
pub struct Payload {
    pub json: String,
    pub hash: String,
    pub body: String,
}

/// Indice del hunk que contiene `line` en `side`, si la linea es comentable ahi.
fn hunk_of(snapshot: &Snapshot, path: &str, side: Side, line: u32) -> Option<usize> {
    let file = snapshot.files.iter().find(|f| match side {
        Side::Right => f.new_path.as_deref() == Some(path),
        Side::Left => f.old_path.as_deref() == Some(path),
    })?;
    file.hunks.iter().position(|h| {
        h.lines.iter().any(|l| match side {
            Side::Right => l.kind != LineKind::Delete && l.new_line == Some(line),
            Side::Left => l.kind != LineKind::Add && l.old_line == Some(line),
        })
    })
}

/// GitHub solo acepta comentarios en lineas del diff; un rango debe caer en un mismo hunk.
pub fn validate_anchor(
    snapshot: &Snapshot,
    path: &str,
    side: Side,
    line: u32,
    start_line: Option<u32>,
) -> Result<(), String> {
    let Some(hunk) = hunk_of(snapshot, path, side, line) else {
        return Err(format!(
            "La linea {line} de {path} no esta en el diff del PR."
        ));
    };
    if let Some(start) = start_line {
        if start >= line {
            return Err("El inicio del rango debe ser anterior a su fin.".into());
        }
        if hunk_of(snapshot, path, side, start) != Some(hunk) {
            return Err("El rango debe quedar dentro de un mismo bloque del diff.".into());
        }
    }
    Ok(())
}

fn side_str(side: Side) -> &'static str {
    match side {
        Side::Left => "LEFT",
        Side::Right => "RIGHT",
    }
}

/// Arma el payload de `POST /repos/{o}/{r}/pulls/{n}/reviews` y valida cada borrador.
pub fn build_payload(
    snapshot: &Snapshot,
    event: ReviewEvent,
    body: &str,
    drafts: &[Draft],
) -> Result<Payload, String> {
    let mut parts: Vec<String> = Vec::new();
    if !body.trim().is_empty() {
        parts.push(body.trim().to_string());
    }
    let mut comments = Vec::new();
    for d in drafts {
        let text = d.body.trim();
        if text.is_empty() {
            return Err("Hay un borrador vacio.".into());
        }
        if text.chars().count() > MAX_COMMENT_CHARS {
            return Err("Un borrador supera el largo maximo de GitHub.".into());
        }
        match (&d.path, d.line) {
            (Some(path), Some(line)) => {
                validate_anchor(snapshot, path, d.side, line, d.start_line)?;
                let mut c = Map::new();
                c.insert("path".into(), json!(path));
                c.insert("line".into(), json!(line));
                c.insert("side".into(), json!(side_str(d.side)));
                if let Some(start) = d.start_line {
                    c.insert("start_line".into(), json!(start));
                    c.insert("start_side".into(), json!(side_str(d.side)));
                }
                c.insert("body".into(), json!(text));
                comments.push(Value::Object(c));
            }
            (None, None) => parts.push(text.to_string()),
            _ => return Err("Borrador con anclaje incompleto.".into()),
        }
    }
    let body = parts.join("\n\n");
    match event {
        ReviewEvent::RequestChanges if body.is_empty() => {
            return Err("Solicitar cambios requiere un mensaje.".into());
        }
        ReviewEvent::Comment if body.is_empty() && comments.is_empty() => {
            return Err("Un comentario necesita mensaje o comentarios en lineas.".into());
        }
        _ => {}
    }
    let event_str = match event {
        ReviewEvent::Comment => "COMMENT",
        ReviewEvent::Approve => "APPROVE",
        ReviewEvent::RequestChanges => "REQUEST_CHANGES",
    };
    let payload = json!({
        "commit_id": snapshot.meta.head_sha,
        "body": body,
        "event": event_str,
        "comments": comments,
    });
    let json = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
    let hash = reviewlens_diff::diff_hash(json.as_bytes());
    Ok(Payload { json, hash, body })
}

/// Payload de `POST /repos/{o}/{r}/pulls/{n}/comments` para un comentario individual.
pub fn build_comment_payload(snapshot: &Snapshot, draft: &Draft) -> Result<Payload, String> {
    let text = draft.body.trim();
    if text.is_empty() {
        return Err("El borrador esta vacio.".into());
    }
    if text.chars().count() > MAX_COMMENT_CHARS {
        return Err("El borrador supera el largo maximo de GitHub.".into());
    }
    let (Some(path), Some(line)) = (&draft.path, draft.line) else {
        return Err("Solo los comentarios anclados a una linea se publican por separado.".into());
    };
    validate_anchor(snapshot, path, draft.side, line, draft.start_line)?;
    let mut c = Map::new();
    c.insert("body".into(), json!(text));
    c.insert("commit_id".into(), json!(snapshot.meta.head_sha));
    c.insert("path".into(), json!(path));
    c.insert("line".into(), json!(line));
    c.insert("side".into(), json!(side_str(draft.side)));
    if let Some(start) = draft.start_line {
        c.insert("start_line".into(), json!(start));
        c.insert("start_side".into(), json!(side_str(draft.side)));
    }
    let json = serde_json::to_string(&Value::Object(c)).map_err(|e| e.to_string())?;
    let hash = reviewlens_diff::diff_hash(json.as_bytes());
    Ok(Payload {
        json,
        hash,
        body: text.to_string(),
    })
}

/// Contenido de las lineas ancladas en `side`, si el anclaje es valido en el diff.
pub fn anchor_text(
    snapshot: &Snapshot,
    path: &str,
    side: Side,
    line: u32,
    start_line: Option<u32>,
) -> Option<Vec<String>> {
    validate_anchor(snapshot, path, side, line, start_line).ok()?;
    let file = snapshot.files.iter().find(|f| match side {
        Side::Right => f.new_path.as_deref() == Some(path),
        Side::Left => f.old_path.as_deref() == Some(path),
    })?;
    let from = start_line.unwrap_or(line);
    Some(
        file.hunks
            .iter()
            .flat_map(|h| &h.lines)
            .filter_map(|l| match side {
                Side::Right if l.kind != LineKind::Delete => l.new_line.map(|n| (n, l)),
                Side::Left if l.kind != LineKind::Add => l.old_line.map(|n| (n, l)),
                _ => None,
            })
            .filter(|(n, _)| (from..=line).contains(n))
            .map(|(_, l)| l.content.clone())
            .collect(),
    )
}
