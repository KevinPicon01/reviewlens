//! Ejecucion comun de una CLI de agente: proceso en su propio grupo, prompt por stdin,
//! lectura de una linea JSON por evento con limite de tamano, cancelacion y tope de tiempo.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use reviewlens_core::{AgentEvent, AppError, ErrorCode};
use reviewlens_process::tools;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};
use tokio_util::sync::CancellationToken;

/// Limite de una linea de salida. Una linea mayor indica una salida anomala.
pub const MAX_LINE_BYTES: usize = 1024 * 1024;

const MAX_STDERR_BYTES: usize = 64 * 1024;

/// Invocacion exacta del proceso, separada de su ejecucion para poder verificarla.
#[derive(Debug, Clone)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub stdin: String,
    pub cwd: PathBuf,
}

/// Como termino la lectura de la salida.
pub enum Outcome {
    /// El interprete entrego un evento terminal.
    Terminal(AgentEvent),
    /// La salida termino sin evento terminal.
    Eof { code: String, stderr: String },
}

/// Filtra el entorno anfitrion a la lista permitida y fija PATH.
pub fn filter_env(
    host: &[(String, String)],
    allowed: &[&str],
    prefixes: &[&str],
    path: String,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = host
        .iter()
        .filter(|(k, _)| allowed.contains(&k.as_str()) || prefixes.iter().any(|p| k.starts_with(p)))
        .cloned()
        .collect();
    env.push(("PATH".to_string(), path));
    env
}

/// Lanza el proceso, entrega cada evento a `sink` y devuelve el terminal o el fin de la
/// salida. Siempre termina el grupo de procesos completo.
pub async fn execute(
    spec: CommandSpec,
    agent_name: &str,
    timeout: Duration,
    cancel: &CancellationToken,
    sink: &mut (dyn FnMut(AgentEvent) + Send),
    parse: &mut (dyn FnMut(&str) -> Vec<AgentEvent> + Send),
) -> Outcome {
    let mut child = match spawn(&spec, agent_name) {
        Ok(child) => child,
        Err(e) => return Outcome::Terminal(AgentEvent::Error { error: e }),
    };
    sink(AgentEvent::Started {
        id: uuid::Uuid::new_v4().to_string(),
    });
    let pgid = child.id();
    let outcome = drive(&mut child, spec.stdin, timeout, cancel, sink, parse).await;
    terminate_group(pgid, &mut child).await;
    outcome
}

fn spawn(spec: &CommandSpec, agent_name: &str) -> Result<Child, AppError> {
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
        AppError::new(code, format!("No se pudo iniciar {agent_name}: {e}"))
    })
}

async fn drive(
    child: &mut Child,
    prompt: String,
    timeout: Duration,
    cancel: &CancellationToken,
    sink: &mut (dyn FnMut(AgentEvent) + Send),
    parse: &mut (dyn FnMut(&str) -> Vec<AgentEvent> + Send),
) -> Outcome {
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Outcome::Terminal(error(
            ErrorCode::Internal,
            "No se pudieron abrir los flujos del proceso.",
        ));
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
            _ = cancel.cancelled() => return Outcome::Terminal(AgentEvent::Cancelled),
            _ = tokio::time::sleep_until(deadline) => {
                return Outcome::Terminal(error(ErrorCode::Timeout, format!("El agente no termino en {} s.", timeout.as_secs())));
            }
            read = read_line_limited(&mut reader, &mut line) => read,
        };

        match read {
            Ok(LineRead::Line) => {
                let text = String::from_utf8_lossy(&line);
                for event in parse(&text) {
                    if event.is_terminal() {
                        return Outcome::Terminal(event);
                    }
                    sink(event);
                }
            }
            Ok(LineRead::TooLong) => {
                return Outcome::Terminal(error(
                    ErrorCode::OutputTooLarge,
                    "El agente produjo una linea de salida demasiado grande.",
                ));
            }
            Ok(LineRead::Eof) => break,
            Err(e) => {
                return Outcome::Terminal(error(
                    ErrorCode::ExternalCommandFailed,
                    format!("Error leyendo al agente: {e}"),
                ));
            }
        }
    }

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
    Outcome::Eof { code, stderr }
}

/// Error estandar cuando la salida termina sin resultado.
pub fn eof_error(agent_name: &str, code: &str, stderr: &str) -> AgentEvent {
    let first: String = tools::first_line(stderr.trim()).chars().take(300).collect();
    error(
        ErrorCode::ExternalCommandFailed,
        format!("{agent_name} termino sin resultado (codigo {code}). {first}")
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

pub fn error(code: ErrorCode, message: impl Into<String>) -> AgentEvent {
    AgentEvent::Error {
        error: AppError::new(code, message),
    }
}
