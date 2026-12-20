//! Actualizacion automatica desde la copia del repo: cuando actualizar, que instalar y como
//! reemplazar la app sin dejarla rota.

use std::path::{Path, PathBuf};

use reviewlens_app::updater::{
    Decision, InstallTarget, RepoState, build_path, decide, install_target,
};

fn state() -> RepoState {
    RepoState {
        branch: Some("main".into()),
        dirty: false,
        head: "aaa".into(),
        remote: "bbb".into(),
        fast_forward: true,
        built: "aaa".into(),
    }
}

#[test]
fn updates_when_origin_main_moved_ahead() {
    assert_eq!(
        decide(&state()),
        Decision::Update {
            merge: true,
            to: "bbb".into()
        }
    );
}

#[test]
fn up_to_date_when_the_running_build_is_origin_main() {
    let s = RepoState {
        head: "bbb".into(),
        built: "bbb".into(),
        ..state()
    };
    assert_eq!(decide(&s), Decision::UpToDate);
}

#[test]
fn rebuilds_when_checkout_is_current_but_the_app_is_older() {
    // Un build anterior fallo, o alguien hizo git pull a mano.
    let s = RepoState {
        head: "bbb".into(),
        built: "aaa".into(),
        ..state()
    };
    assert_eq!(
        decide(&s),
        Decision::Update {
            merge: false,
            to: "bbb".into()
        }
    );
}

#[test]
fn never_touches_a_checkout_someone_is_working_on() {
    for s in [
        RepoState {
            branch: Some("feat/x".into()),
            ..state()
        },
        RepoState {
            branch: None,
            ..state()
        },
        RepoState {
            dirty: true,
            ..state()
        },
        RepoState {
            fast_forward: false,
            ..state()
        },
    ] {
        assert!(matches!(decide(&s), Decision::Skip(_)), "{s:?}");
    }
}

#[test]
fn install_target_is_the_running_bundle_or_the_binary_inside_the_checkout() {
    let repo = Path::new("/u/reviewlens");
    assert_eq!(
        install_target(
            Path::new("/Applications/ReviewLens.app/Contents/MacOS/reviewlens-desktop"),
            repo
        ),
        Some(InstallTarget::Bundle(PathBuf::from(
            "/Applications/ReviewLens.app"
        )))
    );
    // El build reescribe este bundle: no hace falta copiarlo.
    assert_eq!(
        install_target(
            Path::new(
                "/u/reviewlens/target/release/bundle/macos/ReviewLens.app/Contents/MacOS/reviewlens-desktop"
            ),
            repo
        ),
        Some(InstallTarget::InPlace)
    );
    assert_eq!(
        install_target(
            Path::new("/u/reviewlens/target/release/reviewlens-desktop"),
            repo
        ),
        Some(InstallTarget::InPlace)
    );
    // Instalado con un .deb: actualizarlo pide sudo.
    assert_eq!(
        install_target(Path::new("/usr/bin/reviewlens-desktop"), repo),
        None
    );
}

#[test]
fn build_path_lists_tool_dirs_once_then_the_system() {
    let path = build_path(&[
        PathBuf::from("/home/u/.nvm/versions/node/v22/bin/node"),
        PathBuf::from("/home/u/.nvm/versions/node/v22/bin/pnpm"),
        PathBuf::from("/home/u/.cargo/bin/cargo"),
    ]);
    assert_eq!(
        path,
        "/home/u/.nvm/versions/node/v22/bin:/home/u/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin"
    );
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn replace_bundle_swaps_and_keeps_the_old_one_on_failure() {
    use reviewlens_app::updater::replace_bundle;
    let dir = std::env::temp_dir().join(format!("rl-upd-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = dir.join("build/ReviewLens.app");
    let installed = dir.join("Apps/ReviewLens.app");
    std::fs::create_dir_all(new.join("Contents")).unwrap();
    std::fs::create_dir_all(installed.join("Contents")).unwrap();
    std::fs::write(new.join("Contents/v"), "nueva").unwrap();
    std::fs::write(installed.join("Contents/v"), "vieja").unwrap();

    replace_bundle(&new, &installed).await.unwrap();
    assert_eq!(
        std::fs::read_to_string(installed.join("Contents/v")).unwrap(),
        "nueva"
    );
    let leftovers: Vec<_> = std::fs::read_dir(dir.join("Apps")).unwrap().collect();
    assert_eq!(leftovers.len(), 1, "no deja copias temporales");

    let missing = dir.join("build/NoExiste.app");
    assert!(replace_bundle(&missing, &installed).await.is_err());
    assert_eq!(
        std::fs::read_to_string(installed.join("Contents/v")).unwrap(),
        "nueva"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
