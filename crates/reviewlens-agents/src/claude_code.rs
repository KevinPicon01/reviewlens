//! Adaptador de Claude Code en modo de solo lectura.
//!
//! Controles nativos que usa (verificados en el spike E0 con la version 2.1.211):
//! - `--tools Read,Grep,Glob`: el modelo solo dispone de herramientas de lectura.
//! - `--allowedTools` acotado a `./**`: solo se preaprueba leer dentro del directorio de
//!   trabajo. Una regla sin ruta (`Read`) aprobaria leer cualquier archivo del disco.
//! - `--permission-mode dontAsk`: toda accion no preaprobada se deniega sin preguntar.
//! - `--safe-mode` y `--setting-sources ""`: sin CLAUDE.md, hooks, MCP ni plugins del
//!   usuario, para que la configuracion personal no amplie lo que el agente puede hacer.
//! - Entorno minimo: sin credenciales de Git ni de GitHub.
//!
//! Ademas, el adaptador verifica el evento init y detiene la ejecucion si la CLI reporta
//! herramientas fuera de la lista.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use reviewlens_core::{AgentEvent, AppError, ErrorCode};
use reviewlens_process::exec::{self, Limits};
use reviewlens_process::tools;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};
use tokio_util::sync::CancellationToken;

use crate::stream;

/// Herramientas de solo lectura que se entregan al modelo.
pub const ALLOWED_TOOLS: &[&str] = &["Read", "Grep", "Glob"];

/// Con `--json-schema`, la CLI agrega esta herramienta sintetica: solo entrega la
/// respuesta estructurada, sin acceso a disco ni red.
const STRUCTURED_TOOLS: &[&str] = &["Read", "Grep", "Glob", "StructuredOutput"];

/// Reglas de permiso acotadas al directorio de trabajo. Sin ruta, `Read` preaprueba
/// lecturas en cualquier parte del disco (verificado con la CLI real en 2.1.211).
const SCOPED_ALLOW: &str = "Read(./**),Grep(./**),Glob(./**)";

/// Limite de una linea de stream-json. Una linea mayor indica una salida anomala.
pub const MAX_LINE_BYTES: usize = 1024 * 1024;

const MAX_STDERR_BYTES: usize = 64 * 1024;
const FIXED_PATH: &str = "/usr/bin:/bin";

/// Variables del entorno del usuario que el agente puede recibir: identidad basica,
/// configuracion regional, proxy corporativo y la autenticacion del propio agente.
const ENV_ALLOWED: &[&str] = &[
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "TMPDIR",
    "CLAUDE_CONFIG_DIR",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "AWS_PROFILE",
    "AWS_REGION",
    "CLOUD_ML_REGION",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "NODE_EXTRA_CA_CERTS",
];
const ENV_ALLOWED_PREFIXES: &[&str] = &["LC_", "ANTHROPIC_"];

const INSTALL_HINT: &str =
    "Instala Claude Code y verifica que `claude --version` funcione en la terminal.";

#[derive(Debug, Clone)]
pub struct RunRequest {
    pub prompt: String,
    /// Directorio con la vista del snapshot que el agente puede leer.
    pub workdir: PathBuf,
    pub timeout: Duration,
    /// JSON Schema para salida estructurada (analisis semantico).
    pub json_schema: Option<String>,
}

/// Invocacion exacta del proceso, separada de su ejecucion para poder verificarla.
#[derive(Debug, Clone)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub stdin: String,
    pub cwd: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ProbeStatus {
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub logged_in: Option<bool>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ClaudeCode {
    executable: PathBuf,
    model: Option<String>,
}

impl ClaudeCode {
    pub fn locate() -> Option<Self> {
        tools::resolve("claude").map(Self::with_executable)
    }

    pub fn with_executable(executable: PathBuf) -> Self {
        Self {
            executable,
            model: None,
        }
    }

    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    pub fn install_hint() -> &'static str {
        INSTALL_HINT
    }

    pub fn command_spec(&self, req: &RunRequest, host_env: &[(String, String)]) -> CommandSpec {
        let mut args: Vec<String> = [
            "-p",
            "--safe-mode",
            "--tools",
            "Read,Grep,Glob",
            "--allowedTools",
            SCOPED_ALLOW,
            "--permission-mode",
            "dontAsk",
            "--no-session-persistence",
            "--setting-sources",
            "",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        if let Some(model) = &self.model {
            args.extend(["--model".to_string(), model.clone()]);
        }
        if let Some(schema) = &req.json_schema {
            args.extend(["--json-schema".to_string(), schema.clone()]);
        }

        CommandSpec {
            program: self.executable.clone(),
            args,
            env: minimal_env(host_env),
            stdin: req.prompt.clone(),
            cwd: req.workdir.clone(),
        }
    }

    /// Ejecuta el agente y entrega cada evento a `sink`. Siempre termina con exactamente
    /// un evento terminal.
    pub async fn run(
        &self,
        req: RunRequest,
        cancel: CancellationToken,
        sink: &mut (dyn FnMut(AgentEvent) + Send),
    ) {
        let host: Vec<(String, String)> = std::env::vars().collect();
        let terminal = self.run_inner(req, cancel, sink, &host).await;
        sink(terminal);
    }

    /// Variante con entorno anfitrion explicito, para pruebas.
    pub async fn run_with_host_env(
        &self,
        req: RunRequest,
        cancel: CancellationToken,
        host: &[(String, String)],
    ) -> Vec<AgentEvent> {
        let mut events = Vec::new();
        let mut sink = |e: AgentEvent| events.push(e);
        let terminal = self.run_inner(req, cancel, &mut sink, host).await;
        events.push(terminal);
        events
    }

    async fn run_inner(
        &self,
        req: RunRequest,
        cancel: CancellationToken,
        sink: &mut (dyn FnMut(AgentEvent) + Send),
        host: &[(String, String)],
    ) -> AgentEvent {
        if !req.workdir.is_absolute() || !req.workdir.is_dir() {
            return error(
                ErrorCode::InvalidInput,
                "El directorio de trabajo del agente no es valido.",
            );
        }
        let timeout = req.timeout;
        let spec = self.command_spec(&req, host);

        let mut child = match spawn(&spec) {
            Ok(child) => child,
            Err(e) => return AgentEvent::Error { error: e },
        };
        sink(AgentEvent::Started {
            id: uuid::Uuid::new_v4().to_string(),
        });

        let pgid = child.id();
        let allowed = if req.json_schema.is_some() {
            STRUCTURED_TOOLS
        } else {
            ALLOWED_TOOLS
        };
        let terminal = drive(&mut child, spec.stdin, timeout, allowed, &cancel, sink).await;
        terminate_group(pgid, &mut child).await;
        terminal
    }

    /// Estado de la CLI: si existe, su version y si tiene sesion valida.
    pub async fn probe(&self) -> ProbeStatus {
        self.probe_in(&std::env::temp_dir()).await
    }

    pub async fn probe_in(&self, dir: &Path) -> ProbeStatus {
        let host: Vec<(String, String)> = std::env::vars().collect();
        let env = minimal_env(&host);
        let limits = Limits {
            timeout: Duration::from_secs(15),
            ..Limits::default()
        };

        let version = run_simple(&self.executable, &["--version"], &env, dir, limits).await;
        // `auth status` sale con codigo 1 cuando no hay sesion, pero igual informa el JSON.
        let auth = exec::run_with(
            &self.executable,
            &["auth", "status"],
            Some(&env),
            Some(dir),
            limits,
        )
        .await;

        let (version, mut detail) = match version {
            Ok(text) => (text.lines().next().map(str::to_string), None),
            Err(e) => (None, Some(e.message)),
        };
        let logged_in = auth
            .ok()
            .and_then(|out| serde_json::from_slice::<serde_json::Value>(&out.stdout).ok())
            .and_then(|v| v["loggedIn"].as_bool());
        if logged_in == Some(false) {
            detail = Some(stream::AUTH_MESSAGE.to_string());
        }

        ProbeStatus {
            found: true,
            path: Some(self.executable.display().to_string()),
            version,
            logged_in,
            detail,
        }
    }
}

/// Filtra el entorno anfitrion a la lista permitida y fija PATH.
fn minimal_env(host: &[(String, String)]) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = host
        .iter()
        .filter(|(k, _)| {
            ENV_ALLOWED.contains(&k.as_str())
                || ENV_ALLOWED_PREFIXES.iter().any(|p| k.starts_with(p))
        })
        .cloned()
        .collect();
    env.push(("PATH".to_string(), FIXED_PATH.to_string()));
    env
}

fn spawn(spec: &CommandSpec) -> Result<Child, AppError> {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .env_clear()
        .envs(spec.env.iter().map(|(k, v)| (k, v)))
        .current_dir(&spec.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);

    command.spawn().map_err(|e| {
        let code = if e.kind() == std::io::ErrorKind::NotFound {
            ErrorCode::ToolNotFound
        } else {
            ErrorCode::ExternalCommandFailed
        };
        AppError::new(code, format!("No se pudo iniciar Claude Code: {e}"))
    })
}

async fn drive(
    child: &mut Child,
    prompt: String,
    timeout: Duration,
    allowed_tools: &[&str],
    cancel: &CancellationToken,
    sink: &mut (dyn FnMut(AgentEvent) + Send),
) -> AgentEvent {
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return error(
            ErrorCode::Internal,
            "No se pudieron abrir los flujos del proceso.",
        );
    };

    // El prompt se escribe en paralelo para no bloquearse si el proceso no lo consume.
    tokio::spawn(async move {
        let _ = stdin.write_all(prompt.as_bytes()).await;
        let _ = stdin.shutdown().await;
    });
    let stderr_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        let _ = stderr
            .take(MAX_STDERR_BYTES as u64)
            .read_to_end(&mut buf)
            .await;
        String::from_utf8_lossy(&buf).into_owned()
    });

    let deadline = tokio::time::Instant::now() + timeout;
    let mut reader = BufReader::new(stdout);
    let mut line = Vec::new();

    loop {
        line.clear();
        let read = tokio::select! {
            _ = cancel.cancelled() => return AgentEvent::Cancelled,
            _ = tokio::time::sleep_until(deadline) => {
                return error(ErrorCode::Timeout, format!("El agente no termino en {} s.", timeout.as_secs()));
            }
            read = read_line_limited(&mut reader, &mut line) => read,
        };

        match read {
            Ok(LineRead::Line) => {
                let text = String::from_utf8_lossy(&line);
                for event in stream::parse_line(&text, allowed_tools) {
                    if event.is_terminal() {
                        return event;
                    }
                    sink(event);
                }
            }
            Ok(LineRead::TooLong) => {
                return error(
                    ErrorCode::OutputTooLarge,
                    "El agente produjo una linea de salida demasiado grande.",
                );
            }
            Ok(LineRead::Eof) => break,
            Err(e) => {
                return error(
                    ErrorCode::ExternalCommandFailed,
                    format!("Error leyendo al agente: {e}"),
                );
            }
        }
    }

    // Fin de la salida sin evento result.
    let status = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
    let stderr = tokio::time::timeout(Duration::from_secs(2), stderr_task)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    let code = match status {
        Ok(Ok(s)) => s
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "senal".into()),
        _ => "desconocido".into(),
    };
    let first: String = tools::first_line(stderr.trim()).chars().take(300).collect();
    error(
        ErrorCode::ExternalCommandFailed,
        format!("Claude Code termino sin resultado (codigo {code}). {first}")
            .trim()
            .to_string(),
    )
}

enum LineRead {
    Line,
    TooLong,
    Eof,
}

/// Lee una linea (sin el `\n`) acumulando en `buf`, con limite de bytes. Es seguro
/// cancelarla: lo leido queda en `buf` y en el buffer interno del lector.
async fn read_line_limited(
    reader: &mut BufReader<ChildStdout>,
    buf: &mut Vec<u8>,
) -> std::io::Result<LineRead> {
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(if buf.is_empty() {
                LineRead::Eof
            } else {
                LineRead::Line
            });
        }
        if let Some(pos) = available.iter().position(|b| *b == b'\n') {
            buf.extend_from_slice(&available[..pos]);
            reader.consume(pos + 1);
            return Ok(if buf.len() > MAX_LINE_BYTES {
                LineRead::TooLong
            } else {
                LineRead::Line
            });
        }
        let n = available.len();
        buf.extend_from_slice(available);
        reader.consume(n);
        if buf.len() > MAX_LINE_BYTES {
            return Ok(LineRead::TooLong);
        }
    }
}

/// Termina el grupo de procesos completo (el agente y sus descendientes).
async fn terminate_group(pgid: Option<u32>, child: &mut Child) {
    #[cfg(unix)]
    if let Some(pgid) = pgid.and_then(|p| i32::try_from(p).ok()) {
        use nix::sys::signal::{Signal, killpg};
        use nix::unistd::Pid;
        let _ = killpg(Pid::from_raw(pgid), Signal::SIGKILL);
    }
    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
}

async fn run_simple(
    program: &Path,
    args: &[&str],
    env: &[(String, String)],
    cwd: &Path,
    limits: Limits,
) -> Result<String, AppError> {
    let out = exec::run_with(program, args, Some(env), Some(cwd), limits).await?;
    if out.success {
        Ok(out.stdout_text())
    } else {
        Err(AppError::new(
            ErrorCode::ExternalCommandFailed,
            tools::first_line(&out.stderr_text()).to_string(),
        ))
    }
}

fn error(code: ErrorCode, message: impl Into<String>) -> AgentEvent {
    AgentEvent::Error {
        error: AppError::new(code, message),
    }
}
