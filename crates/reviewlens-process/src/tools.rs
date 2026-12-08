//! Resolucion de ejecutables externos.
//!
//! Una app grafica de macOS no hereda el PATH de la terminal, asi que ademas del PATH
//! se revisan las ubicaciones habituales de Homebrew y de instaladores de usuario.

use std::path::{Path, PathBuf};
use std::time::Duration;

use reviewlens_core::ToolStatus;

use crate::exec::{self, Limits};

const SYSTEM_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"];
const HOME_DIRS: &[&str] = &[".local/bin", ".cargo/bin", ".npm-global/bin", ".bun/bin"];

/// Busca un ejecutable por nombre simple (sin `/`). Devuelve su ruta absoluta.
pub fn resolve(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') {
        return None;
    }
    candidate_dirs()
        .into_iter()
        .map(|dir| dir.join(name))
        .find(|p| is_executable(p))
}

fn candidate_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| {
            std::env::split_paths(&p)
                .filter(|d| d.is_absolute())
                .collect()
        })
        .unwrap_or_default();
    dirs.extend(SYSTEM_DIRS.iter().map(PathBuf::from));
    if let Some(home) = std::env::var_os("HOME") {
        dirs.extend(HOME_DIRS.iter().map(|d| Path::new(&home).join(d)));
    }
    dirs
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// Resuelve la herramienta y ejecuta `version_args` para informar su version.
pub async fn probe(name: &str, version_args: &[&str], install_hint: &str) -> ToolStatus {
    probe_path(name, resolve(name), version_args, install_hint).await
}

/// Igual que `probe`, con la ruta ya resuelta (o ausente).
pub async fn probe_path(
    name: &str,
    path: Option<PathBuf>,
    version_args: &[&str],
    install_hint: &str,
) -> ToolStatus {
    let Some(path) = path else {
        return ToolStatus {
            name: name.to_string(),
            found: false,
            path: None,
            version: None,
            detail: Some(install_hint.to_string()),
        };
    };

    let limits = Limits {
        timeout: Duration::from_secs(10),
        ..Limits::default()
    };
    let (version, detail) = match exec::run(&path, version_args, limits).await {
        Ok(out) if out.success => (out.stdout_text().lines().next().map(str::to_string), None),
        Ok(out) => (
            None,
            Some(format!(
                "Responde con error: {}",
                first_line(&out.stderr_text())
            )),
        ),
        Err(e) => (None, Some(e.message)),
    };

    ToolStatus {
        name: name.to_string(),
        found: true,
        path: Some(path.display().to_string()),
        version,
        detail,
    }
}

pub fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn resolves_system_binaries_and_rejects_paths() {
        assert!(resolve("sh").is_some());
        assert!(resolve("/bin/sh").is_none());
        assert!(resolve("../sh").is_none());
        assert!(resolve("").is_none());
        assert!(resolve("definitely-not-a-real-tool-xyz").is_none());
    }

    #[tokio::test]
    async fn probe_reports_missing_tool_with_hint() {
        let status = probe(
            "definitely-not-a-real-tool-xyz",
            &["--version"],
            "Instala X",
        )
        .await;
        assert!(!status.found);
        assert_eq!(status.detail.as_deref(), Some("Instala X"));
    }
}
