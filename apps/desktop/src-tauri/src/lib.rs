//! Composicion e IPC de Tauri. La logica vive en los crates de `crates/`; aqui solo se
//! exponen comandos tipados al WebView. La UI nunca ejecuta procesos ni ve credenciales.

use reviewlens_core::{AppError, HealthReport, Snapshot};
use reviewlens_github::{Gh, parse_pr_url, tools};

const GIT_HINT: &str = "Instala Git (xcode-select --install o brew install git).";
const AGENT_HINT: &str =
    "Instala Claude Code y verifica que `claude --version` funcione en la terminal.";

/// Verifica las herramientas externas que necesita la app.
#[tauri::command]
async fn get_health() -> HealthReport {
    let (git, gh, agent) = tokio::join!(
        tools::probe("git", &["--version"], GIT_HINT),
        tools::probe("gh", &["--version"], Gh::install_hint()),
        tools::probe("claude", &["--version"], AGENT_HINT),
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
    }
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
