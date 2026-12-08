use reviewlens_core::{AppError, ErrorCode, PrRef};
use url::Url;

const FORMAT_HINT: &str = "Usa el formato https://github.com/{owner}/{repo}/pull/{numero}.";

/// Valida una URL de PR de github.com y extrae owner, repo y numero.
///
/// Rechaza otros hosts, puertos, credenciales embebidas y segmentos con caracteres
/// fuera de los permitidos por GitHub, de modo que los valores resultantes son seguros
/// como argumentos de `gh` (nunca empiezan con `-`). Acepta las pestanas `/files`,
/// `/commits` y `/checks`, y descarta query y fragmento.
pub fn parse_pr_url(input: &str) -> Result<PrRef, AppError> {
    let invalid =
        |msg: &str| AppError::new(ErrorCode::InvalidInput, format!("{msg} {FORMAT_HINT}"));

    let url = Url::parse(input.trim()).map_err(|_| invalid("No es una URL valida."))?;
    if url.scheme() != "https" {
        return Err(invalid("La URL debe usar https."));
    }
    if url.host_str() != Some("github.com") {
        return Err(invalid("Solo se aceptan PRs de github.com."));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(invalid("La URL no puede incluir credenciales."));
    }
    if url.port().is_some() {
        return Err(invalid("La URL no puede incluir puerto."));
    }

    let mut segments: Vec<&str> = url
        .path_segments()
        .map(Iterator::collect)
        .unwrap_or_default();
    if segments.last() == Some(&"") {
        segments.pop();
    }

    let (owner, repo, number) = match segments.as_slice() {
        [owner, repo, "pull", number] => (*owner, *repo, *number),
        [
            owner,
            repo,
            "pull",
            number,
            "files" | "commits" | "checks",
            ..,
        ] => (*owner, *repo, *number),
        _ => return Err(invalid("La URL no corresponde a un pull request.")),
    };

    if !is_valid_owner(owner) {
        return Err(invalid("El owner tiene caracteres no validos."));
    }
    if !is_valid_repo(repo) {
        return Err(invalid(
            "El nombre del repositorio tiene caracteres no validos.",
        ));
    }
    let number = number
        .parse::<u32>()
        .ok()
        .filter(|n| *n > 0 && number.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| invalid("El numero de PR no es valido."))?;

    Ok(PrRef {
        owner: owner.to_string(),
        repo: repo.to_string(),
        number,
    })
}

/// Usuarios y organizaciones: alfanumericos y guiones, sin guion inicial, hasta 39.
fn is_valid_owner(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 39
        && !s.starts_with('-')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Repositorios: alfanumericos, `-`, `_` y `.`, sin `.`/`..` ni guion inicial, hasta 100.
fn is_valid_repo(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s != "."
        && s != ".."
        && !s.starts_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(url: &str) -> PrRef {
        parse_pr_url(url).unwrap_or_else(|e| panic!("{url}: {e}"))
    }

    #[test]
    fn accepts_canonical_and_tab_urls() {
        let expected = PrRef {
            owner: "octo-org".into(),
            repo: "my.repo_x".into(),
            number: 42,
        };
        assert_eq!(
            ok("https://github.com/octo-org/my.repo_x/pull/42"),
            expected
        );
        assert_eq!(
            ok("  https://github.com/octo-org/my.repo_x/pull/42/  "),
            expected
        );
        assert_eq!(
            ok("https://github.com/octo-org/my.repo_x/pull/42/files"),
            expected
        );
        assert_eq!(
            ok("https://github.com/octo-org/my.repo_x/pull/42/files?w=1#diff-abc"),
            expected
        );
        assert_eq!(
            ok("https://GitHub.com/octo-org/my.repo_x/pull/42"),
            expected
        );
    }

    #[test]
    fn rejects_other_hosts_schemes_and_credentials() {
        for url in [
            "http://github.com/o/r/pull/1",
            "https://gitlab.com/o/r/pull/1",
            "https://www.github.com/o/r/pull/1",
            "https://github.com.evil.com/o/r/pull/1",
            "https://user:pass@github.com/o/r/pull/1",
            "https://token@github.com/o/r/pull/1",
            "https://github.com:8443/o/r/pull/1",
            "file:///etc/passwd",
        ] {
            assert!(parse_pr_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn rejects_non_pr_paths_and_unsafe_segments() {
        for url in [
            "https://github.com/o/r",
            "https://github.com/o/r/issues/1",
            "https://github.com/o/r/pull/",
            "https://github.com/o/r/pull/0",
            "https://github.com/o/r/pull/-1",
            "https://github.com/o/r/pull/1abc",
            "https://github.com/o/r/pull/99999999999",
            "https://github.com/-o/r/pull/1",
            "https://github.com/o/--repo=x/pull/1",
            "https://github.com/o/../pull/1",
            "https://github.com/o%20x/r/pull/1",
            "https://github.com/o/r/pull/1/unknown",
            "not a url",
        ] {
            assert!(parse_pr_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn error_is_actionable() {
        let err = parse_pr_url("https://gitlab.com/o/r/pull/1").unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert!(
            err.message
                .contains("github.com/{owner}/{repo}/pull/{numero}")
        );
    }
}
