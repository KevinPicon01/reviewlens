//! Ejecucion acotada de procesos externos: sin shell, stdin solo explicito, con timeout y con
//! limite de bytes en stdout y stderr, leidos en paralelo.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use reviewlens_core::{AppError, ErrorCode};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub timeout: Duration,
    pub max_stdout: usize,
    pub max_stderr: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            max_stdout: 1024 * 1024,
            max_stderr: 64 * 1024,
        }
    }
}

#[derive(Debug)]
pub struct CommandOutput {
    pub success: bool,
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl CommandOutput {
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim().to_string()
    }

    pub fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).trim().to_string()
    }
}

/// Ejecuta `program` con `args` y espera su salida respetando `limits`.
///
/// El proceso hereda el entorno del usuario (gh necesita su configuracion para
/// autenticarse) y corre en su propio grupo de procesos. Al exceder el timeout o el
/// limite de salida se termina el proceso. Para procesos con descendientes de larga
/// duracion (agentes), usar el adaptador correspondiente, que termina el grupo completo.
pub async fn run(program: &Path, args: &[&str], limits: Limits) -> Result<CommandOutput, AppError> {
    run_with(program, args, None, None, limits).await
}

/// Como [`run`], con entorno exacto (`env`, que reemplaza al heredado) y directorio de
/// trabajo opcionales.
pub async fn run_with(
    program: &Path,
    args: &[&str],
    env: Option<&[(String, String)]>,
    cwd: Option<&Path>,
    limits: Limits,
) -> Result<CommandOutput, AppError> {
    run_input(program, args, env, cwd, None, limits).await
}

/// Como `run_with`, entregando `input` por stdin (por ejemplo, JSON para `gh api --input -`).
pub async fn run_input(
    program: &Path,
    args: &[&str],
    env: Option<&[(String, String)]>,
    cwd: Option<&Path>,
    input: Option<&[u8]>,
    limits: Limits,
) -> Result<CommandOutput, AppError> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    match env {
        Some(vars) => {
            command.env_clear().envs(vars.iter().map(|(k, v)| (k, v)));
        }
        None => {
            command
                .env("NO_COLOR", "1")
                .env("GH_PROMPT_DISABLED", "1")
                .env("GH_NO_UPDATE_NOTIFIER", "1")
                // git: sin prompts de credenciales y sin tomar locks opcionales del repo.
                .env("GIT_TERMINAL_PROMPT", "0")
                .env("GIT_OPTIONAL_LOCKS", "0");
        }
    }
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    #[cfg(unix)]
    command.process_group(0);

    let name = program
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Una ruta que no existe se informa antes de lanzar: con algunos emuladores (Docker con
    // otra arquitectura) el spawn no falla y el proceso termina con codigo 127.
    if program.parent().is_some_and(|p| !p.as_os_str().is_empty()) && !program.exists() {
        return Err(AppError::new(
            ErrorCode::ToolNotFound,
            format!(
                "No se pudo ejecutar {name}: no existe {}",
                program.display()
            ),
        ));
    }
    let mut child = command.spawn().map_err(|e| {
        let code = if e.kind() == std::io::ErrorKind::NotFound {
            ErrorCode::ToolNotFound
        } else {
            ErrorCode::ExternalCommandFailed
        };
        AppError::new(code, format!("No se pudo ejecutar {name}: {e}"))
    })?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| internal("stdout no disponible"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| internal("stderr no disponible"))?;

    let stdin = child.stdin.take();
    let write_input = async move {
        if let (Some(mut pipe), Some(bytes)) = (stdin, input) {
            pipe.write_all(bytes).await?;
            pipe.shutdown().await?;
        }
        Ok::<(), std::io::Error>(())
    };
    let streams = tokio::time::timeout(limits.timeout, async {
        tokio::try_join!(
            write_input,
            read_limited(stdout, limits.max_stdout),
            read_limited(stderr, limits.max_stderr)
        )
    })
    .await;

    let ((), (stdout, stdout_overflow), (stderr, stderr_overflow)) = match streams {
        Err(_) => {
            terminate(&mut child).await;
            return Err(AppError::new(
                ErrorCode::Timeout,
                format!("{name} no respondio en {} s.", limits.timeout.as_secs()),
            ));
        }
        Ok(Err(e)) => {
            terminate(&mut child).await;
            return Err(AppError::new(
                ErrorCode::ExternalCommandFailed,
                format!("Error leyendo la salida de {name}: {e}"),
            ));
        }
        Ok(Ok(streams)) => streams,
    };

    if stdout_overflow || stderr_overflow {
        terminate(&mut child).await;
        return Err(AppError::new(
            ErrorCode::OutputTooLarge,
            format!(
                "La salida de {name} supera el limite de {} bytes.",
                limits.max_stdout
            ),
        ));
    }

    let status = match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
        Ok(Ok(status)) => status,
        Ok(Err(e)) => {
            return Err(AppError::new(
                ErrorCode::ExternalCommandFailed,
                e.to_string(),
            ));
        }
        Err(_) => {
            terminate(&mut child).await;
            return Err(AppError::new(
                ErrorCode::Timeout,
                format!("{name} no termino tras cerrar su salida."),
            ));
        }
    };

    Ok(CommandOutput {
        success: status.success(),
        code: status.code(),
        stdout,
        stderr,
    })
}

async fn terminate(child: &mut tokio::process::Child) {
    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
}

/// Lee hasta `max` bytes. Devuelve `true` si el flujo tenia mas datos.
async fn read_limited<R: AsyncRead + Unpin>(
    mut reader: R,
    max: usize,
) -> std::io::Result<(Vec<u8>, bool)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = reader.read(&mut chunk).await?;
        if n == 0 {
            return Ok((buf, false));
        }
        if buf.len() + n > max {
            buf.extend_from_slice(&chunk[..max - buf.len()]);
            return Ok((buf, true));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

fn internal(msg: &str) -> AppError {
    AppError::new(ErrorCode::Internal, msg)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn limits(timeout_ms: u64, max: usize) -> Limits {
        Limits {
            timeout: Duration::from_millis(timeout_ms),
            max_stdout: max,
            max_stderr: max,
        }
    }

    #[tokio::test]
    async fn captures_stdout_and_exit_status() {
        let out = run(
            Path::new("/bin/echo"),
            &["hola", "mundo"],
            limits(5000, 1024),
        )
        .await
        .unwrap();
        assert!(out.success);
        assert_eq!(out.stdout_text(), "hola mundo");
    }

    #[tokio::test]
    async fn arguments_are_not_interpreted_by_a_shell() {
        let out = run(
            Path::new("/bin/echo"),
            &["$(whoami); rm -rf /"],
            limits(5000, 1024),
        )
        .await
        .unwrap();
        assert_eq!(out.stdout_text(), "$(whoami); rm -rf /");
    }

    #[tokio::test]
    async fn reports_non_zero_exit() {
        let out = run(Path::new("/usr/bin/false"), &[], limits(5000, 1024))
            .await
            .unwrap();
        assert!(!out.success);
    }

    #[tokio::test]
    async fn times_out() {
        let err = run(Path::new("/bin/sleep"), &["5"], limits(200, 1024))
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Timeout);
    }

    #[tokio::test]
    async fn limits_output() {
        let err = run(Path::new("/usr/bin/yes"), &[], limits(5000, 4096))
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::OutputTooLarge);
    }

    #[tokio::test]
    async fn missing_program_is_tool_not_found() {
        let err = run(Path::new("/nonexistent/tool"), &[], limits(1000, 1024))
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::ToolNotFound);
    }
}
