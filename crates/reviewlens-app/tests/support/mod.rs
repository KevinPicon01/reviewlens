//! Repositorio de prueba: origin con refs/pull/7/head y un clon local sin ese commit.
//! El remote del clon apunta a github.com/octo/demo y se reescribe al origin local con
//! `insteadOf`, como lo veria un usuario real.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use reviewlens_core::{FileChange, FileStatus, PrRef, PullRequestMeta, Snapshot};

pub fn git(dir: &Path, args: &[&str]) -> String {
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

pub struct Fixture {
    pub _root: tempfile::TempDir,
    pub origin: PathBuf,
    pub local: PathBuf,
    pub base: String,
    pub head: String,
}

pub fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let origin = root.path().join("origin");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "-b", "main"]);
    write(
        &origin,
        "app/models/user.rb",
        b"class User\n  def name\n    'a'\n  end\nend\n",
    );
    write(&origin, "lib/old_name.rb", b"uno\ndos\ntres\n");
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
    write(&origin, "app/models/nuevo.rb", b"class Nuevo\nend\n");
    git(&origin, &["add", "-A"]);
    git(&origin, &["commit", "-q", "-m", "pr"]);
    let head = git(&origin, &["rev-parse", "HEAD"]);
    git(&origin, &["update-ref", "refs/pull/7/head", &head]);
    git(&origin, &["checkout", "-q", "main"]);
    git(&origin, &["branch", "-q", "-D", "feature"]);

    let local = root.path().join("local");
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
    git(
        &local,
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/octo/demo.git",
        ],
    );
    git(
        &local,
        &[
            "config",
            &format!("url.{}.insteadOf", origin.display()),
            "https://github.com/octo/demo.git",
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

fn file(old: Option<&str>, new: Option<&str>, status: FileStatus) -> FileChange {
    FileChange {
        old_path: old.map(str::to_string),
        new_path: new.map(str::to_string),
        status,
        binary: false,
        mode_change: None,
        additions: 1,
        deletions: 1,
        hunks: vec![],
    }
}

pub fn snapshot(f: &Fixture) -> Snapshot {
    Snapshot {
        id: String::new(),
        pr: PrRef {
            owner: "octo".into(),
            repo: "demo".into(),
            number: 7,
        },
        meta: PullRequestMeta {
            title: "Cambia el nombre".into(),
            body: String::new(),
            author: "ana".into(),
            state: "OPEN".into(),
            is_draft: false,
            base_ref_name: "main".into(),
            head_ref_name: "feature".into(),
            base_sha: f.base.clone(),
            head_sha: f.head.clone(),
            url: "https://github.com/octo/demo/pull/7".into(),
            additions: 3,
            deletions: 1,
            changed_files: 3,
        },
        files: vec![
            file(
                Some("app/models/user.rb"),
                Some("app/models/user.rb"),
                FileStatus::Modified,
            ),
            file(
                Some("lib/old_name.rb"),
                Some("lib/new_name.rb"),
                FileStatus::Renamed,
            ),
            file(None, Some("app/models/nuevo.rb"), FileStatus::Added),
        ],
        diff_hash: "hash-1".into(),
        merge_base: None,
        imported_at: "2026-12-08T10:00:00Z".into(),
    }
}
