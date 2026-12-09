//! Borradores, estados de revision y publicacion en GitHub.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::Side;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum DraftStatus {
    /// Borrador editable; no entra en la revision final hasta aprobarlo.
    Pending,
    /// Aprobado para enviar: en cola para la revision final o el envio individual.
    Approved,
    /// Descartado por la persona; se conserva y puede restaurarse.
    Discarded,
    /// Su linea cambio o desaparecio tras un push; requiere reanclaje.
    Obsolete,
    /// Un envio individual no pudo confirmarse; se reconcilia antes de reenviar.
    Unconfirmed,
    Published,
}

/// Comentario en preparacion. Sin `path` es un comentario general (va al cuerpo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Draft {
    pub id: String,
    pub snapshot_id: String,
    pub path: Option<String>,
    pub side: Side,
    pub line: Option<u32>,
    pub start_line: Option<u32>,
    pub body: String,
    pub status: DraftStatus,
    /// Aumenta con cada edicion; protege contra sobrescrituras concurrentes.
    pub version: u32,
    pub created_at: String,
    pub updated_at: String,
    /// Enlace al comentario en GitHub cuando se publico de forma individual.
    #[serde(default)]
    pub remote_url: Option<String>,
    /// Borrador del snapshot anterior del que proviene tras un push.
    #[serde(default)]
    pub carried_from: Option<String>,
}

/// Vista previa exacta de un comentario individual.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CommentPreview {
    pub draft_id: String,
    pub repo: String,
    pub number: u32,
    pub head_sha: String,
    pub identity: String,
    pub payload: String,
    pub payload_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DraftInput {
    pub path: Option<String>,
    pub side: Side,
    pub line: Option<u32>,
    pub start_line: Option<u32>,
    pub body: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum ReviewEvent {
    Comment,
    Approve,
    RequestChanges,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum BlockState {
    Unreviewed,
    Reviewed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BlockReview {
    pub block_id: String,
    pub state: BlockState,
}

/// Lo que se publicara, exactamente. `payload_hash` es la confirmacion de un solo uso.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReviewPreview {
    pub snapshot_id: String,
    pub repo: String,
    pub number: u32,
    pub head_sha: String,
    pub identity: String,
    pub event: ReviewEvent,
    pub body: String,
    pub comments: Vec<Draft>,
    pub payload: String,
    pub payload_hash: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PublicationStatus {
    Pending,
    Published,
    Failed,
    /// Timeout sin confirmacion: el usuario debe revisar GitHub.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Publication {
    pub id: String,
    pub snapshot_id: String,
    pub payload_hash: String,
    pub event: ReviewEvent,
    pub status: PublicationStatus,
    #[ts(type = "number | null")]
    pub remote_id: Option<u64>,
    pub html_url: Option<String>,
    pub message: Option<String>,
    pub warnings: Vec<String>,
    pub created_at: String,
}

/// Revision existente en GitHub, para reconciliar timeouts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteReview {
    pub id: u64,
    pub user: String,
    pub commit_id: String,
    pub body: String,
    pub html_url: Option<String>,
}

/// Comentario de revision existente en GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemoteComment {
    #[ts(type = "number")]
    pub id: u64,
    #[ts(type = "number | null")]
    pub in_reply_to: Option<u64>,
    pub author: String,
    pub body: String,
    pub path: String,
    /// `None` cuando el comentario quedo obsoleto (su linea ya no esta en el diff).
    pub side: Option<Side>,
    pub line: Option<u32>,
    pub start_line: Option<u32>,
    pub created_at: String,
    pub html_url: Option<String>,
}

/// Hilo de conversacion: comentario raiz y sus respuestas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemoteThread {
    #[ts(type = "number")]
    pub root_id: u64,
    pub path: String,
    pub side: Option<Side>,
    pub line: Option<u32>,
    pub start_line: Option<u32>,
    /// La linea del hilo ya no existe en el diff actual.
    pub outdated: bool,
    pub comments: Vec<RemoteComment>,
    /// Id de nodo GraphQL. `None` si no se pudo leer el estado de resolucion.
    pub node_id: Option<String>,
    pub resolved: bool,
    pub resolved_by: Option<String>,
    /// La cuenta usada puede resolverlo o reabrirlo.
    pub can_resolve: bool,
    pub can_unresolve: bool,
}

/// Estado de resolucion de un hilo en GitHub, enlazado por su comentario raiz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ThreadState {
    pub node_id: String,
    #[ts(type = "number")]
    pub root_id: u64,
    pub resolved: bool,
    pub resolved_by: Option<String>,
    pub can_resolve: bool,
    pub can_unresolve: bool,
}

/// Hilos del PR. `warning` explica por que falta el estado de resolucion, si falta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ThreadList {
    pub threads: Vec<RemoteThread>,
    pub warning: Option<String>,
}

/// Enlaza estados por raiz y ordena: no resueltos vigentes, no resueltos obsoletos, resueltos.
pub fn apply_thread_states(
    mut threads: Vec<RemoteThread>,
    states: &[ThreadState],
) -> Vec<RemoteThread> {
    for thread in &mut threads {
        if let Some(st) = states.iter().find(|s| s.root_id == thread.root_id) {
            thread.node_id = Some(st.node_id.clone());
            thread.resolved = st.resolved;
            thread.resolved_by = st.resolved_by.clone();
            thread.can_resolve = st.can_resolve;
            thread.can_unresolve = st.can_unresolve;
        }
    }
    sort_threads(&mut threads);
    threads
}

fn sort_threads(threads: &mut [RemoteThread]) {
    threads.sort_by(|a, b| {
        a.resolved
            .cmp(&b.resolved)
            .then_with(|| a.outdated.cmp(&b.outdated))
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.root_id.cmp(&b.root_id))
    });
}

/// Agrupa comentarios en hilos: cada respuesta con su raiz, por fecha. Hilos vigentes por
/// ruta y linea; obsoletos al final.
pub fn group_threads(comments: Vec<RemoteComment>) -> Vec<RemoteThread> {
    let ids: std::collections::HashSet<u64> = comments.iter().map(|c| c.id).collect();
    let mut threads: Vec<RemoteThread> = Vec::new();
    let (roots, replies): (Vec<_>, Vec<_>) = comments
        .into_iter()
        .partition(|c| c.in_reply_to.is_none_or(|r| !ids.contains(&r)));
    for root in roots {
        threads.push(RemoteThread {
            root_id: root.id,
            path: root.path.clone(),
            side: root.side,
            line: root.line,
            start_line: root.start_line,
            outdated: root.line.is_none(),
            comments: vec![root],
            node_id: None,
            resolved: false,
            resolved_by: None,
            can_resolve: false,
            can_unresolve: false,
        });
    }
    for reply in replies {
        let root = reply.in_reply_to.unwrap_or_default();
        if let Some(thread) = threads.iter_mut().find(|t| t.root_id == root) {
            thread.comments.push(reply);
        }
    }
    for thread in &mut threads {
        thread
            .comments
            .sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
    }
    sort_threads(&mut threads);
    threads
}
