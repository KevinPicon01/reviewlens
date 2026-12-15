//! Contrato de las acciones de la configuracion guiada: cada una abre la Terminal con un
//! comando fijo del catalogo, nunca con texto recibido de la interfaz.

use reviewlens_agents::catalog::{
    CATALOG, PackageManager, Platform, parse_os_release, setup_command_for, terminal_launchers,
};
use reviewlens_core::{AgentKind, SetupAction};

const MAC: Platform = Platform::Macos;
const APT: Platform = Platform::Linux(Some(PackageManager::Apt));

fn cmd(action: SetupAction, platform: Platform) -> Option<String> {
    setup_command_for(action, platform)
}

#[test]
fn macos_tools_use_homebrew_and_xcode() {
    assert_eq!(
        cmd(SetupAction::GhInstall, MAC).as_deref(),
        Some("brew install gh")
    );
    assert_eq!(
        cmd(SetupAction::GitInstall, MAC).as_deref(),
        Some("xcode-select --install")
    );
}

#[test]
fn linux_tools_use_the_distro_package_manager() {
    assert_eq!(
        cmd(SetupAction::GhInstall, APT).as_deref(),
        Some("sudo apt install -y gh")
    );
    assert_eq!(
        cmd(SetupAction::GitInstall, APT).as_deref(),
        Some("sudo apt install -y git")
    );
    let dnf = Platform::Linux(Some(PackageManager::Dnf));
    assert_eq!(
        cmd(SetupAction::GhInstall, dnf).as_deref(),
        Some("sudo dnf install -y gh")
    );
    let pacman = Platform::Linux(Some(PackageManager::Pacman));
    assert_eq!(
        cmd(SetupAction::GhInstall, pacman).as_deref(),
        Some("sudo pacman -S --noconfirm github-cli")
    );
    // Sin gestor conocido no se inventa un comando: la guia explica el paso a mano.
    assert_eq!(cmd(SetupAction::GhInstall, Platform::Linux(None)), None);
    assert_eq!(cmd(SetupAction::GitInstall, Platform::Linux(None)), None);
}

#[test]
fn login_and_agents_are_the_same_everywhere() {
    use SetupAction::{AgentInstall, AgentLogin};
    for p in [MAC, APT, Platform::Linux(None)] {
        assert_eq!(
            cmd(SetupAction::GhLogin, p).as_deref(),
            Some("gh auth login --hostname github.com --git-protocol https --web")
        );
        assert_eq!(
            cmd(
                AgentInstall {
                    agent: AgentKind::ClaudeCode
                },
                p
            )
            .as_deref(),
            Some("npm install -g @anthropic-ai/claude-code")
        );
        assert_eq!(
            cmd(
                AgentInstall {
                    agent: AgentKind::Codex
                },
                p
            )
            .as_deref(),
            Some("npm install -g @openai/codex")
        );
        assert_eq!(
            cmd(
                AgentLogin {
                    agent: AgentKind::Codex
                },
                p
            )
            .as_deref(),
            Some("codex login")
        );
        assert_eq!(
            cmd(
                AgentLogin {
                    agent: AgentKind::ClaudeCode
                },
                p
            )
            .as_deref(),
            Some("claude")
        );
        // Sin adaptador no se ofrece instalar ni iniciar sesion.
        assert_eq!(
            cmd(
                AgentInstall {
                    agent: AgentKind::Copilot
                },
                p
            ),
            None
        );
        assert_eq!(
            cmd(
                AgentLogin {
                    agent: AgentKind::Copilot
                },
                p
            ),
            None
        );
    }
}

#[test]
fn os_release_detects_the_package_manager() {
    let ubuntu = "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n";
    assert_eq!(parse_os_release(ubuntu), Some(PackageManager::Apt));
    assert_eq!(
        parse_os_release("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"),
        Some(PackageManager::Apt)
    );
    assert_eq!(parse_os_release("ID=fedora\n"), Some(PackageManager::Dnf));
    assert_eq!(
        parse_os_release("ID=rocky\nID_LIKE=\"rhel centos fedora\"\n"),
        Some(PackageManager::Dnf)
    );
    assert_eq!(parse_os_release("ID=arch\n"), Some(PackageManager::Pacman));
    assert_eq!(
        parse_os_release("ID=manjaro\nID_LIKE=arch\n"),
        Some(PackageManager::Pacman)
    );
    assert_eq!(parse_os_release("ID=nixos\n"), None);
    assert_eq!(parse_os_release(""), None);
}

#[test]
fn every_command_is_plain_text() {
    let mut all: Vec<String> = Vec::new();
    for p in [
        MAC,
        APT,
        Platform::Linux(Some(PackageManager::Dnf)),
        Platform::Linux(Some(PackageManager::Pacman)),
    ] {
        for a in [
            SetupAction::GhInstall,
            SetupAction::GhLogin,
            SetupAction::GitInstall,
        ] {
            all.extend(cmd(a, p));
        }
    }
    for s in CATALOG {
        all.push(s.install_command.to_string());
        all.push(s.login_command.to_string());
    }
    for c in all {
        assert!(
            c.chars()
                .all(|ch| ch.is_ascii_alphanumeric() || " -@/._".contains(ch)),
            "caracter no permitido en {c:?}"
        );
    }
}

#[test]
fn macos_opens_terminal_with_applescript() {
    let launchers = terminal_launchers(MAC, "brew install gh");
    assert_eq!(launchers.len(), 1);
    let (program, args) = &launchers[0];
    assert_eq!(program, "/usr/bin/osascript");
    assert_eq!(args[0], "-e");
    assert!(args[1].contains("tell application \"Terminal\""));
    assert!(args[1].contains("do script \"brew install gh\""));
}

#[test]
fn linux_tries_known_terminals_and_keeps_the_window_open() {
    let launchers = terminal_launchers(APT, "sudo apt install -y gh");
    let programs: Vec<&str> = launchers.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        programs,
        vec![
            "x-terminal-emulator",
            "gnome-terminal",
            "konsole",
            "xfce4-terminal",
            "kitty",
            "alacritty",
            "xterm"
        ]
    );
    for (program, args) in &launchers {
        // El comando va como un solo argumento de `sh -c`, nunca concatenado en otra shell.
        let pos = args
            .iter()
            .position(|a| a == "-c")
            .unwrap_or_else(|| panic!("{program}: {args:?}"));
        assert_eq!(args[pos - 1], "sh", "{program}");
        assert!(
            args[pos + 1].starts_with("sudo apt install -y gh;"),
            "{program}: {args:?}"
        );
        assert!(
            args[pos + 1].contains("read"),
            "la ventana debe quedar abierta: {program}"
        );
    }
}
