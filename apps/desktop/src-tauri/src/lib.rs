//! Composicion e IPC de Tauri. La logica vive en los crates de `crates/`; aqui solo se
//! exponen comandos tipados al WebView. La UI nunca ejecuta procesos ni ve credenciales.

use reviewlens_agents::claude_code::ClaudeCode;
use reviewlens_core::{AppError, HealthReport, Snapshot, ToolStatus};
use reviewlens_github::{Gh, parse_pr_url, tools};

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

/// Importa un PR por URL y devuelve su snapshot con el diff parseado.
#[tauri::command]
async fn import_pr(url: String) -> Result<Snapshot, AppError> {
    let pr = parse_pr_url(&url)?;
    Gh::locate()?.import(&pr).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![get_health, import_pr])
        .run(tauri::generate_context!())
        .expect("error al iniciar ReviewLens");
}
