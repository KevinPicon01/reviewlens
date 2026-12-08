use std::path::{Path, PathBuf};
use std::time::Duration;

use reviewlens_core::{AppError, ErrorCode, PrRef, PullRequestMeta, Snapshot};
use serde::Deserialize;

use reviewlens_process::exec::{self, CommandOutput, Limits};
use reviewlens_process::tools;

/// Limite inicial de diff textual (seccion 04 de la especificacion).
pub const MAX_DIFF_BYTES: usize = 5 * 1024 * 1024;

const PR_FIELDS: &str = "title,body,author,state,isDraft,baseRefName,headRefName,\
baseRefOid,headRefOid,url,additions,deletions,changedFiles";

const INSTALL_HINT: &str = "Instala GitHub CLI (brew install gh) y ejecuta `gh auth login`.";

/// Cliente de solo lectura sobre `gh`. No escribe en GitHub.
#[derive(Debug, Clone)]
pub struct Gh {
    path: PathBuf,
}

impl Gh {
    pub fn locate() -> Result<Self, AppError> {
        tools::resolve("gh")
            .map(|path| Self { path })
            .ok_or_else(|| AppError::new(ErrorCode::ToolNotFound, INSTALL_HINT))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn install_hint() -> &'static str {
        INSTALL_HINT
    }

    /// Login de la cuenta activa de `gh`.
    pub async fn active_account(&self) -> Result<String, AppError> {
        let out = self
            .run(&["api", "user", "--jq", ".login"], Limits::default())
            .await?;
        Ok(out.stdout_text())
    }

    pub async fn pr_meta(&self, pr: &PrRef) -> Result<PullRequestMeta, AppError> {
        let number = pr.number.to_string();
        let repo = pr.full_name();
        let out = self
            .run(
                &["pr", "view", &number, "--repo", &repo, "--json", PR_FIELDS],
                Limits::default(),
            )
            .await?;
        parse_meta(&out.stdout)
    }

    /// Diff unificado del PR tal como lo calcula GitHub (base...head).
    pub async fn pr_diff(&self, pr: &PrRef) -> Result<Vec<u8>, AppError> {
        let number = pr.number.to_string();
        let repo = pr.full_name();
        let limits = Limits {
            timeout: Duration::from_secs(60),
            max_stdout: MAX_DIFF_BYTES,
            ..Limits::default()
        };
        let out = self
            .run(&["pr", "diff", &number, "--repo", &repo, "--color", "never"], limits)
            .await
            .map_err(|e| match e.code {
                ErrorCode::OutputTooLarge => AppError::new(
                    ErrorCode::OutputTooLarge,
                    "El diff supera 5 MB. La revision de PRs grandes llegara en una entrega posterior.",
                ),
                _ => e,
            })?;
        Ok(out.stdout)
    }

    /// Importa un snapshot consistente: si el head o la base cambian mientras se
    /// descarga el diff, reintenta una vez y luego falla.
    pub async fn import(&self, pr: &PrRef) -> Result<Snapshot, AppError> {
        for _ in 0..2 {
            let before = self.pr_meta(pr).await?;
            let diff = self.pr_diff(pr).await?;
            let after = self.pr_meta(pr).await?;
            if before.head_sha != after.head_sha || before.base_sha != after.base_sha {
                continue;
            }
            let files = reviewlens_diff::parse(&diff).map_err(|e| {
                AppError::new(
                    ErrorCode::ParseError,
                    format!("No se pudo interpretar el diff ({e})."),
                )
            })?;
            return Ok(Snapshot {
                id: String::new(),
                pr: pr.clone(),
                meta: after,
                files,
                diff_hash: reviewlens_diff::diff_hash(&diff),
                merge_base: None,
                imported_at: now_rfc3339(),
            });
        }
        Err(AppError::new(
            ErrorCode::ExternalCommandFailed,
            "El PR cambio mientras se importaba. Intenta nuevamente.",
        ))
    }

    async fn run(&self, args: &[&str], limits: Limits) -> Result<CommandOutput, AppError> {
        let out = exec::run(&self.path, args, limits).await?;
        if out.success {
            Ok(out)
        } else {
            Err(classify_failure(&out.stderr_text()))
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhPr {
    title: String,
    #[serde(default)]
    body: String,
    author: GhAuthor,
    state: String,
    is_draft: bool,
    base_ref_name: String,
    head_ref_name: String,
    base_ref_oid: String,
    head_ref_oid: String,
    url: String,
    additions: u32,
    deletions: u32,
    changed_files: u32,
}

#[derive(Deserialize)]
struct GhAuthor {
    login: String,
}

fn parse_meta(json: &[u8]) -> Result<PullRequestMeta, AppError> {
    let pr: GhPr = serde_json::from_slice(json).map_err(|e| {
        AppError::new(
            ErrorCode::ParseError,
            format!("Respuesta inesperada de gh pr view: {e}"),
        )
    })?;
    Ok(PullRequestMeta {
        title: pr.title,
        body: pr.body,
        author: pr.author.login,
        state: pr.state,
        is_draft: pr.is_draft,
        base_ref_name: pr.base_ref_name,
        head_ref_name: pr.head_ref_name,
        base_sha: pr.base_ref_oid,
        head_sha: pr.head_ref_oid,
        url: pr.url,
        additions: pr.additions,
        deletions: pr.deletions,
        changed_files: pr.changed_files,
    })
}

/// Traduce el stderr de `gh` a un error accionable, sin propagar texto ilimitado.
fn classify_failure(stderr: &str) -> AppError {
    let lower = stderr.to_lowercase();
    if lower.contains("gh auth login")
        || lower.contains("not logged")
        || lower.contains("authentication")
    {
        return AppError::new(
            ErrorCode::NotAuthenticated,
            "gh no esta autenticado. Ejecuta `gh auth login`.",
        );
    }
    if lower.contains("could not resolve to")
        || lower.contains("not found")
        || lower.contains("404")
    {
        return AppError::new(
            ErrorCode::NotFound,
            "No se encontro el PR o tu cuenta de gh no tiene acceso al repositorio.",
        );
    }
    if lower.contains("diff exceeded") || lower.contains("too large") {
        return AppError::new(
            ErrorCode::OutputTooLarge,
            "GitHub no entrega el diff de este PR por su tamano.",
        );
    }
    let detail: String = tools::first_line(stderr).chars().take(300).collect();
    AppError::new(
        ErrorCode::ExternalCommandFailed,
        format!("gh fallo: {detail}"),
    )
}

fn now_rfc3339() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pr_view_json() {
        let json = br#"{
            "title": "Agrega validacion",
            "body": "",
            "author": {"id": "x", "login": "octocat", "name": "Octo", "is_bot": false},
            "state": "OPEN",
            "isDraft": false,
            "baseRefName": "main",
            "headRefName": "feat/x",
            "baseRefOid": "aaa",
            "headRefOid": "bbb",
            "url": "https://github.com/o/r/pull/1",
            "additions": 10,
            "deletions": 2,
            "changedFiles": 3
        }"#;
        let meta = parse_meta(json).unwrap();
        assert_eq!(meta.author, "octocat");
        assert_eq!(meta.head_sha, "bbb");
        assert_eq!(meta.changed_files, 3);
    }

    #[test]
    fn invalid_json_is_parse_error() {
        assert_eq!(
            parse_meta(b"not json").unwrap_err().code,
            ErrorCode::ParseError
        );
    }

    #[test]
    fn classifies_common_gh_failures() {
        assert_eq!(
            classify_failure("To get started with GitHub CLI, please run:  gh auth login").code,
            ErrorCode::NotAuthenticated
        );
        assert_eq!(
            classify_failure("GraphQL: Could not resolve to a PullRequest with the number of 9.")
                .code,
            ErrorCode::NotFound
        );
        let other = classify_failure(&"x".repeat(1000));
        assert_eq!(other.code, ErrorCode::ExternalCommandFailed);
        assert!(other.message.len() < 320);
    }
}
