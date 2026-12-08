//! Vista temporal del snapshot para el agente.
//!
//! Contiene los archivos cambiados (version head) y sus hermanos de directorio, leidos de
//! objetos Git. Excluye secretos habituales, symlinks y submodulos, y respeta topes de
//! tamano. Los archivos cambiados tienen prioridad sobre los hermanos.

use std::collections::BTreeSet;
use std::path::Path;

use reviewlens_core::{AppError, ErrorCode};
use reviewlens_process::exec::Limits;

use crate::GitRepo;
use crate::validate::{validate_path, validate_sha};

#[derive(Debug, Clone, Copy)]
pub struct ViewLimits {
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
}

impl Default for ViewLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 1024 * 1024,
            max_total_bytes: 30 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct ViewReport {
    /// Rutas materializadas, relativas a la vista.
    pub files: Vec<String>,
    /// Rutas omitidas con su motivo.
    pub skipped: Vec<(String, String)>,
}

struct Entry {
    mode: String,
    kind: String,
    oid: String,
    size: Option<u64>,
    path: String,
}

const SENSITIVE_PREFIXES: &[&str] = &[".env", "id_rsa", "id_ecdsa", "id_ed25519", "id_dsa"];
const SENSITIVE_SUFFIXES: &[&str] = &[".pem", ".key", ".p12", ".pfx", ".keystore", ".jks"];
const SENSITIVE_NAMES: &[&str] = &[
    ".npmrc",
    ".netrc",
    ".pgpass",
    "credentials",
    "credentials.json",
    "master.key",
];

fn is_sensitive(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    SENSITIVE_NAMES.contains(&name.as_str())
        || SENSITIVE_PREFIXES.iter().any(|p| name.starts_with(p))
        || SENSITIVE_SUFFIXES.iter().any(|s| name.ends_with(s))
}

impl GitRepo {
    pub async fn materialize_view(
        &self,
        sha: &str,
        changed: &[String],
        dest: &Path,
        limits: ViewLimits,
    ) -> Result<ViewReport, AppError> {
        validate_sha(sha)?;
        if !dest.is_absolute() || !dest.is_dir() {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                "Directorio de la vista invalido.",
            ));
        }
        let mut report = ViewReport::default();

        let mut valid_changed = Vec::new();
        for path in changed {
            match validate_path(path) {
                Ok(()) => valid_changed.push(path.clone()),
                Err(_) => report.skipped.push((path.clone(), "ruta invalida".into())),
            }
        }

        // Archivos cambiados primero, en el orden recibido.
        let mut entries = Vec::new();
        for chunk in valid_changed.chunks(200) {
            entries.extend(self.ls_tree(sha, chunk.iter().map(String::as_str)).await?);
        }
        entries.sort_by_key(|e| {
            valid_changed
                .iter()
                .position(|p| *p == e.path)
                .unwrap_or(usize::MAX)
        });

        // Luego los hermanos de cada directorio cambiado.
        let dirs: BTreeSet<String> = valid_changed
            .iter()
            .map(|p| {
                p.rsplit_once('/')
                    .map(|(d, _)| format!("{d}/"))
                    .unwrap_or_default()
            })
            .collect();
        let mut siblings = Vec::new();
        for dir in dirs {
            if dir.is_empty() {
                siblings.extend(self.ls_tree(sha, std::iter::empty()).await?);
            } else {
                siblings.extend(self.ls_tree(sha, std::iter::once(dir.as_str())).await?);
            }
        }
        siblings.sort_by(|a, b| a.path.cmp(&b.path));
        entries.extend(siblings);

        let mut seen = BTreeSet::new();
        let mut total = 0u64;
        for entry in entries {
            if !seen.insert(entry.path.clone()) {
                continue;
            }
            let skip = |reason: &str| (entry.path.clone(), reason.to_string());
            if entry.kind == "tree" {
                continue;
            }
            if entry.mode == "120000" {
                report.skipped.push(skip("symlink"));
                continue;
            }
            if entry.kind != "blob" {
                report.skipped.push(skip("submodulo"));
                continue;
            }
            if is_sensitive(&entry.path) {
                report.skipped.push(skip("posible secreto"));
                continue;
            }
            let size = entry.size.unwrap_or(u64::MAX);
            if size > limits.max_file_bytes {
                report.skipped.push(skip("supera el tope por archivo"));
                continue;
            }
            if total + size > limits.max_total_bytes {
                report
                    .skipped
                    .push(skip("supera el tope total de la vista"));
                continue;
            }
            let bytes = self.read_object(&entry.oid, limits.max_file_bytes).await?;
            let target = dest.join(&entry.path);
            if let Some(parent) = target.parent() {
                tokio::fs::create_dir_all(parent).await.map_err(io_error)?;
            }
            tokio::fs::write(&target, &bytes).await.map_err(io_error)?;
            total += size;
            report.files.push(entry.path);
        }
        Ok(report)
    }

    /// `git ls-tree -l -z <sha> -- <paths...>` (no recursivo).
    async fn ls_tree<'a>(
        &self,
        sha: &'a str,
        paths: impl Iterator<Item = &'a str>,
    ) -> Result<Vec<Entry>, AppError> {
        let mut args = vec!["ls-tree", "-l", "-z", sha, "--"];
        args.extend(paths);
        let limits = Limits {
            max_stdout: 16 * 1024 * 1024,
            ..Limits::default()
        };
        let out = self.ok(&args, limits).await?;
        Ok(out
            .stdout
            .split(|b| *b == 0)
            .filter(|r| !r.is_empty())
            .filter_map(parse_entry)
            .collect())
    }

    async fn read_object(&self, oid: &str, max: u64) -> Result<Vec<u8>, AppError> {
        validate_sha(oid)?;
        let limits = Limits {
            max_stdout: usize::try_from(max).unwrap_or(usize::MAX).max(1),
            ..Limits::default()
        };
        Ok(self.ok(&["cat-file", "blob", oid], limits).await?.stdout)
    }
}

/// `<mode> SP <type> SP <oid> SP+ <size>\t<path>`
fn parse_entry(record: &[u8]) -> Option<Entry> {
    let text = String::from_utf8_lossy(record);
    let (meta, path) = text.split_once('\t')?;
    let mut parts = meta.split_whitespace();
    let mode = parts.next()?.to_string();
    let kind = parts.next()?.to_string();
    let oid = parts.next()?.to_string();
    let size = parts.next().and_then(|s| s.parse().ok());
    Some(Entry {
        mode,
        kind,
        oid,
        size,
        path: path.to_string(),
    })
}

fn io_error(e: std::io::Error) -> AppError {
    AppError::new(
        ErrorCode::Internal,
        format!("No se pudo escribir la vista del agente: {e}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitive_names() {
        for p in [
            "a/.env",
            "a/.env.production",
            "certs/x.PEM",
            "k/id_rsa.pub",
            "config/master.key",
            ".npmrc",
        ] {
            assert!(is_sensitive(p), "{p}");
        }
        for p in ["app/env.rb", "docs/keys.md", "lib/environment.rb"] {
            assert!(!is_sensitive(p), "{p}");
        }
    }
}
