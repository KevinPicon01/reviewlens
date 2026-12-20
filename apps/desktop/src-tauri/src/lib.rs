//! Composicion e IPC de Tauri. La logica vive en los crates de `crates/`; aqui solo se
//! exponen comandos tipados al WebView. La UI nunca ejecuta procesos ni ve credenciales.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use reviewlens_agents::catalog;
use reviewlens_agents::claude_code::ClaudeCode;
use reviewlens_agents::local::LocalAgent;
use reviewlens_app::{App, ClaudeChatRunner, ClaudeRunner, GitHub};
use reviewlens_core::CommentPreview;
use reviewlens_core::Inbox;
use reviewlens_core::StackInfo;
use reviewlens_core::{
    AgentKind, Analysis, AnalysisActivity, AnalysisProgress, AppError, BlockReview, BlockState,
    ChatEvent, ChatMessage, ChatSession, Checkpoint, CodeContext, Draft, DraftInput, ErrorCode,
    HealthReport, Publication, RepoAccounts, ReviewDelta, ReviewEvent, ReviewPreview, Selection,
    SetupAction, SetupTurn, Side, Snapshot, SnapshotSummary, WorkspaceStatus,
};
use reviewlens_core::{CodeSymbolKind, SymbolContext};
use reviewlens_core::{FindingReview, FindingState};
use reviewlens_core::{RemoteComment, ThreadList, ThreadState};
use reviewlens_github::{Gh, exec, parse_pr_url, tools};
use reviewlens_storage::Store;
use tauri::ipc::Channel;
use tauri::{Emitter, Manager, State};
use tokio_util::sync::CancellationToken;

/// Analisis en curso por snapshot, para poder cancelarlos.
#[derive(Default)]
struct Runs(Mutex<HashMap<String, CancellationToken>>);

const GIT_HINT: &str = "Instala Git (xcode-select --install o brew install git).";

/// Verifica las herramientas externas que necesita la app.
#[tauri::command]
async fn get_health(app: State<'_, App>) -> Result<HealthReport, AppError> {
    let (git, gh, agents) = tokio::join!(
        tools::probe("git", &["--version"], GIT_HINT),
        tools::probe("gh", &["--version"], Gh::install_hint()),
        catalog::probe_all(),
    );
    let gh_account = match Gh::locate() {
        Ok(client) => client
            .active_account()
            .await
            .ok()
            .filter(|login| !login.is_empty()),
        Err(_) => None,
    };
    Ok(HealthReport {
        git,
        gh,
        gh_account,
        agents,
        selected_agent: app.selected_agent().await?,
    })
}

#[tauri::command]
async fn set_agent(app: State<'_, App>, kind: AgentKind) -> Result<(), AppError> {
    app.set_selected_agent(kind).await
}

/// Abre la Terminal con el comando fijo de inicio de sesion del agente. La app no ve
/// ni guarda credenciales: la sesion queda en la herramienta del proveedor.
#[tauri::command]
async fn open_agent_login(kind: AgentKind) -> Result<(), AppError> {
    open_in_terminal(SetupAction::AgentLogin { agent: kind }).await
}

/// Abre la Terminal con el comando fijo de un paso de la configuracion guiada.
#[tauri::command]
async fn open_setup_terminal(action: SetupAction) -> Result<(), AppError> {
    open_in_terminal(action).await
}

/// Comando exacto de un paso, para mostrarlo antes de abrir la Terminal.
#[tauri::command]
fn setup_command_text(action: SetupAction) -> Option<String> {
    catalog::setup_command(action)
}

async fn open_in_terminal(action: SetupAction) -> Result<(), AppError> {
    let command = catalog::setup_command(action).ok_or_else(|| {
        AppError::new(
            ErrorCode::InvalidInput,
            "Este paso no tiene un comando automatico en tu sistema. Sigue la guia de instalacion.",
        )
    })?;
    let platform = catalog::Platform::current();
    let manual = || {
        AppError::new(
            ErrorCode::ExternalCommandFailed,
            format!("No se pudo abrir una terminal. Ejecuta manualmente: {command}"),
        )
    };
    if platform == catalog::Platform::Macos {
        let (program, args) = catalog::terminal_launchers(platform, &command)
            .into_iter()
            .next()
            .ok_or_else(manual)?;
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = exec::run(Path::new(&program), &args, exec::Limits::default()).await?;
        return if out.success { Ok(()) } else { Err(manual()) };
    }
    // Linux: la primera terminal instalada. No se espera a que se cierre la ventana.
    for (program, args) in catalog::terminal_launchers(platform, &command) {
        let Some(path) = tools::resolve(&program) else {
            continue;
        };
        if std::process::Command::new(path)
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
    }
    Err(manual())
}

/// Importa un PR por URL, lo guarda como snapshot y lo devuelve.
#[tauri::command]
async fn import_pr(app: State<'_, App>, url: String) -> Result<Snapshot, AppError> {
    let pr = parse_pr_url(&url)?;
    let error = match app.gh_for(&pr.owner, &pr.repo).await?.import(&pr).await {
        Ok(snapshot) => return app.register_snapshot(snapshot).await,
        Err(e) => e,
    };
    // Un repo privado puede ser visible solo para otra cuenta de gh (por ejemplo, la
    // personal cuando la activa es la de trabajo). Se prueba con las demas cuentas y se
    // recuerda la que funcione; la cuenta activa de gh no cambia.
    if error.code != ErrorCode::NotFound || app.repo_account(&pr.owner, &pr.repo).await?.is_some() {
        return Err(error);
    }
    let gh = Gh::locate()?;
    for account in gh.accounts().await.unwrap_or_default() {
        if account.active {
            continue;
        }
        let Ok(other) = gh.clone().with_account(&account.login) else {
            continue;
        };
        if let Ok(snapshot) = other.import(&pr).await {
            app.set_repo_account(&pr.owner, &pr.repo, Some(&account.login))
                .await?;
            return app.register_snapshot(snapshot).await;
        }
    }
    Err(error)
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

/// Metodo o clase que contiene una linea (tree-sitter); vacio si no aplica.
#[tauri::command]
async fn get_symbol_context(
    app: State<'_, App>,
    id: String,
    file_index: u32,
    side: Side,
    line: u32,
    kind: Option<CodeSymbolKind>,
) -> Result<SymbolContext, AppError> {
    app.symbol_context(&id, file_index, side, line, kind).await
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
    on_activity: Channel<AnalysisActivity>,
) -> Result<Analysis, AppError> {
    app.require_supported_agent().await?;
    let agent = LocalAgent::locate(app.selected_agent().await?)?;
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
        let mut runner =
            ClaudeRunner::new(agent, view.path, cancel.clone()).with_activity(move |a| {
                let _ = on_activity.send(a);
            });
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

/// Imagenes de la descripcion del PR como data URLs.
#[tauri::command]
async fn pr_images(
    app: State<'_, App>,
    id: String,
    sources: Vec<String>,
) -> Result<Vec<reviewlens_core::PrImage>, AppError> {
    app.pr_images(&id, sources).await
}

/// Si hay un analisis en curso para el snapshot (por ejemplo, iniciado antes de recargar la vista).
#[tauri::command]
fn analysis_running(runs: State<'_, Runs>, id: String) -> bool {
    runs.0
        .lock()
        .map(|map| map.contains_key(&id))
        .unwrap_or(false)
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
    finding_id: Option<String>,
    on_event: Channel<ChatEvent>,
) -> Result<ChatMessage, AppError> {
    app.require_supported_agent().await?;
    let agent = LocalAgent::locate(app.selected_agent().await?)?;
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
        app.chat_about(
            &session_id,
            &question,
            selection,
            finding_id.as_deref(),
            &mut runner,
            &mut |e| {
                let _ = on_event.send(e);
            },
        )
        .await
    }
    .await;
    if let Ok(mut map) = runs.0.lock() {
        map.remove(&key);
    }
    result
}

/// Ayuda para configurar un agente: Claude Code explica los pasos a partir del diagnostico.
/// Corre en un directorio vacio con herramientas de solo lectura: no ve codigo ni ejecuta nada.
#[tauri::command]
async fn agent_setup_help(
    runs: State<'_, Runs>,
    kind: AgentKind,
    history: Vec<SetupTurn>,
    question: String,
    on_event: Channel<ChatEvent>,
) -> Result<String, AppError> {
    let agent = ClaudeCode::locate().ok_or_else(|| {
        AppError::new(
            ErrorCode::ToolNotFound,
            "Para recibir ayuda necesitas Claude Code funcionando. Mientras tanto, sigue los pasos basicos de abajo.",
        )
    })?;
    let target = catalog::probe_agent(kind)
        .await
        .ok_or_else(|| internal("Agente desconocido."))?;
    let os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    let workdir = std::env::temp_dir().join("reviewlens-agent-setup");
    std::fs::create_dir_all(&workdir).map_err(|e| internal(&e.to_string()))?;

    let key = "setup".to_string();
    let cancel = CancellationToken::new();
    {
        let mut map = runs
            .0
            .lock()
            .map_err(|_| internal("Estado inconsistente."))?;
        if map.contains_key(&key) {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                "Ya hay una respuesta en curso.",
            ));
        }
        map.insert(key.clone(), cancel.clone());
    }
    let mut runner = ClaudeChatRunner::new(agent, workdir, cancel);
    let result = reviewlens_app::agent_setup_help(
        &target,
        &os,
        &history,
        &question,
        &mut runner,
        &mut |text| {
            let _ = on_event.send(ChatEvent::TextDelta { text });
        },
    )
    .await;
    if let Ok(mut map) = runs.0.lock() {
        map.remove(&key);
    }
    result
}

#[tauri::command]
fn cancel_agent_setup_help(runs: State<'_, Runs>) {
    if let Ok(map) = runs.0.lock()
        && let Some(token) = map.get("setup")
    {
        token.cancel();
    }
}

#[tauri::command]
fn cancel_chat(runs: State<'_, Runs>, session_id: String) {
    if let Ok(map) = runs.0.lock()
        && let Some(token) = map.get(&format!("chat:{session_id}"))
    {
        token.cancel();
    }
}

#[tauri::command]
async fn list_drafts(app: State<'_, App>, snapshot_id: String) -> Result<Vec<Draft>, AppError> {
    app.list_drafts(&snapshot_id).await
}

#[tauri::command]
async fn create_draft(
    app: State<'_, App>,
    snapshot_id: String,
    input: DraftInput,
) -> Result<Draft, AppError> {
    app.create_draft(&snapshot_id, input).await
}

#[tauri::command]
async fn update_draft(
    app: State<'_, App>,
    draft_id: String,
    body: String,
    version: u32,
) -> Result<Draft, AppError> {
    app.update_draft(&draft_id, &body, version).await
}

#[tauri::command]
async fn approve_draft(
    app: State<'_, App>,
    draft_id: String,
    version: u32,
) -> Result<Draft, AppError> {
    app.approve_draft(&draft_id, version).await
}

#[tauri::command]
async fn discard_draft(
    app: State<'_, App>,
    draft_id: String,
    version: u32,
) -> Result<Draft, AppError> {
    app.discard_draft(&draft_id, version).await
}

#[tauri::command]
async fn restore_draft(
    app: State<'_, App>,
    draft_id: String,
    version: u32,
) -> Result<Draft, AppError> {
    app.restore_draft(&draft_id, version).await
}

#[tauri::command]
async fn reanchor_draft(
    app: State<'_, App>,
    draft_id: String,
    version: u32,
    anchor: DraftInput,
) -> Result<Draft, AppError> {
    app.reanchor_draft(&draft_id, version, anchor).await
}

#[tauri::command]
async fn preview_comment(
    app: State<'_, App>,
    draft_id: String,
) -> Result<CommentPreview, AppError> {
    let snapshot_id = app.draft_snapshot_id(&draft_id).await?;
    let gh = gh_for_snapshot(&app, &snapshot_id).await?;
    app.preview_comment(&gh, &draft_id).await
}

/// Publica un comentario individual ya confirmado en la vista previa.
#[tauri::command]
async fn publish_comment(
    app: State<'_, App>,
    draft_id: String,
    confirmed_hash: String,
) -> Result<Draft, AppError> {
    let snapshot_id = app.draft_snapshot_id(&draft_id).await?;
    let gh = gh_for_snapshot(&app, &snapshot_id).await?;
    app.publish_comment(&gh, &draft_id, &confirmed_hash).await
}

#[tauri::command]
async fn delete_draft(app: State<'_, App>, draft_id: String) -> Result<(), AppError> {
    app.delete_draft(&draft_id).await
}

/// Estado humano de un hallazgo (hipotesis, verificado, reproducido o descartado).
#[tauri::command]
async fn set_finding_state(
    app: State<'_, App>,
    snapshot_id: String,
    finding_id: String,
    state: FindingState,
) -> Result<(), AppError> {
    app.set_finding_state(&snapshot_id, &finding_id, state)
        .await
}

#[tauri::command]
async fn finding_states(
    app: State<'_, App>,
    snapshot_id: String,
) -> Result<Vec<FindingReview>, AppError> {
    app.finding_states(&snapshot_id).await
}

#[tauri::command]
async fn set_block_state(
    app: State<'_, App>,
    snapshot_id: String,
    block_id: String,
    state: BlockState,
) -> Result<(), AppError> {
    app.set_block_state(&snapshot_id, &block_id, state).await
}

#[tauri::command]
async fn block_states(
    app: State<'_, App>,
    snapshot_id: String,
) -> Result<Vec<BlockReview>, AppError> {
    app.block_states(&snapshot_id).await
}

#[tauri::command]
async fn preview_review(
    app: State<'_, App>,
    snapshot_id: String,
    event: ReviewEvent,
    body: String,
) -> Result<ReviewPreview, AppError> {
    let gh = gh_for_snapshot(&app, &snapshot_id).await?;
    app.preview_review(&gh, &snapshot_id, event, &body).await
}

/// Publica solo si `payload_hash` coincide con la vista previa confirmada por el usuario.
#[tauri::command]
async fn publish_review(
    app: State<'_, App>,
    snapshot_id: String,
    event: ReviewEvent,
    body: String,
    payload_hash: String,
) -> Result<Publication, AppError> {
    let gh = gh_for_snapshot(&app, &snapshot_id).await?;
    app.publish_review(&gh, &snapshot_id, event, &body, &payload_hash)
        .await
}

#[tauri::command]
async fn publications(
    app: State<'_, App>,
    snapshot_id: String,
) -> Result<Vec<Publication>, AppError> {
    app.publications(&snapshot_id).await
}

/// Vuelve a importar el PR: un head o diff distinto crea un snapshot nuevo e inmutable.
#[tauri::command]
async fn refresh_pr(app: State<'_, App>, snapshot_id: String) -> Result<Snapshot, AppError> {
    let current = app.snapshot(&snapshot_id).await?;
    let gh = app.gh_for(&current.pr.owner, &current.pr.repo).await?;
    let fresh = app.register_snapshot(gh.import(&current.pr).await?).await?;
    // Los borradores vigentes siguen al PR; los que perdieron su linea quedan obsoletos.
    app.carry_drafts(&current.id, &fresh.id).await?;
    Ok(fresh)
}

#[tauri::command]
async fn review_delta(app: State<'_, App>, snapshot_id: String) -> Result<ReviewDelta, AppError> {
    app.review_delta(&snapshot_id).await
}

#[tauri::command]
async fn mark_snapshot_reviewed(
    app: State<'_, App>,
    snapshot_id: String,
) -> Result<Checkpoint, AppError> {
    let identity = match gh_for_snapshot(&app, &snapshot_id).await {
        Ok(gh) => gh.account().await.ok(),
        Err(_) => None,
    };
    app.mark_snapshot_reviewed(&snapshot_id, identity).await
}

/// Relacion con otro PR del que depende (base apilada).
#[tauri::command]
async fn get_stack(app: State<'_, App>, snapshot_id: String) -> Result<StackInfo, AppError> {
    let gh = gh_for_snapshot(&app, &snapshot_id).await?;
    Ok(app.stack(&gh, &snapshot_id).await)
}

/// Hilos de revision existentes en GitHub.
#[tauri::command]
async fn list_threads(app: State<'_, App>, snapshot_id: String) -> Result<ThreadList, AppError> {
    let gh = gh_for_snapshot(&app, &snapshot_id).await?;
    app.threads(&gh, &snapshot_id).await
}

/// Resuelve o reabre un hilo (la interfaz ya pidio confirmacion).
#[tauri::command]
async fn set_thread_resolved(
    app: State<'_, App>,
    snapshot_id: String,
    root_id: u64,
    resolved: bool,
) -> Result<ThreadState, AppError> {
    let gh = gh_for_snapshot(&app, &snapshot_id).await?;
    app.set_thread_resolved(&gh, &snapshot_id, root_id, resolved)
        .await
}

/// Responde un hilo existente (la interfaz ya pidio confirmacion).
#[tauri::command]
async fn reply_thread(
    app: State<'_, App>,
    snapshot_id: String,
    comment_id: u64,
    body: String,
) -> Result<RemoteComment, AppError> {
    let gh = gh_for_snapshot(&app, &snapshot_id).await?;
    app.reply_thread(&gh, &snapshot_id, comment_id, &body).await
}

async fn gh_for_snapshot(app: &App, snapshot_id: &str) -> Result<Gh, AppError> {
    let snapshot = app.snapshot(snapshot_id).await?;
    app.gh_for(&snapshot.pr.owner, &snapshot.pr.repo).await
}

/// Cuentas de github.com con sesion en gh y la elegida para el repositorio.
#[tauri::command]
async fn repo_accounts(
    app: State<'_, App>,
    owner: String,
    repo: String,
) -> Result<RepoAccounts, AppError> {
    let accounts = Gh::locate()?.accounts().await?;
    let selected = app.repo_account(&owner, &repo).await?;
    Ok(RepoAccounts { accounts, selected })
}

#[tauri::command]
async fn set_repo_account(
    app: State<'_, App>,
    owner: String,
    repo: String,
    login: Option<String>,
) -> Result<(), AppError> {
    app.set_repo_account(&owner, &repo, login.as_deref()).await
}

#[tauri::command]
async fn get_retention_days(app: State<'_, App>) -> Result<u32, AppError> {
    app.retention_days().await
}

#[tauri::command]
async fn set_retention_days(app: State<'_, App>, days: u32) -> Result<(), AppError> {
    app.set_retention_days(days).await
}

/// Bandeja guardada, sin red.
#[tauri::command]
async fn get_inbox(app: State<'_, App>) -> Result<Inbox, AppError> {
    app.inbox().await
}

/// Consulta GitHub con todas las cuentas de gh y actualiza la bandeja.
#[tauri::command]
async fn sync_inbox(app: State<'_, App>) -> Result<Inbox, AppError> {
    app.sync_inbox_now(&Gh::locate()?).await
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
    let app = App::new(store).with_work_dir(data_dir.join("work"));
    // Antes de aceptar comandos: un intento Pendiente no puede quedar como tal.
    let recovered = app.recover_publications().await?;
    if recovered > 0 {
        log::warn!("{recovered} publicacion(es) interrumpidas quedaron como desconocidas");
    }
    Ok(app)
}

/// Actualizacion automatica: cada hora trae origin/main y, si avanzo, compila e instala la
/// version nueva en segundo plano. Reinicia solo cuando no hay analisis ni chat en curso.
/// Desactivable con `REVIEWLENS_NO_AUTO_UPDATE=1`; nunca corre en builds de desarrollo.
fn spawn_auto_update(handle: tauri::AppHandle) {
    use reviewlens_app::updater::{self, Decision};
    if cfg!(debug_assertions) || std::env::var_os("REVIEWLENS_NO_AUTO_UPDATE").is_some() {
        return;
    }
    let built = env!("REVIEWLENS_BUILD_SHA");
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let Ok(repo) = repo.canonicalize() else {
        return; // Instalada sin la copia del repo (por ejemplo, desde un .dmg).
    };
    let Some(target) = std::env::current_exe()
        .ok()
        .and_then(|exe| updater::install_target(&exe, &repo))
    else {
        return;
    };
    if built.is_empty() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let mut failed_for: Option<String> = None;
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        loop {
            match updater::inspect(&repo, built)
                .await
                .map(|s| updater::decide(&s))
            {
                Ok(Decision::Update { merge, to })
                    if failed_for.as_deref() != Some(to.as_str()) =>
                {
                    log::info!("actualizacion: compilando {to}");
                    match updater::apply(&repo, merge, &target).await {
                        Ok(()) => {
                            log::info!("actualizacion: instalada {to}");
                            restart_when_idle(&handle).await;
                        }
                        Err(e) => {
                            log::warn!("actualizacion: {}", e.message);
                            failed_for = Some(to);
                        }
                    }
                }
                Ok(Decision::Skip(reason)) => log::info!("actualizacion omitida: {reason}"),
                Ok(_) => {}
                Err(e) => log::warn!("actualizacion: {}", e.message),
            }
            tokio::time::sleep(std::time::Duration::from_secs(60 * 60)).await;
        }
    });
}

/// Espera a que no haya analisis ni chat en curso, avisa a la interfaz y reinicia.
async fn restart_when_idle(handle: &tauri::AppHandle) {
    let idle = |h: &tauri::AppHandle| {
        h.state::<Runs>()
            .0
            .lock()
            .map(|m| m.is_empty())
            .unwrap_or(false)
    };
    loop {
        while !idle(handle) {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
        }
        let _ = handle.emit("update-installed", 8u32);
        tokio::time::sleep(std::time::Duration::from_secs(8)).await;
        if idle(handle) {
            handle.restart();
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(1_000_000)
                .build(),
        )
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?;
            let state =
                tauri::async_runtime::block_on(open_app(data_dir)).map_err(|e| e.message)?;
            app.manage(state);
            app.manage(Runs::default());
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                handle.state::<App>().startup_maintenance().await;
            });
            spawn_auto_update(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_health,
            refresh_pr,
            get_inbox,
            set_finding_state,
            finding_states,
            get_stack,
            approve_draft,
            discard_draft,
            restore_draft,
            reanchor_draft,
            preview_comment,
            publish_comment,
            list_threads,
            reply_thread,
            set_thread_resolved,
            sync_inbox,
            get_retention_days,
            set_retention_days,
            repo_accounts,
            set_repo_account,
            review_delta,
            mark_snapshot_reviewed,
            set_agent,
            open_agent_login,
            open_setup_terminal,
            setup_command_text,
            agent_setup_help,
            cancel_agent_setup_help,
            import_pr,
            list_recent,
            open_snapshot,
            workspace_status,
            link_repo,
            fetch_objects,
            get_code_context,
            get_symbol_context,
            analyze_snapshot,
            cancel_analysis,
            analysis_running,
            pr_images,
            get_analysis,
            open_session,
            delete_session,
            send_message,
            cancel_chat,
            list_drafts,
            create_draft,
            update_draft,
            delete_draft,
            set_block_state,
            block_states,
            preview_review,
            publish_review,
            publications
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar ReviewLens");
}
