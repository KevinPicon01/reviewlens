//! Resolucion de ejecutables externos.
//!
//! Una app grafica de macOS no hereda el PATH de la terminal, asi que ademas del PATH
//! se revisan las ubicaciones habituales de Homebrew y de instaladores de usuario.

use std::path::{Path, PathBuf};
use std::time::Duration;

use reviewlens_core::ToolStatus;

use crate::exec::{self, Limits};

/// Carpetas donde suelen quedar las herramientas. Una app abierta desde el escritorio no
/// hereda el PATH de la terminal, asi que se buscan tambien aqui.
const SYSTEM_DIRS: &[&str] = &[
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "/usr/bin",
    "/bin",
    "/snap/bin",
    "/home/linuxbrew/.linuxbrew/bin",
];
const HOME_DIRS: &[&str] = &[
    ".local/bin",
    ".cargo/bin",
    ".npm-global/bin",
    ".bun/bin",
    ".volta/bin",
    ".linuxbrew/bin",
];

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
        dirs.extend(home_dirs(Path::new(&home)));
    }
    dirs
}

/// Carpetas del usuario, mas la version mas nueva de Node instalada con nvm.
fn home_dirs(home: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = HOME_DIRS.iter().map(|d| home.join(d)).collect();
    let nvm = home.join(".nvm/versions/node");
    let newest = std::fs::read_dir(&nvm)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let version: Vec<u64> = name
                .trim_start_matches('v')
                .split('.')
                .map(|p| p.parse().ok())
                .collect::<Option<_>>()?;
            Some((version, e.path()))
        })
        .max_by(|a, b| a.0.cmp(&b.0));
    if let Some((_, path)) = newest {
        dirs.push(path.join("bin"));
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
    fn home_dirs_include_linux_installs_and_newest_nvm_node() {
        let home = std::env::temp_dir().join(format!("rl-home-{}", std::process::id()));
        for v in ["v18.20.0", "v22.3.0", "v20.11.1"] {
            std::fs::create_dir_all(home.join(".nvm/versions/node").join(v).join("bin")).unwrap();
        }
        let dirs = home_dirs(&home);
        let _ = std::fs::remove_dir_all(&home);
        assert!(dirs.contains(&home.join(".local/bin")));
        assert!(dirs.contains(&home.join(".npm-global/bin")));
        assert!(dirs.contains(&home.join(".linuxbrew/bin")));
        let nvm: Vec<_> = dirs
            .iter()
            .filter(|d| d.starts_with(home.join(".nvm")))
            .collect();
        assert_eq!(nvm, vec![&home.join(".nvm/versions/node/v22.3.0/bin")]);
        assert!(SYSTEM_DIRS.contains(&"/snap/bin"));
        assert!(SYSTEM_DIRS.contains(&"/home/linuxbrew/.linuxbrew/bin"));
    }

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
