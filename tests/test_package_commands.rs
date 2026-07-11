//! Integration tests for `PackageManager` command generation.
//!
//! These live in `tests/` (not `src/tests/`) so they exercise the crate's
//! public API the way an external consumer would — via `pac_manager::...`
//! paths. They cover the edge cases that unit tests in `test_package_manager`
//! don't reach: empty package names, shell-special characters, and the
//! AUR-vs-Official routing decision.

use pac_manager::core::package_manager::{AurHelper, PackageManager};

// ── install_cmd ──────────────────────────────────────────────────────────────

#[test]
fn install_cmd_with_no_aur_helper_uses_sudo_pacman() {
    // When no AUR helper is detected (AurHelper::None), install should
    // fall back to `sudo pacman -S --noconfirm <name>`.
    let pm = PackageManager {
        aur_helper: AurHelper::None,
    };
    let cmd = pm.install_cmd("neovim");
    assert_eq!(cmd, vec!["sudo", "pacman", "-S", "--noconfirm", "neovim"]);
}

#[test]
fn install_cmd_with_yay_uses_yay_directly() {
    let pm = PackageManager {
        aur_helper: AurHelper::Yay,
    };
    let cmd = pm.install_cmd("neovim");
    assert_eq!(cmd, vec!["yay", "-S", "--noconfirm", "neovim"]);
}

#[test]
fn install_cmd_with_paru_uses_paru_directly() {
    let pm = PackageManager {
        aur_helper: AurHelper::Paru,
    };
    let cmd = pm.install_cmd("neovim");
    assert_eq!(cmd, vec!["paru", "-S", "--noconfirm", "neovim"]);
}

#[test]
fn install_cmd_preserves_empty_name() {
    // An empty package name is a caller bug, but the command builder should
    // still produce a syntactically valid command rather than panic. The
    // shell will reject it; we just verify no panic + correct structure.
    let pm = PackageManager {
        aur_helper: AurHelper::None,
    };
    let cmd = pm.install_cmd("");
    assert_eq!(cmd, vec!["sudo", "pacman", "-S", "--noconfirm", ""]);
}

#[test]
fn install_cmd_preserves_special_characters() {
    // Package names with shell-special characters should be passed through
    // verbatim — the command is displayed to the user for confirmation and
    // then exec'd without a shell, so no injection risk. We verify the name
    // is not mangled or escaped.
    let pm = PackageManager {
        aur_helper: AurHelper::None,
    };
    let cmd = pm.install_cmd("foo;rm -rf /");
    assert_eq!(cmd.last().unwrap(), "foo;rm -rf /");
}

// ── remove_cmd ───────────────────────────────────────────────────────────────

#[test]
fn remove_cmd_always_uses_sudo_pacman_rns() {
    // Removal always goes through pacman (not the AUR helper), because AUR
    // helpers delegate to pacman for removal anyway.
    let pm = PackageManager {
        aur_helper: AurHelper::Yay,
    };
    let cmd = pm.remove_cmd("neovim");
    assert_eq!(cmd, vec!["sudo", "pacman", "-Rns", "--noconfirm", "neovim"]);
}

#[test]
fn remove_cmd_with_empty_name_does_not_panic() {
    let pm = PackageManager {
        aur_helper: AurHelper::None,
    };
    let cmd = pm.remove_cmd("");
    assert_eq!(cmd, vec!["sudo", "pacman", "-Rns", "--noconfirm", ""]);
}

// ── upgrade_cmd ──────────────────────────────────────────────────────────────

#[test]
fn upgrade_cmd_with_aur_helper_uses_helper_syu() {
    let pm = PackageManager {
        aur_helper: AurHelper::Yay,
    };
    let cmd = pm.upgrade_cmd();
    assert_eq!(cmd, vec!["yay", "-Syu", "--noconfirm"]);
}

#[test]
fn upgrade_cmd_without_aur_helper_uses_sudo_pacman_syu() {
    let pm = PackageManager {
        aur_helper: AurHelper::None,
    };
    let cmd = pm.upgrade_cmd();
    assert_eq!(cmd, vec!["sudo", "pacman", "-Syu", "--noconfirm"]);
}

// ── remove_orphans_cmd ───────────────────────────────────────────────────────

#[test]
fn remove_orphans_cmd_uses_bash_c_subshell() {
    // The orphan-removal command is `bash -c 'sudo pacman -Rns --noconfirm
    // $(pacman -Qdtq)'` because the $(...) needs shell expansion. This is
    // the one place a shell is intentionally involved.
    let pm = PackageManager {
        aur_helper: AurHelper::None,
    };
    let cmd = pm.remove_orphans_cmd();
    assert_eq!(cmd.len(), 3);
    assert_eq!(cmd[0], "bash");
    assert_eq!(cmd[1], "-c");
    assert!(cmd[2].contains("pacman -Rns"));
    assert!(cmd[2].contains("pacman -Qdtq"));
}

// ── paccache_clean_cmd ───────────────────────────────────────────────────────

#[test]
fn paccache_clean_cmd_includes_keep_count() {
    let cmd = PackageManager::paccache_clean_cmd(3);
    assert_eq!(cmd, vec!["sudo", "paccache", "-r", "-k3"]);
}

#[test]
fn paccache_clean_cmd_with_keep_zero_is_valid() {
    // keep=0 is paccache's "remove everything" mode. We verify the command
    // is built correctly (the caller decides whether keep=0 is safe).
    let cmd = PackageManager::paccache_clean_cmd(0);
    assert_eq!(cmd, vec!["sudo", "paccache", "-r", "-k0"]);
}

// ── run_action edge cases ────────────────────────────────────────────────────

#[test]
fn run_action_with_empty_command_returns_failure() {
    let (success, lines) = PackageManager::run_action(&[]);
    assert!(!success, "empty command should report failure");
    assert!(
        !lines.is_empty(),
        "empty command should produce an error message"
    );
    assert!(lines[0].to_lowercase().contains("no command"));
}

#[test]
fn run_action_with_nonexistent_binary_returns_failure() {
    let cmd = vec![
        "this-binary-does-not-exist-12345".to_string(),
        "--flag".to_string(),
    ];
    let (success, lines) = PackageManager::run_action(&cmd);
    assert!(!success, "missing binary should report failure");
    assert!(
        !lines.is_empty(),
        "missing binary should produce an error message"
    );
    assert!(lines[0].to_lowercase().contains("failed"));
}
