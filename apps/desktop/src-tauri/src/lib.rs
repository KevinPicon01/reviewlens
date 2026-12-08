//! Composicion e IPC de Tauri. La logica vive en los crates de `crates/`; aqui solo se
//! exponen comandos tipados al WebView. La UI nunca ejecuta procesos ni ve credenciales.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use reviewlens_agents::claude_code::ClaudeCode;
use reviewlens_app::{App, ClaudeChatRunner, ClaudeRunner};
use reviewlens_core::{
    Analysis, AnalysisProgress, AppError, ChatEvent, ChatMessage, ChatSession, CodeContext,
    ErrorCode, HealthReport, Selection, Side, Snapshot, SnapshotSummary, ToolStatus,
    WorkspaceStatus,
};
use reviewlens_github::{Gh, parse_pr_url, tools};
use reviewlens_storage::Store;
use tauri::ipc::Channel;
use tauri::{Manager, State};
use tokio_util::sync::CancellationToken;

/// Analisis en curso por snapshot, para poder cancelarlos.
#[derive(Default)]
struct Runs(Mutex<HashMap<String, CancellationToken>>);

const GIT_HINT: &str = "Instala Git (xcode-select --install o brew install git).";

/// Verifica las herramientas externas que necesita la app.
#[tauri::command]
async fn get_health() -> HealthReport {
    let (git, gh, (agent, agent_logged_in)) = tokio::join!(
        tools::probe("git", &["--version"], GIT_HINT),
        tools::probe("gh", &["--version"], Gh::install_hint()),
        probe_agent(),
    );
    let gh_account = match Gh::locate() {
        Ok(client) => client
            .active_account()
            .await
            .ok()
            .filter(|login| !login.is_empty()),
        Err(_) => None,
    };
    HealthReport {
        git,
        gh,
        gh_account,
        agent,
        agent_logged_in,
    }
}

/// Estado del agente, incluida su sesion (`claude auth status`), sin llamar al modelo.
async fn probe_agent() -> (ToolStatus, Option<bool>) {
    let Some(agent) = ClaudeCode::locate() else {
        let status = ToolStatus {
            name: "claude".into(),
            found: false,
            path: None,
            version: None,
            detail: Some(ClaudeCode::install_hint().into()),
        };
        return (status, None);
    };
    let probe = agent.probe().await;
    let status = ToolStatus {
        name: "claude".into(),
        found: probe.found,
        path: probe.path,
        version: probe.version,
        detail: probe.detail,
    };
    (status, probe.logged_in)
}

/// Importa un PR por URL, lo guarda como snapshot y lo devuelve.
#[tauri::command]
async fn import_pr(app: State<'_, App>, url: String) -> Result<Snapshot, AppError> {
    let pr = parse_pr_url(&url)?;
    let snapshot = Gh::locate()?.import(&pr).await?;
    app.register_snapshot(snapshot).await
}

#[tauri::command]
async fn list_recent(app: State<'_, App>) -> Result<Vec<SnapshotSummary>, AppError> {
    app.store().list_recent(50).await
}

#[tauri::command]
async fn open_snapshot(app: State<'_, App>, id: String) -> Result<Snapshot, AppError> {
    app.snapshot(&id).await
}

#[tauri::command]
async fn workspace_status(app: State<'_, App>, id: String) -> Result<WorkspaceStatus, AppError> {
    app.workspace_status(&id).await
}

#[tauri::command]
async fn link_repo(
    app: State<'_, App>,
    owner: String,
    repo: String,
    path: String,
) -> Result<String, AppError> {
    app.link_repo(&owner, &repo, &PathBuf::from(path)).await
}

#[tauri::command]
async fn fetch_objects(app: State<'_, App>, id: String) -> Result<Snapshot, AppError> {
    app.fetch_objects(&id).await
}

#[tauri::command]
async fn get_code_context(
    app: State<'_, App>,
    id: String,
    file_index: u32,
    side: Side,
    start: u32,
    end: u32,
) -> Result<CodeContext, AppError> {
    app.code_context(&id, file_index, side, start, end).await
}

/// Analiza el snapshot con el agente local y guarda el resultado.
#[tauri::command]
async fn analyze_snapshot(
    app: State<'_, App>,
    runs: State<'_, Runs>,
    id: String,
    on_progress: Channel<AnalysisProgress>,
) -> Result<Analysis, AppError> {
    let agent = ClaudeCode::locate()
        .ok_or_else(|| AppError::new(ErrorCode::ToolNotFound, ClaudeCode::install_hint()))?;
    let cancel = CancellationToken::new();
    {
        let mut map = runs
            .0
            .lock()
            .map_err(|_| internal("Estado de analisis inconsistente."))?;
        if map.contains_key(&id) {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                "Ya hay un analisis en curso para este PR.",
            ));
        }
        map.insert(id.clone(), cancel.clone());
    }
    let result = async {
        let snapshot = app.snapshot(&id).await?;
        let view = app.prepare_agent_view(&snapshot).await?;
        let mut runner = ClaudeRunner::new(agent, view.path, cancel.clone());
        app.analyze(&id, &mut runner, view.warnings, &cancel, &mut |p| {
            let _ = on_progress.send(p);
        })
        .await
    }
    .await;
    if let Ok(mut map) = runs.0.lock() {
        map.remove(&id);
    }
    result
}

#[tauri::command]
fn cancel_analysis(runs: State<'_, Runs>, id: String) {
    if let Ok(map) = runs.0.lock()
        && let Some(token) = map.get(&id)
    {
        token.cancel();
    }
}

#[tauri::command]
async fn get_analysis(app: State<'_, App>, id: String) -> Result<Option<Analysis>, AppError> {
    app.analysis(&id).await
}

#[tauri::command]
async fn open_session(
    app: State<'_, App>,
    snapshot_id: String,
    block_id: Option<String>,
) -> Result<ChatSession, AppError> {
    app.open_session(&snapshot_id, block_id.as_deref()).await
}

#[tauri::command]
async fn delete_session(app: State<'_, App>, session_id: String) -> Result<(), AppError> {
    app.delete_session(&session_id).await
}

/// Envia una pregunta al agente; la respuesta llega por `on_event` y se guarda.
#[tauri::command]
async fn send_message(
    app: State<'_, App>,
    runs: State<'_, Runs>,
    session_id: String,
    question: String,
    selection: Option<Selection>,
    on_event: Channel<ChatEvent>,
) -> Result<ChatMessage, AppError> {
    let agent = ClaudeCode::locate()
        .ok_or_else(|| AppError::new(ErrorCode::ToolNotFound, ClaudeCode::install_hint()))?;
    let key = format!("chat:{session_id}");
    let cancel = CancellationToken::new();
    {
        let mut map = runs
            .0
            .lock()
            .map_err(|_| internal("Estado del chat inconsistente."))?;
        if map.contains_key(&key) {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                "Ya hay una respuesta en curso en esta conversacion.",
            ));
        }
        map.insert(key.clone(), cancel.clone());
    }
    let result = async {
        let session = app.open_session_by_id(&session_id).await?;
        let snapshot = app.snapshot(&session.snapshot_id).await?;
        let view = app.ensure_agent_view(&snapshot).await?;
        let mut runner = ClaudeChatRunner::new(agent, view.path, cancel.clone());
        app.chat(&session_id, &question, selection, &mut runner, &mut |e| {
            let _ = on_event.send(e);
        })
        .await
    }
    .await;
    if let Ok(mut map) = runs.0.lock() {
        map.remove(&key);
    }
    result
}

#[tauri::command]
fn cancel_chat(runs: State<'_, Runs>, session_id: String) {
    if let Ok(map) = runs.0.lock()
        && let Some(token) = map.get(&format!("chat:{session_id}"))
    {
        token.cancel();
    }
}

fn internal(message: &str) -> AppError {
    AppError::new(ErrorCode::Internal, message)
}

/// Abre la base local en el directorio de datos de la app, con permisos restrictivos.
async fn open_app(data_dir: PathBuf) -> Result<App, AppError> {
    std::fs::create_dir_all(&data_dir).map_err(|e| {
        AppError::new(
            ErrorCode::Internal,
            format!("No se pudo crear {}: {e}", data_dir.display()),
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&data_dir, std::fs::Permissions::from_mode(0o700));
    }
    let store = Store::open(&data_dir.join("reviewlens.sqlite")).await?;
    Ok(App::new(store).with_work_dir(data_dir.join("work")))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?;
            let state =
                tauri::async_runtime::block_on(open_app(data_dir)).map_err(|e| e.message)?;
            app.manage(state);
            app.manage(Runs::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_health,
            import_pr,
            list_recent,
            open_snapshot,
            workspace_status,
            link_repo,
            fetch_objects,
            get_code_context,
            analyze_snapshot,
            cancel_analysis,
            get_analysis,
            open_session,
            delete_session,
            send_message,
            cancel_chat
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar ReviewLens");
}
