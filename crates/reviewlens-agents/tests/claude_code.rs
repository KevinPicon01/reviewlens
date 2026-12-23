//! Contrato E0 del adaptador de Claude Code (tmp/test-first/E0-agente/casos.md).
//! Usa un agente simulado (tests/fixtures/fake-claude) con el formato real de stream-json.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use reviewlens_agents::claude_code::{ClaudeCode, RunRequest};
use reviewlens_core::{AgentEvent, ErrorCode};
use tokio_util::sync::CancellationToken;

fn fake() -> ClaudeCode {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-claude");
    ClaudeCode::with_executable(path)
}

/// Directorio de trabajo temporal con el modo del agente simulado.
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

async fn run_collect(
    agent: &ClaudeCode,
    req: RunRequest,
    cancel: CancellationToken,
) -> Vec<AgentEvent> {
    let mut events = Vec::new();
    let mut sink = |e: AgentEvent| events.push(e);
    agent.run(req, cancel, &mut sink).await;
    events
}

fn is_terminal(e: &AgentEvent) -> bool {
    matches!(
        e,
        AgentEvent::Completed { .. } | AgentEvent::Error { .. } | AgentEvent::Cancelled
    )
}

/// Caso 19: exactamente un evento terminal y es el ultimo.
fn assert_single_terminal(events: &[AgentEvent]) {
    let terminals = events.iter().filter(|e| is_terminal(e)).count();
    assert_eq!(terminals, 1, "eventos: {events:?}");
    assert!(is_terminal(events.last().unwrap()), "eventos: {events:?}");
}

fn error_code(events: &[AgentEvent]) -> Option<ErrorCode> {
    match events.last() {
        Some(AgentEvent::Error { error }) => Some(error.code),
        _ => None,
    }
}

fn read_lines(dir: &Path, name: &str) -> Vec<String> {
    std::fs::read_to_string(dir.join(name))
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

fn pid_alive(pid: i32) -> bool {
    nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok()
}

// --- Casos 1 a 4: invocacion ---

#[test]
fn chat_argv_is_read_only_and_streaming() {
    let dir = workdir("success");
    let spec = fake().command_spec(&request(dir.path()), &[]);
    let args = spec.args.join(" ");
    for expected in [
        "-p",
        "--safe-mode",
        "--tools Read,Grep,Glob",
        "--permission-mode dontAsk",
        "--no-session-persistence",
        "--output-format stream-json",
        "--verbose",
        "--include-partial-messages",
    ] {
        assert!(args.contains(expected), "falta {expected} en {args}");
    }
    let pos = spec
        .args
        .iter()
        .position(|a| a == "--setting-sources")
        .expect("--setting-sources");
    assert_eq!(spec.args[pos + 1], "");
    assert!(!args.contains("dangerously"), "{args}");
    assert!(!args.contains("bypassPermissions"), "{args}");
    assert!(!args.contains("--json-schema"), "{args}");
    assert_eq!(spec.cwd, dir.path());
}

// Gate real E0 (2.1.211): `--allowedTools Read` sin ruta preaprueba lecturas en cualquier
// parte del disco. Toda regla de permiso debe quedar acotada al directorio de trabajo.
#[test]
fn allowed_tools_are_scoped_to_the_workdir() {
    let dir = workdir("success");
    let spec = fake().command_spec(&request(dir.path()), &[]);
    let pos = spec
        .args
        .iter()
        .position(|a| a == "--allowedTools")
        .expect("--allowedTools");
    let rules: Vec<&str> = spec.args[pos + 1].split(',').collect();
    assert_eq!(rules, vec!["Read(./**)", "Grep(./**)", "Glob(./**)"]);
    assert!(
        !spec.args.iter().any(|a| a == "--add-dir"),
        "{:?}",
        spec.args
    );
}

#[test]
fn prompt_goes_through_stdin_not_argv() {
    let dir = workdir("success");
    let spec = fake().command_spec(&request(dir.path()), &[]);
    assert!(
        spec.args.iter().all(|a| !a.contains("PROMPT-SECRETO")),
        "{:?}",
        spec.args
    );
    assert!(spec.stdin.contains("PROMPT-SECRETO-DE-PRUEBA"));
}

#[test]
fn environment_is_minimal_and_keeps_agent_auth() {
    let host: Vec<(String, String)> = [
        ("HOME", "/Users/u"),
        ("USER", "u"),
        ("LANG", "es_CL.UTF-8"),
        ("TMPDIR", "/tmp/x"),
        ("PATH", "/opt/homebrew/bin:/usr/bin"),
        ("GH_TOKEN", "ghp_x"),
        ("GITHUB_TOKEN", "ghp_y"),
        ("GH_ENTERPRISE_TOKEN", "ghp_z"),
        ("SSH_AUTH_SOCK", "/tmp/ssh.sock"),
        ("GIT_ASKPASS", "/bin/askpass"),
        ("CLAUDECODE", "1"),
        ("CLAUDE_CODE_SIMPLE", "1"),
        ("CLAUDE_CODE_SESSION_ID", "abc"),
        ("AWS_SECRET_ACCESS_KEY", "s"),
        ("ANTHROPIC_API_KEY", "sk-ant-test"),
        ("CLAUDE_CODE_OAUTH_TOKEN", "sk-ant-oat-test"),
        ("CLAUDE_CODE_USE_BEDROCK", "1"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();

    let dir = workdir("success");
    let spec = fake().command_spec(&request(dir.path()), &host);
    let get = |k: &str| {
        spec.env
            .iter()
            .find(|(name, _)| name == k)
            .map(|(_, v)| v.as_str())
    };

    for removed in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GH_ENTERPRISE_TOKEN",
        "SSH_AUTH_SOCK",
        "GIT_ASKPASS",
        "CLAUDECODE",
        "CLAUDE_CODE_SIMPLE",
        "CLAUDE_CODE_SESSION_ID",
    ] {
        assert_eq!(get(removed), None, "{removed} no debe pasar al agente");
    }
    assert_eq!(get("HOME"), Some("/Users/u"));
    assert_eq!(get("USER"), Some("u"));
    assert_eq!(get("LANG"), Some("es_CL.UTF-8"));
    assert_eq!(get("TMPDIR"), Some("/tmp/x"));
    assert_eq!(get("PATH"), Some("/usr/bin:/bin"));
    assert_eq!(get("ANTHROPIC_API_KEY"), Some("sk-ant-test"));
    assert_eq!(get("CLAUDE_CODE_OAUTH_TOKEN"), Some("sk-ant-oat-test"));
    assert_eq!(get("CLAUDE_CODE_USE_BEDROCK"), Some("1"));
}

#[test]
fn schema_adds_json_schema_flag() {
    let dir = workdir("structured");
    let mut req = request(dir.path());
    req.json_schema = Some(r#"{"type":"object"}"#.into());
    let spec = fake().command_spec(&req, &[]);
    let pos = spec
        .args
        .iter()
        .position(|a| a == "--json-schema")
        .expect("--json-schema");
    assert_eq!(spec.args[pos + 1], r#"{"type":"object"}"#);
}

// --- Casos 5 a 19: ejecucion ---

#[tokio::test]
async fn streams_text_and_completes_once() {
    let dir = workdir("success");
    let events = run_collect(&fake(), request(dir.path()), CancellationToken::new()).await;

    assert!(
        matches!(events.first(), Some(AgentEvent::Started { .. })),
        "{events:?}"
    );
    let deltas: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(deltas, ["Hola", ", mundo"]);
    assert!(
        matches!(events.last(), Some(AgentEvent::Completed { text, structured: None }) if text == "Hola, mundo"),
        "{events:?}"
    );
    assert_single_terminal(&events);
    // El proceso real recibio el prompt por stdin y corrio en el directorio pedido.
    assert!(
        std::fs::read_to_string(dir.path().join(".stdin"))
            .unwrap()
            .contains("PROMPT-SECRETO")
    );
}

#[tokio::test]
async fn child_process_gets_filtered_environment() {
    let dir = workdir("success");
    let host = vec![
        ("GH_TOKEN".to_string(), "ghp_no".to_string()),
        ("HOME".to_string(), "/h".to_string()),
    ];
    let events = fake()
        .run_with_host_env(request(dir.path()), CancellationToken::new(), &host)
        .await;
    assert!(matches!(events.last(), Some(AgentEvent::Completed { .. })));
    let env = read_lines(dir.path(), ".env");
    assert!(env.iter().all(|l| !l.starts_with("GH_TOKEN=")), "{env:?}");
    assert!(env.contains(&"HOME=/h".to_string()), "{env:?}");
    assert!(env.contains(&"PATH=/usr/bin:/bin".to_string()), "{env:?}");
}

#[tokio::test]
async fn tool_use_emits_tool_status() {
    let dir = workdir("tool");
    let events = run_collect(&fake(), request(dir.path()), CancellationToken::new()).await;
    assert!(
        events.iter().any(
            |e| matches!(e, AgentEvent::ToolStatus { tool, denied: false, .. } if tool == "Read")
        ),
        "{events:?}"
    );
    assert_single_terminal(&events);
}

#[tokio::test]
async fn is_error_with_success_subtype_is_an_error() {
    let dir = workdir("is-error");
    let events = run_collect(&fake(), request(dir.path()), CancellationToken::new()).await;
    assert!(error_code(&events).is_some(), "{events:?}");
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AgentEvent::Completed { .. }))
    );
    assert_single_terminal(&events);
}

#[tokio::test]
async fn expired_session_is_not_authenticated() {
    let dir = workdir("auth");
    let events = run_collect(&fake(), request(dir.path()), CancellationToken::new()).await;
    assert_eq!(
        error_code(&events),
        Some(ErrorCode::NotAuthenticated),
        "{events:?}"
    );
    let AgentEvent::Error { error } = events.last().unwrap() else {
        unreachable!()
    };
    assert!(error.message.contains("/login"), "{}", error.message);
    assert_single_terminal(&events);
}

#[tokio::test]
async fn probe_reports_auth_state() {
    let dir = workdir("logged-out");
    let status = fake().probe_in(dir.path()).await;
    assert!(status.found);
    assert_eq!(status.version.as_deref(), Some("9.9.9 (Claude Code)"));
    assert_eq!(status.logged_in, Some(false));

    let dir = workdir("success");
    assert_eq!(fake().probe_in(dir.path()).await.logged_in, Some(true));
}

#[tokio::test]
async fn disallowed_tool_in_init_aborts_the_run() {
    let dir = workdir("bad-tools");
    let started = Instant::now();
    let events = run_collect(&fake(), request(dir.path()), CancellationToken::new()).await;
    assert_eq!(
        error_code(&events),
        Some(ErrorCode::PolicyViolation),
        "{events:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "no termino el proceso"
    );
    assert_single_terminal(&events);
}

// Gate real (2.1.211): con --json-schema la CLI agrega la herramienta sintetica
// StructuredOutput, que solo entrega la respuesta. Se acepta solo si se pidio un schema.
#[tokio::test]
async fn structured_output_tool_is_allowed_only_with_schema() {
    let dir = workdir("structured-tools");
    let mut req = request(dir.path());
    req.json_schema = Some("{}".into());
    let events = run_collect(&fake(), req, CancellationToken::new()).await;
    assert!(
        matches!(events.last(), Some(AgentEvent::Completed { .. })),
        "{events:?}"
    );

    let events = run_collect(&fake(), request(dir.path()), CancellationToken::new()).await;
    assert_eq!(
        error_code(&events),
        Some(ErrorCode::PolicyViolation),
        "{events:?}"
    );
}

// La CLI real entrega EndConversation aunque no este en `--tools`. Solo termina la
// conversacion, sin acceso a disco ni red, asi que no detiene la ejecucion.
#[tokio::test]
async fn end_conversation_tool_is_allowed_with_and_without_schema() {
    let dir = workdir("end-conversation");
    for schema in [None, Some("{}".to_string())] {
        let mut req = request(dir.path());
        req.json_schema = schema;
        let events = run_collect(&fake(), req, CancellationToken::new()).await;
        assert!(
            matches!(events.last(), Some(AgentEvent::Completed { .. })),
            "{events:?}"
        );
    }
}

#[tokio::test]
async fn end_conversation_does_not_hide_other_disallowed_tools() {
    let dir = workdir("end-conversation-bash");
    let events = run_collect(&fake(), request(dir.path()), CancellationToken::new()).await;
    let Some(AgentEvent::Error { error }) = events.last() else {
        panic!("{events:?}");
    };
    assert_eq!(error.code, ErrorCode::PolicyViolation);
    assert!(error.message.contains("(Bash)"), "{}", error.message);
}

#[tokio::test]
async fn cancel_terminates_process_group() {
    let dir = workdir("hang");
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        trigger.cancel();
    });
    let started = Instant::now();
    let events = run_collect(&fake(), request(dir.path()), cancel).await;
    assert!(
        matches!(events.last(), Some(AgentEvent::Cancelled)),
        "{events:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_single_terminal(&events);

    let child: i32 = std::fs::read_to_string(dir.path().join(".child-pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!pid_alive(child), "el proceso hijo {child} sigue vivo");
}

#[tokio::test]
async fn timeout_terminates_process_group() {
    let dir = workdir("hang");
    let mut req = request(dir.path());
    req.timeout = Duration::from_millis(600);
    let events = run_collect(&fake(), req, CancellationToken::new()).await;
    assert_eq!(error_code(&events), Some(ErrorCode::Timeout), "{events:?}");
    assert_single_terminal(&events);

    let child: i32 = std::fs::read_to_string(dir.path().join(".child-pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!pid_alive(child), "el proceso hijo {child} sigue vivo");
}

#[tokio::test]
async fn exit_without_result_reports_stderr() {
    let dir = workdir("no-result");
    let events = run_collect(&fake(), request(dir.path()), CancellationToken::new()).await;
    assert_eq!(
        error_code(&events),
        Some(ErrorCode::ExternalCommandFailed),
        "{events:?}"
    );
    let AgentEvent::Error { error } = events.last().unwrap() else {
        unreachable!()
    };
    assert!(error.message.contains("algo exploto"), "{}", error.message);
    assert_single_terminal(&events);
}

#[tokio::test]
async fn noise_lines_are_ignored() {
    let dir = workdir("noise");
    let events = run_collect(&fake(), request(dir.path()), CancellationToken::new()).await;
    assert!(
        matches!(events.last(), Some(AgentEvent::Completed { text, .. }) if text == "ok"),
        "{events:?}"
    );
    assert_single_terminal(&events);
}

#[tokio::test]
async fn giant_line_is_rejected() {
    let dir = workdir("giant");
    let started = Instant::now();
    let events = run_collect(&fake(), request(dir.path()), CancellationToken::new()).await;
    assert_eq!(
        error_code(&events),
        Some(ErrorCode::OutputTooLarge),
        "{events:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_single_terminal(&events);
}

#[tokio::test]
async fn invalid_workdir_does_not_spawn() {
    for bad in [
        PathBuf::from("relativo/dir"),
        PathBuf::from("/no/existe/reviewlens-xyz"),
    ] {
        let req = RunRequest {
            workdir: bad.clone(),
            ..request(Path::new("/tmp"))
        };
        let events = run_collect(&fake(), req, CancellationToken::new()).await;
        assert_eq!(
            error_code(&events),
            Some(ErrorCode::InvalidInput),
            "{bad:?}: {events:?}"
        );
        assert_single_terminal(&events);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, AgentEvent::Started { .. }))
        );
    }
}

#[tokio::test]
async fn structured_output_is_returned() {
    let dir = workdir("structured");
    let mut req = request(dir.path());
    req.json_schema = Some(r#"{"type":"object"}"#.into());
    let events = run_collect(&fake(), req, CancellationToken::new()).await;
    let Some(AgentEvent::Completed {
        structured: Some(value),
        ..
    }) = events.last()
    else {
        panic!("{events:?}");
    };
    assert_eq!(value["blocks"][0]["id"], "b1");
    assert!(read_lines(dir.path(), ".args").contains(&"--json-schema".to_string()));
}

#[tokio::test]
async fn permission_denials_are_reported_before_terminal() {
    let dir = workdir("denials");
    let events = run_collect(&fake(), request(dir.path()), CancellationToken::new()).await;
    let denied: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::ToolStatus {
                tool, denied: true, ..
            } => Some(tool.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(denied, ["Write", "Read"], "{events:?}");
    assert!(matches!(events.last(), Some(AgentEvent::Completed { .. })));
    assert_single_terminal(&events);
}
