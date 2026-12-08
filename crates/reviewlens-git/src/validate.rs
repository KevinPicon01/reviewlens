//! Validacion de valores externos antes de pasarlos a git.

use reviewlens_core::{AppError, ErrorCode};

/// SHA-1 (40) o SHA-256 (64) en hexadecimal.
pub fn validate_sha(sha: &str) -> Result<(), AppError> {
    let ok = matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| b.is_ascii_hexdigit());
    if ok {
        Ok(())
    } else {
        Err(invalid("SHA invalido."))
    }
}

/// Ruta relativa al repositorio, sin componentes `.`/`..`, vacios ni NUL.
pub fn validate_path(path: &str) -> Result<(), AppError> {
    let ok = !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\0')
        && path
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != "..");
    if ok {
        Ok(())
    } else {
        Err(invalid("Ruta de archivo invalida."))
    }
}

/// Nombre de rama conservador (subconjunto de `git check-ref-format`).
pub fn validate_branch(name: &str) -> Result<(), AppError> {
    let ok = !name.is_empty()
        && name.len() <= 255
        && !name.starts_with(['-', '/', '.'])
        && !name.ends_with(['/', '.'])
        && !name.ends_with(".lock")
        && !name.contains("..")
        && !name.contains("//")
        && !name.contains("@{")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'));
    if ok {
        Ok(())
    } else {
        Err(invalid("Nombre de rama invalido."))
    }
}

pub fn validate_remote_name(name: &str) -> Result<(), AppError> {
    let ok = !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if ok {
        Ok(())
    } else {
        Err(invalid("Nombre de remote invalido."))
    }
}

fn invalid(message: &str) -> AppError {
    AppError::new(ErrorCode::InvalidInput, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branches() {
        for ok in ["main", "feat/x-1", "release_2.0"] {
            assert!(validate_branch(ok).is_ok(), "{ok}");
        }
        for bad in [".hidden", "x.lock", "a//b", "a@{1}", "x^", "x:y"] {
            assert!(validate_branch(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn remotes() {
        assert!(validate_remote_name("origin").is_ok());
        assert!(validate_remote_name("-c").is_err());
        assert!(validate_remote_name("a b").is_err());
    }

    #[test]
    fn sha256_is_accepted() {
        assert!(validate_sha(&"a".repeat(64)).is_ok());
    }
}
