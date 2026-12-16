//! Contrato del adaptador de Codex CLI en modo de solo lectura.
//! Usa un agente simulado (tests/fixtures/fake-codex) con el JSONL real de `codex exec --json`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use reviewlens_agents::claude_code::RunRequest;
use reviewlens_agents::codex::Codex;
use reviewlens_core::{AgentEvent, ErrorCode};
use tokio_util::sync::CancellationToken;

fn fake_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-codex")
}

fn fake() -> Codex {
    Codex::with_executable(fake_path())
}

fn workdir(mode: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".fake-mode"), mode).unwrap();
    dir
}

fn request(dir: &Path) -> RunRequest {
    RunRequest {
        prompt: "PROMPT-SECRETO-DE-PRUEBA explica el bloque".into(),
        workdir: dir.to_path_buf(),
        timeout: Duration::from_secs(20),
        json_schema: None,
    }
}

async fn run(agent: &Codex, req: RunRequest) -> Vec<AgentEvent> {
    let mut events = Vec::new();
    let mut sink = |e: AgentEvent| events.push(e);
    agent.run(req, CancellationToken::new(), &mut sink).await;
    events
}

fn assert_single_terminal(events: &[AgentEvent]) {
    let terminals = events.iter().filter(|e| e.is_terminal()).count();
    assert_eq!(terminals, 1, "eventos: {events:?}");
    assert!(events.last().unwrap().is_terminal(), "eventos: {events:?}");
}

fn error_code(events: &[AgentEvent]) -> Option<ErrorCode> {
    match events.last() {
        Some(AgentEvent::Error { error }) => Some(error.code),
        _ => None,
    }
}

fn args_of(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(".args"))
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

fn pair(args: &[String], flag: &str) -> Vec<String> {
    args.windows(2)
        .filter(|w| w[0] == flag)
        .map(|w| w[1].clone())
        .collect()
}

// --- Invocacion ---

#[test]
fn argv_enforces_read_only_profile_and_ignores_user_config() {
    let dir = workdir("success");
    let spec = fake().command_spec(&request(dir.path()), &[], None);
    let args = &spec.args;

    assert_eq!(args[0], "exec");
    for flag in [
        "--json",
        "--ephemeral",
        "--ignore-user-config",
        "--ignore-rules",
        "--skip-git-repo-check",
    ] {
        assert!(args.contains(&flag.to_string()), "falta {flag}: {args:?}");
    }
    let configs = pair(args, "-c");
    assert!(
        configs.contains(&"approval_policy=\"never\"".to_string()),
        "{configs:?}"
    );
    assert!(
        configs.contains(&"default_permissions=\"reviewlens\"".to_string()),
        "{configs:?}"
    );
    let fs = configs
        .iter()
        .find(|c| c.starts_with("permissions.reviewlens.filesystem="))
        .expect("perfil de archivos");
    assert!(fs.contains("\":workspace_roots\"=\"read\""), "{fs}");
    assert!(fs.contains("\":minimal\"=\"read\""), "{fs}");
    assert!(fs.contains("\"/tmp\"=\"none\""), "{fs}");
    assert!(
        !fs.contains("write"),
        "el perfil no debe permitir escribir: {fs}"
    );

    // Funciones que darian acceso fuera de la lectura quedan apagadas.
    let disabled = pair(args, "--disable");
    for feature in [
        "apps",
        "browser_use",
        "computer_use",
        "plugins",
        "hooks",
        "multi_agent",
    ] {
        assert!(
            disabled.contains(&feature.to_string()),
            "falta apagar {feature}"
        );
    }
    assert!(
        !args
            .iter()
            .any(|a| a.contains("dangerously") || a == "--full-auto")
    );
    assert!(!args.iter().any(|a| a == "--sandbox"));
    assert_eq!(pair(args, "-C"), vec![dir.path().display().to_string()]);
    // El prompt va por stdin.
    assert_eq!(args.last().unwrap(), "-");
    assert!(!args.iter().any(|a| a.contains("PROMPT-SECRETO")));
}

#[test]
fn environment_is_minimal_and_keeps_codex_auth() {
    let dir = workdir("success");
    let host: Vec<(String, String)> = [
        ("HOME", "/Users/x"),
        ("CODEX_HOME", "/Users/x/.codex"),
        ("OPENAI_API_KEY", "sk-agente"),
        ("GH_TOKEN", "ghp_secreto"),
        ("GITHUB_TOKEN", "ghp_secreto"),
        ("ANTHROPIC_API_KEY", "otro"),
        ("SSH_AUTH_SOCK", "/tmp/ssh"),
        ("LC_ALL", "es_CL.UTF-8"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let spec = fake().command_spec(&request(dir.path()), &host, None);
    let keys: Vec<&str> = spec.env.iter().map(|(k, _)| k.as_str()).collect();
    for k in ["HOME", "CODEX_HOME", "OPENAI_API_KEY", "LC_ALL", "PATH"] {
        assert!(keys.contains(&k), "falta {k}: {keys:?}");
    }
    for k in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "ANTHROPIC_API_KEY",
        "SSH_AUTH_SOCK",
    ] {
        assert!(!keys.contains(&k), "no debe pasar {k}");
    }
    // PATH incluye la carpeta del ejecutable (Codex de npm es un script de node).
    let path = &spec.env.iter().find(|(k, _)| k == "PATH").unwrap().1;
    let exe_dir = fake_path().parent().unwrap().display().to_string();
    assert!(path.starts_with(&exe_dir), "{path}");
}

#[test]
fn schema_is_made_strict_and_passed_as_file() {
    let dir = workdir("success");
    let schema_file = dir.path().join("schema.json");
    let mut req = request(dir.path());
    req.json_schema = Some(r#"{"type":"object","required":["a"],"properties":{"a":{"type":"array","items":{"type":"object","properties":{"b":{"type":"string"}}}}}}"#.into());
    let spec = fake().command_spec(&req, &[], Some(&schema_file));
    assert_eq!(
        pair(&spec.args, "--output-schema"),
        vec![schema_file.display().to_string()]
    );

    let strict =
        reviewlens_agents::codex::strict_schema(req.json_schema.as_deref().unwrap()).unwrap();
    let v: serde_json::Value = serde_json::from_str(&strict).unwrap();
    assert_eq!(v["additionalProperties"], false);
    assert_eq!(v["properties"]["a"]["items"]["additionalProperties"], false);
}

// --- Ejecucion ---

#[tokio::test]
async fn completes_with_final_answer_and_reports_commands() {
    let dir = workdir("success");
    let events = run(&fake(), request(dir.path())).await;
    assert_single_terminal(&events);
    assert!(matches!(events.first(), Some(AgentEvent::Started { .. })));
    assert!(events.iter().any(|e| matches!(e,
        AgentEvent::ToolStatus { tool, detail: Some(d), denied: false } if tool == "Comando" && d == "cat src/app.rs")));
    match events.last() {
        Some(AgentEvent::Completed { text, structured }) => {
            assert_eq!(text, "Hola, mundo");
            assert!(structured.is_none());
        }
        other => panic!("{other:?}"),
    }
    // El texto final tambien llega como parcial, para el chat.
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AgentEvent::TextDelta { text } if text == "Hola, mundo"))
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AgentEvent::TextDelta { text } if text.contains("Voy a leer")))
    );
    let stdin = std::fs::read_to_string(dir.path().join(".stdin")).unwrap();
    assert!(stdin.contains("PROMPT-SECRETO-DE-PRUEBA"));
}

#[tokio::test]
async fn child_gets_only_allowed_environment() {
    let dir = workdir("success");
    run(&fake(), request(dir.path())).await;
    let env = std::fs::read_to_string(dir.path().join(".env")).unwrap();
    let allowed = [
        "HOME",
        "USER",
        "LOGNAME",
        "LANG",
        "TMPDIR",
        "CODEX_HOME",
        "CODEX_API_KEY",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "NO_PROXY",
        "https_proxy",
        "http_proxy",
        "no_proxy",
        "SSL_CERT_FILE",
        "NODE_EXTRA_CA_CERTS",
        "PATH",
        "PWD",
        "SHLVL",
        "_",
        "OLDPWD",
    ];
    for line in env.lines() {
        let key = line.split('=').next().unwrap();
        assert!(
            allowed.contains(&key) || key.starts_with("LC_") || key.starts_with("OPENAI_"),
            "variable no permitida: {key}"
        );
    }
}

#[tokio::test]
async fn structured_output_is_parsed_and_schema_file_cleaned() {
    let dir = workdir("structured");
    let mut req = request(dir.path());
    req.json_schema = Some(r#"{"type":"object","properties":{"blocks":{"type":"array"}}}"#.into());
    let events = run(&fake(), req).await;
    assert_single_terminal(&events);
    match events.last() {
        Some(AgentEvent::Completed {
            structured: Some(v),
            ..
        }) => assert_eq!(v["blocks"][0]["id"], "b1"),
        other => panic!("{other:?}"),
    }
    let copied = std::fs::read_to_string(dir.path().join(".schema")).unwrap();
    assert!(
        copied.contains("\"additionalProperties\":false"),
        "{copied}"
    );
    // El archivo temporal del esquema no queda dentro de la vista del agente.
    let args = args_of(dir.path());
    let schema_path = PathBuf::from(&pair(&args, "--output-schema")[0]);
    assert!(!schema_path.starts_with(dir.path()));
    assert!(!schema_path.exists(), "el esquema temporal debe borrarse");
}

#[tokio::test]
async fn failed_turn_is_an_error() {
    let dir = workdir("failed");
    let events = run(&fake(), request(dir.path())).await;
    assert_single_terminal(&events);
    assert_eq!(error_code(&events), Some(ErrorCode::ExternalCommandFailed));
}

#[tokio::test]
async fn expired_session_is_not_authenticated() {
    for mode in ["auth", "not-logged"] {
        let dir = workdir(mode);
        let events = run(&fake(), request(dir.path())).await;
        assert_single_terminal(&events);
        assert_eq!(
            error_code(&events),
            Some(ErrorCode::NotAuthenticated),
            "{mode}: {events:?}"
        );
        match events.last() {
            Some(AgentEvent::Error { error }) => assert!(error.message.contains("codex login")),
            _ => unreachable!(),
        }
    }
}

#[tokio::test]
async fn file_change_aborts_the_run() {
    let dir = workdir("file-change");
    let started = Instant::now();
    let events = run(&fake(), request(dir.path())).await;
    assert_single_terminal(&events);
    assert_eq!(error_code(&events), Some(ErrorCode::PolicyViolation));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
async fn noise_is_ignored() {
    let dir = workdir("noise");
    let events = run(&fake(), request(dir.path())).await;
    assert_single_terminal(&events);
    assert!(matches!(events.last(), Some(AgentEvent::Completed { text, .. }) if text == "ok"));
}

#[tokio::test]
async fn cancel_terminates_process_group() {
    let dir = workdir("hang");
    let cancel = CancellationToken::new();
    let c2 = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(800)).await;
        c2.cancel();
    });
    let mut events = Vec::new();
    let mut sink = |e: AgentEvent| events.push(e);
    fake().run(request(dir.path()), cancel, &mut sink).await;
    assert!(matches!(events.last(), Some(AgentEvent::Cancelled)));
    let pid: i32 = std::fs::read_to_string(dir.path().join(".child-pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_err());
}

#[tokio::test]
async fn timeout_is_reported() {
    let dir = workdir("hang");
    let mut req = request(dir.path());
    req.timeout = Duration::from_secs(1);
    let events = run(&fake(), req).await;
    assert_eq!(error_code(&events), Some(ErrorCode::Timeout));
}

#[tokio::test]
async fn invalid_workdir_is_rejected() {
    let events = run(&fake(), request(Path::new("relativo"))).await;
    assert_eq!(error_code(&events), Some(ErrorCode::InvalidInput));
}

#[tokio::test]
async fn probe_reports_login_state() {
    let dir = workdir("success");
    let ok = fake().probe_in(dir.path()).await;
    assert_eq!(ok.logged_in, Some(true));
    assert_eq!(ok.version.as_deref(), Some("codex-cli 9.9.9"));
    let dir = workdir("logged-out");
    let out = fake().probe_in(dir.path()).await;
    assert_eq!(out.logged_in, Some(false));
    assert!(out.detail.unwrap().contains("codex login"));
}
