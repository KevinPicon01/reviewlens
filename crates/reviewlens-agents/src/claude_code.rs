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
use std::time::Duration;

use reviewlens_core::{AgentEvent, AppError, ErrorCode};
use reviewlens_process::exec::{self, Limits};
use reviewlens_process::tools;
use tokio_util::sync::CancellationToken;

use crate::process::{self as proc, Outcome, error};
pub use crate::process::{CommandSpec, MAX_LINE_BYTES};
use crate::stream;

/// Herramientas de solo lectura que se entregan al modelo.
pub const ALLOWED_TOOLS: &[&str] = &["Read", "Grep", "Glob"];

/// Con `--json-schema`, la CLI agrega esta herramienta sintetica: solo entrega la
/// respuesta estructurada, sin acceso a disco ni red.
const STRUCTURED_TOOLS: &[&str] = &["Read", "Grep", "Glob", "StructuredOutput"];

/// Reglas de permiso acotadas al directorio de trabajo. Sin ruta, `Read` preaprueba
/// lecturas en cualquier parte del disco (verificado con la CLI real en 2.1.211).
const SCOPED_ALLOW: &str = "Read(./**),Grep(./**),Glob(./**)";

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
    "CLAUDE_CODE_OAUTH_TOKEN",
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
        let allowed = if req.json_schema.is_some() {
            STRUCTURED_TOOLS
        } else {
            ALLOWED_TOOLS
        };
        let mut parse = |line: &str| stream::parse_line(line, allowed);
        match proc::execute(spec, "Claude Code", timeout, &cancel, sink, &mut parse).await {
            Outcome::Terminal(event) => event,
            Outcome::Eof { code, stderr } => proc::eof_error("Claude Code", &code, &stderr),
        }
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
    proc::filter_env(
        host,
        ENV_ALLOWED,
        ENV_ALLOWED_PREFIXES,
        FIXED_PATH.to_string(),
    )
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
