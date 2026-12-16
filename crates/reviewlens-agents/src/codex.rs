//! Adaptador de Codex CLI en modo de solo lectura.
//!
//! Controles nativos que usa (verificados con la version 0.177.4 y `codex sandbox`):
//! - Perfil de permisos propio (`default_permissions`): solo lectura del directorio de
//!   trabajo y de lo minimo del sistema; `/tmp` y el resto del disco quedan bloqueados,
//!   sin escritura ni red.
//! - `approval_policy="never"`: lo que el sandbox bloquea vuelve al modelo como error, nunca
//!   como pregunta.
//! - `--ignore-user-config` y `--ignore-rules`: sin MCP, perfiles ni reglas del usuario.
//! - Funciones que exceden la lectura apagadas: conectores, navegador, uso del computador,
//!   plugins, hooks, subagentes e imagenes.
//! - `--ephemeral`: no guarda la sesion. Entorno minimo, sin credenciales de Git ni GitHub.
//!
//! Ademas, el adaptador detiene la ejecucion si aparece un item que no sea lectura
//! (cambios de archivos, herramientas MCP, busqueda web).

use std::path::{Path, PathBuf};
use std::time::Duration;

use reviewlens_core::{AgentEvent, AppError, ErrorCode};
use reviewlens_process::exec::{self, Limits};
use reviewlens_process::tools;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::claude_code::{ProbeStatus, RunRequest};
use crate::process::{self as proc, CommandSpec, Outcome, error};

pub const AUTH_MESSAGE: &str =
    "Codex no tiene una sesion valida. Ejecuta `codex login` en la terminal.";

const INSTALL_HINT: &str = "Instala Codex CLI (npm install -g @openai/codex) y verifica que `codex --version` funcione en la terminal.";

const PROFILE: &str = "reviewlens";

/// Lectura del directorio de trabajo y lo minimo del sistema; `/tmp` bloqueado aunque el
/// minimo de la plataforma lo incluya. En macOS `/tmp` es un enlace a `/private/tmp`.
#[cfg(target_os = "macos")]
const FILESYSTEM: &str = r#"{":minimal"="read",":workspace_roots"="read",":tmpdir"="none","/tmp"="none","/private/tmp"="none"}"#;
#[cfg(not(target_os = "macos"))]
const FILESYSTEM: &str =
    r#"{":minimal"="read",":workspace_roots"="read",":tmpdir"="none","/tmp"="none"}"#;

const DISABLED_FEATURES: &[&str] = &[
    "apps",
    "browser_use",
    "browser_use_external",
    "computer_use",
    "in_app_browser",
    "image_generation",
    "multi_agent",
    "plugins",
    "hooks",
];

/// Items de la salida que corresponden a leer y responder. Cualquier otro detiene la ejecucion.
const READ_ONLY_ITEMS: &[&str] = &[
    "agent_message",
    "reasoning",
    "command_execution",
    "todo_list",
    "error",
];

const FIXED_PATH: &str = "/usr/bin:/bin";

const ENV_ALLOWED: &[&str] = &[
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
];
const ENV_ALLOWED_PREFIXES: &[&str] = &["LC_", "OPENAI_"];

#[derive(Debug, Clone)]
pub struct Codex {
    executable: PathBuf,
    model: Option<String>,
}

impl Codex {
    pub fn locate() -> Option<Self> {
        tools::resolve("codex").map(Self::with_executable)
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

    /// Invocacion exacta. `schema_file` es la ruta del esquema estricto ya escrito.
    pub fn command_spec(
        &self,
        req: &RunRequest,
        host_env: &[(String, String)],
        schema_file: Option<&Path>,
    ) -> CommandSpec {
        let mut args: Vec<String> = vec![
            "exec".into(),
            "--json".into(),
            "--ephemeral".into(),
            "--ignore-user-config".into(),
            "--ignore-rules".into(),
            "--skip-git-repo-check".into(),
            "-c".into(),
            "approval_policy=\"never\"".into(),
            "-c".into(),
            format!("default_permissions=\"{PROFILE}\""),
            "-c".into(),
            format!("permissions.{PROFILE}.filesystem={FILESYSTEM}"),
        ];
        for feature in DISABLED_FEATURES {
            args.extend(["--disable".to_string(), feature.to_string()]);
        }
        if let Some(model) = &self.model {
            args.extend(["--model".to_string(), model.clone()]);
        }
        if let Some(file) = schema_file {
            args.extend(["--output-schema".to_string(), file.display().to_string()]);
        }
        args.extend([
            "-C".to_string(),
            req.workdir.display().to_string(),
            "-".to_string(),
        ]);

        CommandSpec {
            program: self.executable.clone(),
            args,
            env: self.env(host_env),
            stdin: req.prompt.clone(),
            cwd: req.workdir.clone(),
        }
    }

    /// Codex instalado con npm es un script de node: su carpeta va primero en PATH para
    /// que `env node` lo encuentre.
    fn env(&self, host: &[(String, String)]) -> Vec<(String, String)> {
        let path = match self.executable.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => format!("{}:{FIXED_PATH}", dir.display()),
            _ => FIXED_PATH.to_string(),
        };
        proc::filter_env(host, ENV_ALLOWED, ENV_ALLOWED_PREFIXES, path)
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
        // El esquema va en un archivo temporal fuera de la vista del agente.
        let schema_file = match &req.json_schema {
            Some(schema) => match write_schema(schema) {
                Ok(file) => Some(file),
                Err(e) => return AgentEvent::Error { error: e },
            },
            None => None,
        };
        let spec = self.command_spec(&req, host, schema_file.as_ref().map(|f| f.0.as_path()));
        let mut parser = Parser::new(req.json_schema.is_some());
        let mut parse = |line: &str| parser.parse_line(line);
        match proc::execute(spec, "Codex", req.timeout, &cancel, sink, &mut parse).await {
            Outcome::Terminal(event) => event,
            Outcome::Eof { code, stderr } => {
                if is_auth_error(&stderr) {
                    error(ErrorCode::NotAuthenticated, AUTH_MESSAGE)
                } else {
                    proc::eof_error("Codex", &code, &stderr)
                }
            }
        }
    }

    pub async fn probe(&self) -> ProbeStatus {
        self.probe_in(&std::env::temp_dir()).await
    }

    /// Version y sesion: `codex login status` sale con codigo distinto de 0 sin sesion.
    pub async fn probe_in(&self, dir: &Path) -> ProbeStatus {
        let host: Vec<(String, String)> = std::env::vars().collect();
        let env = self.env(&host);
        let limits = Limits {
            timeout: Duration::from_secs(15),
            ..Limits::default()
        };
        let version = exec::run_with(
            &self.executable,
            &["--version"],
            Some(&env),
            Some(dir),
            limits,
        )
        .await;
        let (version, mut detail) = match version {
            Ok(out) if out.success => (out.stdout_text().lines().next().map(str::to_string), None),
            Ok(out) => (
                None,
                Some(tools::first_line(&out.stderr_text()).to_string()),
            ),
            Err(e) => (None, Some(e.message)),
        };
        let logged_in = exec::run_with(
            &self.executable,
            &["login", "status"],
            Some(&env),
            Some(dir),
            limits,
        )
        .await
        .ok()
        .map(|out| out.success);
        if logged_in == Some(false) {
            detail = Some(AUTH_MESSAGE.to_string());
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

/// Agrega `additionalProperties: false` a cada objeto: Codex exige esquemas estrictos.
pub fn strict_schema(schema: &str) -> Result<String, AppError> {
    let mut value: Value = serde_json::from_str(schema)
        .map_err(|e| AppError::new(ErrorCode::InvalidInput, format!("Esquema invalido: {e}")))?;
    fn walk(v: &mut Value) {
        match v {
            Value::Object(map) => {
                if map.get("type").and_then(Value::as_str) == Some("object") {
                    map.insert("additionalProperties".into(), Value::Bool(false));
                }
                map.values_mut().for_each(walk);
            }
            Value::Array(items) => items.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut value);
    Ok(value.to_string())
}

/// Archivo temporal que se borra al salir de alcance.
struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn write_schema(schema: &str) -> Result<TempFile, AppError> {
    let strict = strict_schema(schema)?;
    let path =
        std::env::temp_dir().join(format!("reviewlens-schema-{}.json", uuid::Uuid::new_v4()));
    std::fs::write(&path, strict).map_err(|e| {
        AppError::new(
            ErrorCode::Internal,
            format!("No se pudo preparar el esquema: {e}"),
        )
    })?;
    Ok(TempFile(path))
}

fn is_auth_error(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("not logged in")
        || lower.contains("sign in again")
        || lower.contains("log out and sign in")
        || lower.contains("401 unauthorized")
        || lower.contains("codex login")
}

/// Interprete del JSONL de `codex exec --json`. Lineas que no son JSON o de tipos
/// desconocidos se ignoran.
struct Parser {
    structured: bool,
    last_message: Option<String>,
    last_error: Option<String>,
}

impl Parser {
    fn new(structured: bool) -> Self {
        Self {
            structured,
            last_message: None,
            last_error: None,
        }
    }

    fn parse_line(&mut self, line: &str) -> Vec<AgentEvent> {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        match value["type"].as_str() {
            Some("item.started") | Some("item.completed") | Some("item.updated") => {
                self.item(&value["item"], value["type"] == "item.completed")
            }
            Some("error") => {
                self.last_error = value["message"].as_str().map(str::to_string);
                Vec::new()
            }
            Some("turn.failed") => {
                let message = value["error"]["message"]
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| self.last_error.clone())
                    .unwrap_or_default();
                vec![AgentEvent::Error {
                    error: classify_error(&message),
                }]
            }
            Some("turn.completed") => vec![self.completed()],
            _ => Vec::new(),
        }
    }

    fn item(&mut self, item: &Value, completed: bool) -> Vec<AgentEvent> {
        let kind = item["type"].as_str().unwrap_or_default();
        if !READ_ONLY_ITEMS.contains(&kind) {
            return vec![error(
                ErrorCode::PolicyViolation,
                format!(
                    "El agente intento una accion no permitida ({kind}). Se detuvo la ejecucion."
                ),
            )];
        }
        match kind {
            "command_execution" if !completed => vec![AgentEvent::ToolStatus {
                tool: "Comando".into(),
                detail: item["command"].as_str().map(command_summary),
                denied: false,
            }],
            "agent_message" if completed => {
                let text = item["text"].as_str().unwrap_or_default().to_string();
                let is_final = item["phase"].as_str().is_none_or(|p| p == "final_answer");
                if !is_final {
                    return Vec::new();
                }
                self.last_message = Some(text.clone());
                if self.structured {
                    Vec::new()
                } else {
                    vec![AgentEvent::TextDelta { text }]
                }
            }
            _ => Vec::new(),
        }
    }

    fn completed(&mut self) -> AgentEvent {
        let text = self.last_message.take().unwrap_or_default();
        let structured = if self.structured {
            serde_json::from_str::<Value>(text.trim())
                .ok()
                .filter(Value::is_object)
        } else {
            None
        };
        AgentEvent::Completed { text, structured }
    }
}

fn classify_error(message: &str) -> AppError {
    if is_auth_error(message) {
        return AppError::new(ErrorCode::NotAuthenticated, AUTH_MESSAGE);
    }
    let detail: String = message.chars().take(300).collect();
    AppError::new(
        ErrorCode::ExternalCommandFailed,
        format!("El agente reporto un error: {detail}"),
    )
}

/// Quita el envoltorio de shell que agrega Codex (`/bin/zsh -lc '...'`).
fn command_summary(command: &str) -> String {
    let inner = [
        "/bin/zsh -lc ",
        "/bin/zsh -c ",
        "/bin/bash -lc ",
        "/bin/bash -c ",
        "bash -lc ",
    ]
    .iter()
    .find_map(|p| command.strip_prefix(p))
    .map(|rest| rest.trim_matches('\''))
    .unwrap_or(command);
    let inner = inner.strip_prefix("set -o pipefail\n").unwrap_or(inner);
    inner.chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_summary_strips_shell_wrapper() {
        assert_eq!(command_summary("/bin/zsh -lc 'cat a.rs'"), "cat a.rs");
        assert_eq!(
            command_summary("/bin/zsh -c 'set -o pipefail\nrg x'"),
            "rg x"
        );
        assert_eq!(command_summary("ls"), "ls");
    }

    #[test]
    fn commentary_is_not_the_final_answer() {
        let mut p = Parser::new(false);
        p.parse_line(r#"{"type":"item.completed","item":{"type":"agent_message","text":"voy","phase":"commentary"}}"#);
        let done = p.parse_line(r#"{"type":"turn.completed"}"#);
        assert!(matches!(&done[0], AgentEvent::Completed { text, .. } if text.is_empty()));
    }
}
