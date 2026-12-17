use std::path::{Path, PathBuf};
use std::time::Duration;

use reviewlens_core::ParentPr;
use reviewlens_core::{
    AppError, ErrorCode, GhAccount, PrRef, PullRequestMeta, RemoteReview, Snapshot,
};
use reviewlens_core::{InboxItem, InboxScope};
use reviewlens_core::{RemoteComment, Side, ThreadState};
use serde::Deserialize;

use reviewlens_process::exec::{self, CommandOutput, Limits};
use reviewlens_process::tools;

/// Limite inicial de diff textual (seccion 04 de la especificacion).
pub const MAX_DIFF_BYTES: usize = 5 * 1024 * 1024;

const PR_FIELDS: &str = "title,body,author,state,isDraft,baseRefName,headRefName,\
baseRefOid,headRefOid,url,additions,deletions,changedFiles";

const THREAD_STATES_QUERY: &str = "query($owner: String!, $repo: String!, $number: Int!, $endCursor: String) { \
repository(owner: $owner, name: $repo) { pullRequest(number: $number) { \
reviewThreads(first: 100, after: $endCursor) { \
nodes { id isResolved resolvedBy { login } viewerCanResolve viewerCanUnresolve \
comments(first: 1) { nodes { databaseId } } } \
pageInfo { hasNextPage endCursor } } } } }";

const INSTALL_HINT: &str = "Instala GitHub CLI (brew install gh) y ejecuta `gh auth login`.";

/// Cliente sobre `gh`. Solo escribe en GitHub al publicar una revision confirmada.
#[derive(Debug, Clone)]
pub struct Gh {
    path: PathBuf,
    /// Cuenta elegida para este repositorio. `None` usa la cuenta activa de `gh`.
    account: Option<String>,
}

impl Gh {
    pub fn locate() -> Result<Self, AppError> {
        tools::resolve("gh")
            .map(|path| Self {
                path,
                account: None,
            })
            .ok_or_else(|| AppError::new(ErrorCode::ToolNotFound, INSTALL_HINT))
    }

    /// Para pruebas con un `gh` simulado.
    pub fn with_executable(path: PathBuf) -> Self {
        Self {
            path,
            account: None,
        }
    }

    /// Opera con otra cuenta autenticada en `gh`, sin cambiar la activa: cada comando
    /// recibe el token de esa cuenta en `GH_TOKEN`, solo en memoria.
    pub fn with_account(mut self, login: &str) -> Result<Self, AppError> {
        let valid = (1..=39).contains(&login.len())
            && !login.starts_with('-')
            && login
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if !valid {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                "Cuenta de GitHub invalida.",
            ));
        }
        self.account = Some(login.to_string());
        Ok(self)
    }

    pub fn account_override(&self) -> Option<&str> {
        self.account.as_deref()
    }

    /// Cuentas de github.com con sesion en `gh`.
    pub async fn accounts(&self) -> Result<Vec<GhAccount>, AppError> {
        let out = exec::run(
            &self.path,
            &["auth", "status", "--json", "hosts"],
            Limits::default(),
        )
        .await?;
        #[derive(Deserialize)]
        struct Status {
            hosts: std::collections::HashMap<String, Vec<Entry>>,
        }
        #[derive(Deserialize)]
        struct Entry {
            login: String,
            #[serde(default)]
            active: bool,
        }
        let status: Status = serde_json::from_slice(&out.stdout).map_err(|e| {
            AppError::new(
                ErrorCode::ParseError,
                format!("Respuesta de gh ilegible: {e}"),
            )
        })?;
        Ok(status
            .hosts
            .get("github.com")
            .map(|entries| {
                entries
                    .iter()
                    .map(|e| GhAccount {
                        login: e.login.clone(),
                        active: e.active,
                    })
                    .collect()
            })
            .unwrap_or_default())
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

    /// PRs abiertos del repositorio cuya rama head es `branch` (para detectar apilados).
    pub async fn prs_with_head(&self, pr: &PrRef, branch: &str) -> Result<Vec<ParentPr>, AppError> {
        let valid = !branch.is_empty()
            && !branch.starts_with('-')
            && branch.len() <= 255
            && branch
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c));
        if !valid {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                "Nombre de rama no soportado para buscar PRs dependientes.",
            ));
        }
        let repo = pr.full_name();
        let out = self
            .run(
                &[
                    "pr",
                    "list",
                    "--repo",
                    &repo,
                    "--head",
                    branch,
                    "--state",
                    "open",
                    "--json",
                    "number,title,url,headRefOid",
                ],
                Limits::default(),
            )
            .await?;
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Item {
            number: u32,
            title: String,
            url: String,
            head_ref_oid: String,
        }
        let items: Vec<Item> = serde_json::from_slice(&out.stdout).map_err(|e| {
            AppError::new(ErrorCode::ParseError, format!("Lista de PRs ilegible: {e}"))
        })?;
        Ok(items
            .into_iter()
            .map(|i| ParentPr {
                number: i.number,
                title: i.title,
                url: i.url,
                head_sha: i.head_ref_oid,
            })
            .collect())
    }

    /// Descripcion del PR en HTML. En repos privados, sus imagenes traen enlaces firmados y
    /// temporales que se pueden descargar sin sesion.
    pub async fn pull_body_html(&self, pr: &PrRef) -> Result<String, AppError> {
        let endpoint = format!("repos/{}/{}/pulls/{}", pr.owner, pr.repo, pr.number);
        let limits = Limits {
            max_stdout: 8 * 1024 * 1024,
            ..Limits::default()
        };
        let out = self
            .run(
                &[
                    "api",
                    &endpoint,
                    "-H",
                    "Accept: application/vnd.github.html+json",
                    "--jq",
                    ".body_html // \"\"",
                ],
                limits,
            )
            .await?;
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// Comentarios de revision existentes en el PR (todas las paginas).
    pub async fn list_review_comments(&self, pr: &PrRef) -> Result<Vec<RemoteComment>, AppError> {
        let endpoint = format!(
            "repos/{}/{}/pulls/{}/comments?per_page=100",
            pr.owner, pr.repo, pr.number
        );
        let limits = Limits {
            timeout: Duration::from_secs(60),
            max_stdout: 32 * 1024 * 1024,
            ..Limits::default()
        };
        let out = self
            .run(
                &[
                    "api",
                    "--paginate",
                    &endpoint,
                    "--jq",
                    ".[] | {id, in_reply_to_id, user: .user.login, body, path, side, line, start_line, created_at, html_url}",
                ],
                limits,
            )
            .await?;
        out.stdout_text()
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|line| {
                serde_json::from_str::<GhComment>(line)
                    .map(GhComment::into_comment)
                    .map_err(|e| {
                        AppError::new(
                            ErrorCode::ParseError,
                            format!("Comentario de GitHub ilegible: {e}"),
                        )
                    })
            })
            .collect()
    }

    /// Estado de resolucion de cada hilo (GraphQL, todas las paginas). Los hilos sin
    /// comentarios no se pueden enlazar y se omiten.
    pub async fn thread_states(&self, pr: &PrRef) -> Result<Vec<ThreadState>, AppError> {
        let query = format!("query={THREAD_STATES_QUERY}");
        let owner = format!("owner={}", pr.owner);
        let repo = format!("repo={}", pr.repo);
        let number = format!("number={}", pr.number);
        let limits = Limits {
            timeout: Duration::from_secs(60),
            max_stdout: 8 * 1024 * 1024,
            ..Limits::default()
        };
        let out = self
            .run(
                &[
                    "api",
                    "graphql",
                    "--paginate",
                    "-f",
                    &query,
                    "-f",
                    &owner,
                    "-f",
                    &repo,
                    "-F",
                    &number,
                    "--jq",
                    ".data.repository.pullRequest.reviewThreads.nodes[] | {id, isResolved, resolvedBy: .resolvedBy.login, viewerCanResolve, viewerCanUnresolve, rootId: .comments.nodes[0].databaseId}",
                ],
                limits,
            )
            .await?;
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Row {
            id: String,
            is_resolved: bool,
            resolved_by: Option<String>,
            viewer_can_resolve: bool,
            viewer_can_unresolve: bool,
            root_id: Option<u64>,
        }
        let mut states = Vec::new();
        for line in out.stdout_text().lines().filter(|l| !l.trim().is_empty()) {
            let row: Row = serde_json::from_str(line).map_err(|e| {
                AppError::new(
                    ErrorCode::ParseError,
                    format!("Estado de hilo ilegible: {e}"),
                )
            })?;
            if let Some(root_id) = row.root_id {
                states.push(ThreadState {
                    node_id: row.id,
                    root_id,
                    resolved: row.is_resolved,
                    resolved_by: row.resolved_by,
                    can_resolve: row.viewer_can_resolve,
                    can_unresolve: row.viewer_can_unresolve,
                });
            }
        }
        Ok(states)
    }

    /// Resuelve (`true`) o reabre (`false`) un hilo. Solo tras confirmacion de la persona.
    /// Devuelve el estado que informa GitHub.
    pub async fn set_thread_resolved(
        &self,
        node_id: &str,
        resolved: bool,
    ) -> Result<bool, AppError> {
        let valid = !node_id.is_empty()
            && node_id.len() <= 128
            && !node_id.starts_with('-')
            && node_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'='));
        if !valid {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                "Identificador de hilo invalido.",
            ));
        }
        let mutation = if resolved {
            "resolveReviewThread"
        } else {
            "unresolveReviewThread"
        };
        let query = format!(
            "query=mutation($threadId: ID!) {{ {mutation}(input: {{threadId: $threadId}}) {{ thread {{ isResolved }} }} }}"
        );
        let thread = format!("threadId={node_id}");
        let limits = Limits {
            timeout: Duration::from_secs(60),
            ..Limits::default()
        };
        let out = self
            .run(
                &[
                    "api",
                    "graphql",
                    "-f",
                    &query,
                    "-f",
                    &thread,
                    "--jq",
                    ".data[].thread.isResolved",
                ],
                limits,
            )
            .await?;
        match out.stdout_text().trim() {
            "true" => Ok(true),
            "false" => Ok(false),
            other => Err(AppError::new(
                ErrorCode::ParseError,
                format!("Respuesta de GitHub inesperada al cambiar el hilo: {other}"),
            )),
        }
    }

    /// Responde un hilo existente. Solo tras confirmacion de la persona.
    pub async fn reply_comment(
        &self,
        pr: &PrRef,
        comment_id: u64,
        body: &str,
    ) -> Result<RemoteComment, AppError> {
        let endpoint = format!(
            "repos/{}/{}/pulls/{}/comments/{comment_id}/replies",
            pr.owner, pr.repo, pr.number
        );
        let payload = serde_json::json!({ "body": body }).to_string();
        self.post_comment_to(&endpoint, &payload).await
    }

    /// Comentario individual de revision (`pulls/<n>/comments`), solo tras confirmacion.
    pub async fn post_comment(&self, pr: &PrRef, payload: &str) -> Result<RemoteComment, AppError> {
        let endpoint = format!(
            "repos/{}/{}/pulls/{}/comments",
            pr.owner, pr.repo, pr.number
        );
        self.post_comment_to(&endpoint, payload).await
    }

    async fn post_comment_to(
        &self,
        endpoint: &str,
        payload: &str,
    ) -> Result<RemoteComment, AppError> {
        let limits = Limits {
            timeout: Duration::from_secs(60),
            ..Limits::default()
        };
        let (out, token) = self
            .raw(
                &["api", "--method", "POST", endpoint, "--input", "-"],
                Some(payload.as_bytes()),
                limits,
            )
            .await?;
        if !out.success {
            let error = classify_failure(&format!("{}\n{}", out.stderr_text(), out.stdout_text()));
            return Err(redact(error, token.as_deref()));
        }
        #[derive(Deserialize)]
        struct Created {
            id: u64,
            in_reply_to_id: Option<u64>,
            user: GhAuthor,
            body: String,
            path: String,
            side: Option<String>,
            line: Option<u32>,
            start_line: Option<u32>,
            created_at: String,
            html_url: Option<String>,
        }
        let c: Created = serde_json::from_slice(&out.stdout).map_err(|e| {
            AppError::new(
                ErrorCode::ParseError,
                format!("Respuesta de GitHub ilegible: {e}"),
            )
        })?;
        Ok(GhComment {
            id: c.id,
            in_reply_to_id: c.in_reply_to_id,
            user: c.user.login,
            body: c.body,
            path: c.path,
            side: c.side,
            line: c.line,
            start_line: c.start_line,
            created_at: c.created_at,
            html_url: c.html_url,
        }
        .into_comment())
    }

    /// PRs abiertos de un alcance de la bandeja (maximo 100, los mas recientes).
    pub async fn search_prs(&self, scope: InboxScope) -> Result<Vec<InboxItem>, AppError> {
        let qualifier = match scope {
            // Solo pedidos directos: `--review-requested` tambien trae los pedidos a equipos.
            InboxScope::ReviewRequested => "user-review-requested:@me",
            InboxScope::Authored => "--author=@me",
            InboxScope::ReviewedBy => "--reviewed-by=@me",
        };
        let limits = Limits {
            timeout: Duration::from_secs(60),
            ..Limits::default()
        };
        let out = self
            .run(
                &[
                    "search",
                    "prs",
                    qualifier,
                    "--state=open",
                    "--limit=100",
                    "--sort=updated",
                    "--json",
                    "author,isDraft,number,repository,state,title,updatedAt,url",
                ],
                limits,
            )
            .await?;
        let found: Vec<GhSearchItem> = serde_json::from_slice(&out.stdout).map_err(|e| {
            AppError::new(
                ErrorCode::ParseError,
                format!("Respuesta de busqueda ilegible: {e}"),
            )
        })?;
        Ok(found
            .into_iter()
            .filter_map(GhSearchItem::into_item)
            .collect())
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

    /// Publica una revision: `gh api --method POST .../reviews --input -` con el JSON por stdin.
    pub async fn post_review(&self, pr: &PrRef, payload: &str) -> Result<RemoteReview, AppError> {
        let endpoint = reviews_endpoint(pr);
        let limits = Limits {
            timeout: Duration::from_secs(60),
            ..Limits::default()
        };
        let (out, token) = self
            .raw(
                &["api", "--method", "POST", &endpoint, "--input", "-"],
                Some(payload.as_bytes()),
                limits,
            )
            .await?;
        if !out.success {
            let error = classify_failure(&format!("{}\n{}", out.stderr_text(), out.stdout_text()));
            return Err(redact(error, token.as_deref()));
        }
        let review: GhReview = serde_json::from_slice(&out.stdout).map_err(|e| {
            AppError::new(
                ErrorCode::ParseError,
                format!("Respuesta de GitHub ilegible: {e}"),
            )
        })?;
        Ok(review.into())
    }

    /// Revisiones del PR, para reconciliar una publicacion ambigua.
    pub async fn list_reviews(&self, pr: &PrRef) -> Result<Vec<RemoteReview>, AppError> {
        let endpoint = format!("{}?per_page=100", reviews_endpoint(pr));
        let out = self.run(&["api", &endpoint], Limits::default()).await?;
        let reviews: Vec<GhReview> = serde_json::from_slice(&out.stdout).map_err(|e| {
            AppError::new(
                ErrorCode::ParseError,
                format!("Respuesta de GitHub ilegible: {e}"),
            )
        })?;
        Ok(reviews.into_iter().map(Into::into).collect())
    }

    async fn run(&self, args: &[&str], limits: Limits) -> Result<CommandOutput, AppError> {
        let (out, token) = self.raw(args, None, limits).await?;
        if out.success {
            Ok(out)
        } else {
            Err(redact(
                classify_failure(&out.stderr_text()),
                token.as_deref(),
            ))
        }
    }

    /// Ejecuta gh. Con cuenta elegida, agrega su token en `GH_TOKEN` y lo devuelve para
    /// poder redactarlo de los errores.
    async fn raw(
        &self,
        args: &[&str],
        input: Option<&[u8]>,
        limits: Limits,
    ) -> Result<(CommandOutput, Option<String>), AppError> {
        let Some(login) = &self.account else {
            let out = exec::run_input(&self.path, args, None, None, input, limits).await?;
            return Ok((out, None));
        };
        let token = self.token_for(login).await?;
        let mut env: Vec<(String, String)> = std::env::vars()
            .filter(|(k, _)| k != "GH_TOKEN" && k != "GITHUB_TOKEN")
            .collect();
        env.push(("GH_TOKEN".into(), token.clone()));
        let out = exec::run_input(&self.path, args, Some(&env), None, input, limits)
            .await
            .map_err(|e| redact(e, Some(&token)))?;
        Ok((out, Some(token)))
    }

    async fn token_for(&self, login: &str) -> Result<String, AppError> {
        let not_authenticated = || {
            AppError::new(
                ErrorCode::NotAuthenticated,
                format!(
                    "La cuenta {login} no tiene sesion en gh. Ejecuta `gh auth login` con esa cuenta o elige otra para este repositorio."
                ),
            )
        };
        let out = exec::run(
            &self.path,
            &["auth", "token", "-u", login, "--hostname", "github.com"],
            Limits::default(),
        )
        .await?;
        let token = out.stdout_text().trim().to_string();
        if !out.success || token.is_empty() {
            return Err(not_authenticated());
        }
        Ok(token)
    }
}

#[derive(Deserialize)]
struct GhComment {
    id: u64,
    in_reply_to_id: Option<u64>,
    #[serde(default)]
    user: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    path: String,
    side: Option<String>,
    line: Option<u32>,
    start_line: Option<u32>,
    #[serde(default)]
    created_at: String,
    html_url: Option<String>,
}

impl GhComment {
    fn into_comment(self) -> RemoteComment {
        let side = match (self.line, self.side.as_deref()) {
            (None, _) => None,
            (Some(_), Some("LEFT")) => Some(Side::Left),
            (Some(_), _) => Some(Side::Right),
        };
        RemoteComment {
            id: self.id,
            in_reply_to: self.in_reply_to_id,
            author: self.user,
            body: self.body,
            path: self.path,
            side,
            line: self.line,
            start_line: self.start_line,
            created_at: self.created_at,
            html_url: self.html_url,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhSearchItem {
    author: GhSearchAuthor,
    #[serde(default)]
    is_draft: bool,
    number: u32,
    repository: GhSearchRepo,
    state: String,
    title: String,
    updated_at: String,
    url: String,
}

#[derive(Deserialize)]
struct GhSearchAuthor {
    login: String,
    #[serde(default)]
    is_bot: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhSearchRepo {
    name_with_owner: String,
}

impl GhSearchItem {
    fn into_item(self) -> Option<InboxItem> {
        let (owner, repo) = self.repository.name_with_owner.split_once('/')?;
        let author_is_bot = self.author.is_bot || self.author.login.ends_with("[bot]");
        Some(InboxItem {
            owner: owner.to_string(),
            repo: repo.to_string(),
            number: self.number,
            title: self.title,
            author: self.author.login,
            author_is_bot,
            is_draft: self.is_draft,
            state: self.state,
            updated_at: self.updated_at,
            head_sha: None,
            url: self.url,
        })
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
/// Login de GitHub: alfanumerico y guiones, 1 a 39 caracteres, sin guion inicial.
pub fn validate_login(login: &str) -> Result<(), AppError> {
    let valid = (1..=39).contains(&login.len())
        && !login.starts_with('-')
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if valid {
        Ok(())
    } else {
        Err(AppError::new(
            ErrorCode::InvalidInput,
            "Cuenta de GitHub invalida.",
        ))
    }
}

/// Quita el token de cualquier mensaje, por si gh lo repitiera.
fn redact(mut error: AppError, token: Option<&str>) -> AppError {
    if let Some(token) = token.filter(|t| !t.is_empty()) {
        error.message = error.message.replace(token, "[token]");
    }
    error
}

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

fn reviews_endpoint(pr: &PrRef) -> String {
    format!("repos/{}/{}/pulls/{}/reviews", pr.owner, pr.repo, pr.number)
}

#[derive(Deserialize)]
struct GhReview {
    id: u64,
    #[serde(default)]
    user: Option<GhAuthor>,
    #[serde(default)]
    commit_id: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
}

impl From<GhReview> for RemoteReview {
    fn from(r: GhReview) -> Self {
        Self {
            id: r.id,
            user: r.user.map(|u| u.login).unwrap_or_default(),
            commit_id: r.commit_id.unwrap_or_default(),
            body: r.body.unwrap_or_default(),
            html_url: r.html_url,
        }
    }
}
