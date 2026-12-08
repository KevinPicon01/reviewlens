//! Contrato E1, casos 1 a 10 (tmp/test-first/E1-git-storage/casos.md).

use std::path::Path;
use std::process::Command;

use reviewlens_core::ErrorCode;
use reviewlens_git::{GitRepo, ViewLimits, remote_url_matches};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn write(dir: &Path, path: &str, content: &[u8]) {
    let full = dir.join(path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, content).unwrap();
}

struct Fixture {
    _root: tempfile::TempDir,
    origin: std::path::PathBuf,
    local: std::path::PathBuf,
    base: String,
    head: String,
}

/// origin: main con base; refs/pull/7/head con un commit que modifica, renombra,
/// agrega y elimina archivos. local: clon de main sin el commit del PR.
fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let origin = root.path().join("origin");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "-b", "main"]);
    write(
        &origin,
        "app/models/user.rb",
        b"class User\n  def name\n    'a'\n  end\nend\n",
    );
    write(&origin, "app/models/account.rb", b"class Account\nend\n");
    write(&origin, "lib/old_name.rb", b"uno\ndos\ntres\n");
    write(&origin, "lib/gone.rb", b"adios\n");
    write(&origin, "README.md", b"hola\n");
    git(&origin, &["add", "-A"]);
    git(&origin, &["commit", "-q", "-m", "base"]);
    let base = git(&origin, &["rev-parse", "HEAD"]);

    git(&origin, &["checkout", "-q", "-b", "feature"]);
    write(
        &origin,
        "app/models/user.rb",
        b"class User\n  def name\n    'b'\n  end\nend\n",
    );
    git(&origin, &["mv", "lib/old_name.rb", "lib/new_name.rb"]);
    git(&origin, &["rm", "-q", "lib/gone.rb"]);
    write(&origin, "app/models/.env", b"SECRET=1\n");
    write(&origin, "app/models/cert.pem", b"-----BEGIN-----\n");
    write(&origin, "app/models/big.bin", &vec![0u8; 1_200_000]);
    write(&origin, "app/models/logo.png", b"\x89PNG\r\n\x1a\n\0\0\0");
    std::os::unix::fs::symlink("/etc/passwd", origin.join("app/models/link")).unwrap();
    git(&origin, &["add", "-A"]);
    git(&origin, &["commit", "-q", "-m", "pr"]);
    let head = git(&origin, &["rev-parse", "HEAD"]);
    git(&origin, &["update-ref", "refs/pull/7/head", &head]);
    git(&origin, &["checkout", "-q", "main"]);
    git(&origin, &["branch", "-q", "-D", "feature"]);

    let local = root.path().join("local");
    // --no-local: sin hardlinks del object store, como un clon real (no trae refs/pull).
    git(
        root.path(),
        &[
            "clone",
            "-q",
            "--no-local",
            origin.to_str().unwrap(),
            "local",
        ],
    );
    Fixture {
        _root: root,
        origin,
        local,
        base,
        head,
    }
}

async fn open(path: &Path) -> GitRepo {
    GitRepo::open(path).await.unwrap()
}

// --- Casos 1 a 4 ---

#[tokio::test]
async fn reads_blob_at_sha() {
    let f = fixture();
    let repo = open(&f.local).await;
    let bytes = repo.read_blob(&f.base, "app/models/user.rb").await.unwrap();
    assert_eq!(bytes, b"class User\n  def name\n    'a'\n  end\nend\n");
}

#[tokio::test]
async fn missing_blob_is_not_found() {
    let f = fixture();
    let repo = open(&f.local).await;
    let err = repo.read_blob(&f.base, "no/existe.rb").await.unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
}

#[tokio::test]
async fn rejects_invalid_sha_and_paths() {
    let f = fixture();
    let repo = open(&f.local).await;
    for sha in [
        "",
        "abc",
        "HEAD",
        "--output=x",
        &"g".repeat(40),
        &f.base[..39],
    ] {
        assert_eq!(
            repo.read_blob(sha, "README.md").await.unwrap_err().code,
            ErrorCode::InvalidInput,
            "{sha}"
        );
        assert_eq!(
            repo.has_commit(sha).await.unwrap_err().code,
            ErrorCode::InvalidInput,
            "{sha}"
        );
    }
    for path in [
        "",
        "/etc/passwd",
        "../x",
        "a/../../x",
        "a\0b",
        "./README.md",
    ] {
        assert_eq!(
            repo.read_blob(&f.base, path).await.unwrap_err().code,
            ErrorCode::InvalidInput,
            "{path:?}"
        );
    }
}

#[tokio::test]
async fn has_commit_reports_presence() {
    let f = fixture();
    let repo = open(&f.local).await;
    assert!(repo.has_commit(&f.base).await.unwrap());
    assert!(!repo.has_commit(&f.head).await.unwrap());
}

// --- Caso 5 ---

#[tokio::test]
async fn fetch_pr_uses_dedicated_refs_and_keeps_user_state() {
    let f = fixture();
    // Estado del usuario: rama propia con cambios sin commitear en el index y working tree.
    git(&f.local, &["checkout", "-q", "-b", "mi-rama"]);
    write(&f.local, "README.md", b"cambio local\n");
    git(&f.local, &["add", "README.md"]);
    let head_before = git(&f.local, &["rev-parse", "HEAD"]);
    let branches_before = git(&f.local, &["branch", "--list"]);
    let status_before = git(&f.local, &["status", "--porcelain"]);

    let repo = open(&f.local).await;
    repo.fetch_pr(7, "main").await.unwrap();

    assert!(repo.has_commit(&f.head).await.unwrap());
    assert_eq!(
        git(&f.local, &["rev-parse", "refs/reviewlens/pr/7/head"]),
        f.head
    );
    assert_eq!(
        git(&f.local, &["rev-parse", "refs/reviewlens/pr/7/base"]),
        f.base
    );
    assert_eq!(git(&f.local, &["rev-parse", "HEAD"]), head_before);
    assert_eq!(git(&f.local, &["branch", "--list"]), branches_before);
    assert_eq!(git(&f.local, &["status", "--porcelain"]), status_before);
    assert_eq!(
        std::fs::read(f.local.join("README.md")).unwrap(),
        b"cambio local\n"
    );
}

#[tokio::test]
async fn fetch_pr_rejects_invalid_base_ref() {
    let f = fixture();
    let repo = open(&f.local).await;
    for bad in [
        "",
        "-x",
        "main..x",
        "a b",
        "refs/heads/x:refs/heads/y",
        "x~1",
    ] {
        assert_eq!(
            repo.fetch_pr(7, bad).await.unwrap_err().code,
            ErrorCode::InvalidInput,
            "{bad}"
        );
    }
    let _ = &f.origin;
}

// --- Caso 6 ---

#[test]
fn remote_url_matching() {
    for url in [
        "https://github.com/Octo-Org/My.Repo.git",
        "https://github.com/octo-org/my.repo",
        "git@github.com:octo-org/my.repo.git",
        "ssh://git@github.com/octo-org/my.repo.git",
        "https://user@github.com/octo-org/my.repo.git",
    ] {
        assert!(remote_url_matches(url, "octo-org", "my.repo"), "{url}");
    }
    for url in [
        "https://github.com/octo-org/my.repo-fork.git",
        "https://github.com/other/my.repo.git",
        "https://gitlab.com/octo-org/my.repo.git",
        "git@github.com:octo-org/my.repo/extra.git",
    ] {
        assert!(!remote_url_matches(url, "octo-org", "my.repo"), "{url}");
    }
}

#[tokio::test]
async fn remote_matches_reads_configured_remotes() {
    let f = fixture();
    git(
        &f.local,
        &[
            "remote",
            "add",
            "upstream",
            "git@github.com:octo-org/demo.git",
        ],
    );
    let repo = open(&f.local).await;
    assert!(repo.remote_matches("octo-org", "demo").await.unwrap());
    assert!(!repo.remote_matches("octo-org", "otro").await.unwrap());
}

#[tokio::test]
async fn open_rejects_non_repositories() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        GitRepo::open(dir.path()).await.unwrap_err().code,
        ErrorCode::InvalidInput
    );
    assert_eq!(
        GitRepo::open(Path::new("relativo")).await.unwrap_err().code,
        ErrorCode::InvalidInput
    );
}

// --- Casos 7 y 8 ---

#[tokio::test]
async fn code_context_returns_real_line_numbers_and_clamps() {
    let f = fixture();
    let repo = open(&f.local).await;
    repo.fetch_pr(7, "main").await.unwrap();

    let right = repo
        .code_context(&f.head, "app/models/user.rb", 2, 3)
        .await
        .unwrap();
    assert!(!right.binary);
    assert_eq!(right.total_lines, 5);
    let got: Vec<(u32, &str)> = right
        .lines
        .iter()
        .map(|l| (l.number, l.content.as_str()))
        .collect();
    assert_eq!(got, [(2, "  def name"), (3, "    'b'")]);

    // Rango fuera del archivo se recorta.
    let clamped = repo
        .code_context(&f.head, "app/models/user.rb", 4, 99)
        .await
        .unwrap();
    assert_eq!(
        clamped.lines.iter().map(|l| l.number).collect::<Vec<_>>(),
        [4, 5]
    );
    let empty = repo
        .code_context(&f.head, "app/models/user.rb", 50, 60)
        .await
        .unwrap();
    assert!(empty.lines.is_empty());

    // Lado anterior de un renombre: ruta anterior en el SHA base.
    let left = repo
        .code_context(&f.base, "lib/old_name.rb", 1, 3)
        .await
        .unwrap();
    assert_eq!(left.lines[2].content, "tres");
}

#[tokio::test]
async fn code_context_marks_binary() {
    let f = fixture();
    let repo = open(&f.local).await;
    repo.fetch_pr(7, "main").await.unwrap();
    let ctx = repo
        .code_context(&f.head, "app/models/logo.png", 1, 10)
        .await
        .unwrap();
    assert!(ctx.binary);
    assert!(ctx.lines.is_empty());
}

#[tokio::test]
async fn merge_base_is_computed() {
    let f = fixture();
    let repo = open(&f.local).await;
    repo.fetch_pr(7, "main").await.unwrap();
    assert_eq!(repo.merge_base(&f.base, &f.head).await.unwrap(), f.base);
}

// --- Casos 9 y 10 ---

#[tokio::test]
async fn view_contains_changed_files_and_siblings_without_secrets() {
    let f = fixture();
    let repo = open(&f.local).await;
    repo.fetch_pr(7, "main").await.unwrap();
    let dest = tempfile::tempdir().unwrap();
    let changed = [
        "app/models/user.rb".to_string(),
        "lib/new_name.rb".to_string(),
    ];
    let report = repo
        .materialize_view(&f.head, &changed, dest.path(), ViewLimits::default())
        .await
        .unwrap();

    let d = dest.path();
    assert_eq!(
        std::fs::read(d.join("app/models/user.rb")).unwrap(),
        b"class User\n  def name\n    'b'\n  end\nend\n"
    );
    assert!(d.join("lib/new_name.rb").exists());
    assert!(
        d.join("app/models/account.rb").exists(),
        "hermano del archivo cambiado"
    );
    assert!(!d.join("lib/gone.rb").exists(), "eliminado en head");
    assert!(
        !d.join("lib/old_name.rb").exists(),
        "ruta anterior del renombre"
    );
    assert!(
        !d.join("README.md").exists(),
        "fuera de los directorios cambiados"
    );
    assert!(!d.join("app/models/.env").exists());
    assert!(!d.join("app/models/cert.pem").exists());
    assert!(
        d.join("app/models/link").symlink_metadata().is_err(),
        "symlink no materializado"
    );
    assert!(
        !d.join("app/models/big.bin").exists(),
        "supera el tope por archivo"
    );
    assert!(
        report
            .skipped
            .iter()
            .any(|(p, _)| p == "app/models/big.bin"),
        "{:?}",
        report.skipped
    );
    assert!(report.files.contains(&"app/models/user.rb".to_string()));
}

#[tokio::test]
async fn view_respects_total_limit() {
    let f = fixture();
    let repo = open(&f.local).await;
    repo.fetch_pr(7, "main").await.unwrap();
    let dest = tempfile::tempdir().unwrap();
    let changed = ["app/models/user.rb".to_string()];
    let limits = ViewLimits {
        max_file_bytes: 1024 * 1024,
        max_total_bytes: 60,
    };
    let report = repo
        .materialize_view(&f.head, &changed, dest.path(), limits)
        .await
        .unwrap();
    let total: u64 = report
        .files
        .iter()
        .map(|p| std::fs::metadata(dest.path().join(p)).unwrap().len())
        .sum();
    assert!(total <= 60, "total {total}");
    assert!(
        report.files.contains(&"app/models/user.rb".to_string()),
        "los cambiados van primero"
    );
    assert!(!report.skipped.is_empty());
}

#[tokio::test]
async fn remote_matching_uses_configured_url_not_rewritten() {
    let f = fixture();
    git(
        &f.local,
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/octo-org/demo.git",
        ],
    );
    let origin = f.origin.to_str().unwrap();
    git(
        &f.local,
        &[
            "config",
            &format!("url.{origin}.insteadOf"),
            "https://github.com/octo-org/demo.git",
        ],
    );
    let repo = open(&f.local).await;
    assert_eq!(
        repo.remote_for("octo-org", "demo")
            .await
            .unwrap()
            .as_deref(),
        Some("origin")
    );
    // El fetch usa la URL reescrita: funciona contra el origin local.
    repo.fetch_pr(7, "main").await.unwrap();
    assert!(repo.has_commit(&f.head).await.unwrap());
}

// Contrato E4b, caso 13
#[tokio::test]
async fn pin_and_unpin_reject_invalid_shas() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    let repo = GitRepo::open(dir.path()).await.unwrap();
    for bad in ["zz", "refs/heads/main", "-d", "../x"] {
        assert_eq!(
            repo.pin_head(7, bad).await.unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            repo.unpin_head(7, bad).await.unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }
}
