//! Acceso de solo lectura a un repositorio Git local del usuario.
//!
//! Reglas:
//! - Nunca cambia HEAD, ramas, index ni working tree. Los commits del PR se traen a refs
//!   dedicadas `refs/reviewlens/pr/<n>/{head,base}`, sin escribir FETCH_HEAD.
//! - SHA, rutas, refs y nombres de remote se validan antes de invocar git, de modo que
//!   ningun valor externo puede interpretarse como opcion.
//! - El contenido se lee de objetos Git, no del working tree.

mod validate;
mod view;

use std::path::{Path, PathBuf};
use std::time::Duration;

use reviewlens_core::{AppError, CodeContext, ContextLine, ErrorCode};
use reviewlens_process::exec::{self, CommandOutput, Limits};
use reviewlens_process::tools;

pub use validate::{validate_path, validate_sha};
pub use view::{ViewLimits, ViewReport};

/// Tope de lectura de un blob individual.
const MAX_BLOB_BYTES: usize = 20 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct GitRepo {
    root: PathBuf,
    git: PathBuf,
}

impl GitRepo {
    /// Abre un repositorio existente. La ruta debe ser absoluta y estar dentro de un repo.
    pub async fn open(path: &Path) -> Result<Self, AppError> {
        if !path.is_absolute() || !path.is_dir() {
            return Err(invalid(
                "La ruta del repositorio debe ser una carpeta absoluta existente.",
            ));
        }
        let git = tools::resolve("git")
            .ok_or_else(|| AppError::new(ErrorCode::ToolNotFound, "No se encontro git."))?;
        let probe = Self {
            root: path.to_path_buf(),
            git,
        };
        let out = probe
            .raw(&["rev-parse", "--show-toplevel"], Limits::default())
            .await?;
        if !out.success {
            return Err(invalid("La carpeta no es un repositorio Git."));
        }
        let top = PathBuf::from(out.stdout_text());
        Ok(Self {
            root: top,
            git: probe.git,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Nombre del primer remote que apunta a `github.com/{owner}/{repo}`.
    ///
    /// Usa la URL configurada y no la reescrita por `url.*.insteadOf` (que es lo que
    /// muestra `git remote -v`): la configurada identifica el repositorio, la reescrita
    /// puede ser un espejo o el mismo repo por ssh.
    pub async fn remote_for(&self, owner: &str, repo: &str) -> Result<Option<String>, AppError> {
        let out = self
            .raw(
                &["config", "--get-regexp", r"^remote\..*\.url$"],
                Limits::default(),
            )
            .await?;
        // Sin remotes, git config sale con codigo 1 y salida vacia.
        Ok(out.stdout_text().lines().find_map(|line| {
            let (key, url) = line.split_once(' ')?;
            let name = key.strip_prefix("remote.")?.strip_suffix(".url")?;
            remote_url_matches(url.trim(), owner, repo).then(|| name.to_string())
        }))
    }

    pub async fn remote_matches(&self, owner: &str, repo: &str) -> Result<bool, AppError> {
        Ok(self.remote_for(owner, repo).await?.is_some())
    }

    pub async fn has_commit(&self, sha: &str) -> Result<bool, AppError> {
        validate_sha(sha)?;
        let spec = format!("{sha}^{{commit}}");
        let out = self
            .raw(&["cat-file", "-e", &spec], Limits::default())
            .await?;
        Ok(out.success)
    }

    /// Trae el head del PR y la rama base desde `origin` a refs dedicadas.
    pub async fn fetch_pr(&self, number: u32, base_ref: &str) -> Result<(), AppError> {
        self.fetch_pr_from("origin", number, base_ref).await
    }

    pub async fn fetch_pr_from(
        &self,
        remote: &str,
        number: u32,
        base_ref: &str,
    ) -> Result<(), AppError> {
        validate::validate_remote_name(remote)?;
        validate::validate_branch(base_ref)?;
        let head_spec = format!("+refs/pull/{number}/head:refs/reviewlens/pr/{number}/head");
        let base_spec = format!("+refs/heads/{base_ref}:refs/reviewlens/pr/{number}/base");
        let limits = Limits {
            timeout: Duration::from_secs(180),
            ..Limits::default()
        };
        let out = self
            .raw(
                &[
                    "-c",
                    "gc.auto=0",
                    "-c",
                    "maintenance.auto=false",
                    "fetch",
                    "--no-tags",
                    "--no-write-fetch-head",
                    "--quiet",
                    remote,
                    &head_spec,
                    &base_spec,
                ],
                limits,
            )
            .await?;
        if !out.success {
            let detail = tools::first_line(&out.stderr_text()).to_string();
            return Err(AppError::new(
                ErrorCode::ExternalCommandFailed,
                format!("No se pudieron descargar los commits del PR: {detail}"),
            ));
        }
        Ok(())
    }

    /// Retiene el commit con una ref propia, para poder calcular deltas aunque el PR
    /// reciba un force-push. Nunca toca ramas del usuario.
    pub async fn pin_head(&self, number: u32, sha: &str) -> Result<(), AppError> {
        validate_sha(sha)?;
        self.ok(
            &["update-ref", &pin_ref(number, sha), sha],
            Limits::default(),
        )
        .await?;
        Ok(())
    }

    pub async fn unpin_head(&self, number: u32, sha: &str) -> Result<(), AppError> {
        validate_sha(sha)?;
        self.ok(
            &["update-ref", "-d", &pin_ref(number, sha)],
            Limits::default(),
        )
        .await?;
        Ok(())
    }

    /// SHA fijados para un PR.
    pub async fn pinned_heads(&self, number: u32) -> Result<Vec<String>, AppError> {
        let prefix = format!("refs/reviewlens/pr/{number}/sha/");
        let out = self
            .ok(
                &["for-each-ref", "--format=%(refname)", &prefix],
                Limits::default(),
            )
            .await?;
        Ok(out
            .stdout_text()
            .lines()
            .filter_map(|r| r.strip_prefix(&prefix))
            .filter(|sha| validate_sha(sha).is_ok())
            .map(str::to_string)
            .collect())
    }

    /// Numeros de PR con refs propias en `refs/reviewlens/pr/`.
    pub async fn own_pr_numbers(&self) -> Result<Vec<u32>, AppError> {
        let out = self
            .ok(
                &["for-each-ref", "--format=%(refname)", "refs/reviewlens/pr/"],
                Limits::default(),
            )
            .await?;
        let mut numbers: Vec<u32> = out
            .stdout_text()
            .lines()
            .filter_map(|r| r.strip_prefix("refs/reviewlens/pr/"))
            .filter_map(|rest| rest.split('/').next()?.parse().ok())
            .collect();
        numbers.sort_unstable();
        numbers.dedup();
        Ok(numbers)
    }

    /// Borra todas las refs propias de un PR. Solo toca `refs/reviewlens/pr/<n>/`; los
    /// objetos quedan para el gc normal de Git.
    pub async fn delete_pr_refs(&self, number: u32) -> Result<usize, AppError> {
        let prefix = format!("refs/reviewlens/pr/{number}/");
        let out = self
            .ok(
                &["for-each-ref", "--format=%(refname)", &prefix],
                Limits::default(),
            )
            .await?;
        let refs: Vec<String> = out
            .stdout_text()
            .lines()
            .filter(|r| r.starts_with(&prefix))
            .map(str::to_string)
            .collect();
        for r in &refs {
            self.ok(&["update-ref", "-d", r], Limits::default()).await?;
        }
        Ok(refs.len())
    }

    /// `true` si `ancestor` es ancestro de (o igual a) `descendant`.
    pub async fn is_ancestor(&self, ancestor: &str, descendant: &str) -> Result<bool, AppError> {
        validate_sha(ancestor)?;
        validate_sha(descendant)?;
        let out = self
            .raw(
                &["merge-base", "--is-ancestor", ancestor, descendant],
                Limits::default(),
            )
            .await?;
        Ok(out.success)
    }

    /// Diff unificado entre dos commits, con renombres y prefijos fijos.
    pub async fn diff_commits(&self, from: &str, to: &str) -> Result<Vec<u8>, AppError> {
        validate_sha(from)?;
        validate_sha(to)?;
        let limits = Limits {
            timeout: Duration::from_secs(60),
            max_stdout: 64 * 1024 * 1024,
            ..Limits::default()
        };
        let out = self
            .ok(
                &[
                    "diff",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--find-renames",
                    "--src-prefix=a/",
                    "--dst-prefix=b/",
                    from,
                    to,
                    "--",
                ],
                limits,
            )
            .await?;
        Ok(out.stdout)
    }

    pub async fn merge_base(&self, a: &str, b: &str) -> Result<String, AppError> {
        validate_sha(a)?;
        validate_sha(b)?;
        let out = self.ok(&["merge-base", a, b], Limits::default()).await?;
        let sha = out.stdout_text();
        validate_sha(&sha)?;
        Ok(sha)
    }

    pub async fn read_blob(&self, sha: &str, path: &str) -> Result<Vec<u8>, AppError> {
        validate_sha(sha)?;
        validate_path(path)?;
        let spec = format!("{sha}:{path}");
        let limits = Limits {
            max_stdout: MAX_BLOB_BYTES,
            ..Limits::default()
        };
        let out = self.raw(&["cat-file", "blob", &spec], limits).await?;
        if out.success {
            return Ok(out.stdout);
        }
        Err(AppError::new(
            ErrorCode::NotFound,
            format!("No existe {path} en {}.", &sha[..7]),
        ))
    }

    /// Lineas `[start, end]` (base 1, inclusivas) del archivo en el SHA, recortadas al archivo.
    pub async fn code_context(
        &self,
        sha: &str,
        path: &str,
        start: u32,
        end: u32,
    ) -> Result<CodeContext, AppError> {
        let bytes = self.read_blob(sha, path).await?;
        let binary = bytes.iter().take(8000).any(|b| *b == 0);
        let mut ctx = CodeContext {
            sha: sha.to_string(),
            path: path.to_string(),
            binary,
            total_lines: 0,
            lines: Vec::new(),
        };
        if binary {
            return Ok(ctx);
        }
        let text = String::from_utf8_lossy(&bytes);
        let all: Vec<&str> = text
            .strip_suffix('\n')
            .unwrap_or(&text)
            .split('\n')
            .collect();
        let all: &[&str] = if bytes.is_empty() { &[] } else { &all };
        ctx.total_lines = u32::try_from(all.len()).unwrap_or(u32::MAX);
        let start = start.max(1);
        let end = end.min(ctx.total_lines);
        if start <= end {
            ctx.lines = (start..=end)
                .map(|n| ContextLine {
                    number: n,
                    content: all[(n - 1) as usize].to_string(),
                })
                .collect();
        }
        Ok(ctx)
    }

    /// Ejecuta git en el repositorio y exige exito.
    async fn ok(&self, args: &[&str], limits: Limits) -> Result<CommandOutput, AppError> {
        let out = self.raw(args, limits).await?;
        if out.success {
            Ok(out)
        } else {
            let detail = tools::first_line(&out.stderr_text())
                .chars()
                .take(300)
                .collect::<String>();
            Err(AppError::new(
                ErrorCode::ExternalCommandFailed,
                format!("git fallo: {detail}"),
            ))
        }
    }

    async fn raw(&self, args: &[&str], limits: Limits) -> Result<CommandOutput, AppError> {
        let root = self.root.to_string_lossy().into_owned();
        let mut full = vec!["-C", root.as_str()];
        full.extend_from_slice(args);
        exec::run(&self.git, &full, limits).await
    }
}

fn pin_ref(number: u32, sha: &str) -> String {
    format!("refs/reviewlens/pr/{number}/sha/{sha}")
}

/// Verifica si una URL de remote (https, ssh o scp-like) apunta a `github.com/{owner}/{repo}`.
pub fn remote_url_matches(url: &str, owner: &str, repo: &str) -> bool {
    let (host, path) = if let Some((_, rest)) = url.split_once("://") {
        match rest.split_once('/') {
            Some((authority, path)) => (authority.rsplit('@').next().unwrap_or(authority), path),
            None => return false,
        }
    } else {
        match url.split_once(':') {
            Some((authority, path)) => (authority.rsplit('@').next().unwrap_or(authority), path),
            None => return false,
        }
    };
    if !host.eq_ignore_ascii_case("github.com") {
        return false;
    }
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let segments: Vec<&str> = path.split('/').collect();
    matches!(segments.as_slice(), [o, r] if o.eq_ignore_ascii_case(owner) && r.eq_ignore_ascii_case(repo))
}

fn invalid(message: &str) -> AppError {
    AppError::new(ErrorCode::InvalidInput, message)
}
