//! Composicion e IPC de Tauri. La logica vive en los crates de `crates/`; aqui solo se
//! exponen comandos tipados al WebView. La UI nunca ejecuta procesos ni ve credenciales.

use std::path::PathBuf;

use reviewlens_agents::claude_code::ClaudeCode;
use reviewlens_app::App;
use reviewlens_core::{
    AppError, CodeContext, ErrorCode, HealthReport, Side, Snapshot, SnapshotSummary, ToolStatus,
    WorkspaceStatus,
};
use reviewlens_github::{Gh, parse_pr_url, tools};
use reviewlens_storage::Store;
use tauri::{Manager, State};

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
    Ok(App::new(store))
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
            get_code_context
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar ReviewLens");
}
