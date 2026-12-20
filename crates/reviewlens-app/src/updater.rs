//! Actualizacion automatica desde la copia del repo con la que se compilo la app.
//!
//! Cada cierto tiempo la app trae `origin/main`. Si avanzo, hace fast-forward de la copia,
//! compila e instala la version nueva; quien la llama reinicia la app cuando no hay trabajo en
//! curso. Nunca toca una copia en la que alguien trabaja: otra rama, cambios sin guardar o
//! commits locales que no estan en `origin/main`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use reviewlens_core::{AppError, ErrorCode};
use reviewlens_github::exec::{self, CommandOutput, Limits};
use reviewlens_github::tools;

const BRANCH: &str = "main";
const SYSTEM_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
const MAC_BUNDLE: &str = "target/release/bundle/macos/ReviewLens.app";

/// Estado de la copia del repo despues de traer `origin/main`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoState {
    /// Rama actual; `None` con HEAD separado.
    pub branch: Option<String>,
    /// Cambios sin guardar en archivos versionados.
    pub dirty: bool,
    pub head: String,
    pub remote: String,
    /// `head` es ancestro de `remote`: se puede avanzar sin mezclar.
    pub fast_forward: bool,
    /// Commit con el que se compilo la app que esta corriendo.
    pub built: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    UpToDate,
    /// No se actualiza, con el motivo.
    Skip(String),
    /// Compilar `to`; con `merge`, antes avanzar la copia hasta ahi.
    Update {
        merge: bool,
        to: String,
    },
}

pub fn decide(state: &RepoState) -> Decision {
    if state.built == state.remote {
        return Decision::UpToDate;
    }
    if state.branch.as_deref() != Some(BRANCH) {
        return Decision::Skip(format!("la copia del repo no esta en {BRANCH}"));
    }
    if state.dirty {
        return Decision::Skip("la copia del repo tiene cambios sin guardar".into());
    }
    if state.head == state.remote {
        return Decision::Update {
            merge: false,
            to: state.remote.clone(),
        };
    }
    if !state.fast_forward {
        return Decision::Skip(format!(
            "{BRANCH} local tiene commits que no estan en origin/{BRANCH}"
        ));
    }
    Decision::Update {
        merge: true,
        to: state.remote.clone(),
    }
}

/// Que hay que reemplazar para instalar la version nueva.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallTarget {
    /// El build ya escribe el ejecutable que corre (bundle o binario dentro de la copia).
    InPlace,
    /// Bundle de macOS copiado fuera de la copia, por ejemplo en /Applications.
    Bundle(PathBuf),
}

/// `None` cuando la app no se puede actualizar sola (por ejemplo, instalada con un .deb).
pub fn install_target(exe: &Path, repo: &Path) -> Option<InstallTarget> {
    if exe.starts_with(repo.join("target")) {
        return Some(InstallTarget::InPlace);
    }
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(|bundle| InstallTarget::Bundle(bundle.to_path_buf()))
}

/// PATH para compilar: las carpetas de las herramientas, sin repetir, y luego las del sistema.
pub fn build_path(tool_paths: &[PathBuf]) -> String {
    let mut dirs: Vec<String> = Vec::new();
    for dir in tool_paths.iter().filter_map(|p| p.parent()) {
        let dir = dir.display().to_string();
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs.push(SYSTEM_PATH.to_string());
    dirs.join(":")
}

fn failed(message: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::ExternalCommandFailed, message)
}

fn tool(name: &str) -> Result<PathBuf, AppError> {
    tools::resolve(name).ok_or_else(|| {
        AppError::new(
            ErrorCode::ToolNotFound,
            format!("No se encontro {name} para actualizar la app."),
        )
    })
}

/// Reemplaza `installed` por una copia de `new`. Copia primero junto al destino y solo entonces
/// cambia uno por otro; si algo falla, la app instalada queda como estaba.
pub async fn replace_bundle(new: &Path, installed: &Path) -> Result<(), AppError> {
    if !new.is_dir() {
        return Err(failed(format!("No existe {}", new.display())));
    }
    let parent = installed
        .parent()
        .ok_or_else(|| failed("Ruta de instalacion invalida."))?;
    let stamp = std::process::id();
    let staged = parent.join(format!(".reviewlens-update-{stamp}.app"));
    let previous = parent.join(format!(".reviewlens-previous-{stamp}.app"));
    let _ = std::fs::remove_dir_all(&staged);
    let ditto = tool("ditto")?;
    let new_s = new.display().to_string();
    let staged_s = staged.display().to_string();
    let out = exec::run(&ditto, &[&new_s, &staged_s], Limits::default()).await;
    if !matches!(&out, Ok(o) if o.success) {
        let _ = std::fs::remove_dir_all(&staged);
        return Err(failed("No se pudo copiar la version nueva."));
    }
    let had_previous = installed.exists();
    if had_previous && let Err(e) = std::fs::rename(installed, &previous) {
        let _ = std::fs::remove_dir_all(&staged);
        return Err(failed(format!("No se pudo reemplazar la app: {e}")));
    }
    if let Err(e) = std::fs::rename(&staged, installed) {
        if had_previous {
            let _ = std::fs::rename(&previous, installed);
        }
        let _ = std::fs::remove_dir_all(&staged);
        return Err(failed(format!("No se pudo instalar la version nueva: {e}")));
    }
    let _ = std::fs::remove_dir_all(&previous);
    Ok(())
}

struct Git {
    git: PathBuf,
    repo: String,
}

impl Git {
    async fn run(&self, args: &[&str], timeout: u64) -> Result<CommandOutput, AppError> {
        let mut full = vec!["-C", self.repo.as_str()];
        full.extend_from_slice(args);
        exec::run(
            &self.git,
            &full,
            Limits {
                timeout: Duration::from_secs(timeout),
                ..Limits::default()
            },
        )
        .await
    }

    async fn text(&self, args: &[&str]) -> Result<String, AppError> {
        let out = self.run(args, 30).await?;
        if !out.success {
            return Err(failed(format!(
                "git {}: {}",
                args.join(" "),
                tools::first_line(&out.stderr_text())
            )));
        }
        Ok(out.stdout_text())
    }
}

/// Trae `origin/main` (sin pedir credenciales) y lee el estado de la copia.
pub async fn inspect(repo: &Path, built: &str) -> Result<RepoState, AppError> {
    let git = Git {
        git: tool("git")?,
        repo: repo.display().to_string(),
    };
    let fetch = git
        .run(
            &[
                "-c",
                "credential.helper=",
                "fetch",
                "--quiet",
                "--no-tags",
                "origin",
                BRANCH,
            ],
            90,
        )
        .await?;
    if !fetch.success {
        return Err(failed(format!(
            "No se pudo consultar origin: {}",
            tools::first_line(&fetch.stderr_text())
        )));
    }
    let branch = git.text(&["rev-parse", "--abbrev-ref", "HEAD"]).await?;
    let dirty = !git
        .text(&["status", "--porcelain", "--untracked-files=no"])
        .await?
        .is_empty();
    let head = git.text(&["rev-parse", "HEAD"]).await?;
    let remote = git
        .text(&["rev-parse", &format!("refs/remotes/origin/{BRANCH}")])
        .await?;
    let fast_forward = git
        .run(&["merge-base", "--is-ancestor", &head, &remote], 30)
        .await?
        .success;
    Ok(RepoState {
        branch: (branch != "HEAD").then_some(branch),
        dirty,
        head,
        remote,
        fast_forward,
        built: built.to_string(),
    })
}

/// Avanza la copia si hace falta, compila e instala. Lo que no sea compilar ya quedo
/// validado por [`decide`].
pub async fn apply(repo: &Path, merge: bool, target: &InstallTarget) -> Result<(), AppError> {
    let git = Git {
        git: tool("git")?,
        repo: repo.display().to_string(),
    };
    if merge {
        git.text(&["merge", "--ff-only", "--quiet", &format!("origin/{BRANCH}")])
            .await?;
    }
    let pnpm = tool("pnpm")?;
    let node = tool("node")?;
    let cargo = tool("cargo")?;
    let mut env: Vec<(String, String)> = ["HOME", "USER", "LOGNAME", "LANG", "TMPDIR"]
        .iter()
        .filter_map(|k| std::env::var(k).ok().map(|v| (k.to_string(), v)))
        .collect();
    env.push(("PATH".into(), build_path(&[node, pnpm.clone(), cargo])));
    env.push(("CI".into(), "true".into()));
    let limits = Limits {
        timeout: Duration::from_secs(45 * 60),
        max_stdout: 64 * 1024 * 1024,
        max_stderr: 64 * 1024 * 1024,
    };
    let bundles: &[&str] = if cfg!(target_os = "macos") {
        &["--bundles", "app"]
    } else {
        &["--no-bundle"]
    };
    let mut build = vec!["--filter", "desktop", "tauri", "build"];
    build.extend_from_slice(bundles);
    for (step, args) in [
        ("pnpm install", vec!["install", "--frozen-lockfile"]),
        ("tauri build", build),
    ] {
        let out = exec::run_with(&pnpm, &args, Some(&env), Some(repo), limits).await?;
        if !out.success {
            let stderr = out.stderr_text();
            let last = stderr
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("");
            return Err(failed(format!("Fallo {step}: {last}")));
        }
    }
    if let InstallTarget::Bundle(installed) = target {
        replace_bundle(&repo.join(MAC_BUNDLE), installed).await?;
    }
    Ok(())
}
