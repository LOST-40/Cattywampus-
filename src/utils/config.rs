use crate::intelligence::anomaly_detector::Thresholds;
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Deserialize, Default)]
pub struct AppConfig {
    #[serde(default)]
    pub thresholds: ThresholdsConfig,
    #[serde(default)]
    pub notifications: NotificationsConfig,
    #[serde(default)]
    pub monitoring: MonitoringConfig,
    #[serde(default)]
    pub keybinds: KeybindsConfig,
    #[serde(default)]
    pub snapshots: SnapshotsConfig,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct SnapshotsConfig {
    /// Maximum number of snapshots to keep; oldest are pruned automatically.
    pub keep_count: usize,
    /// Default label prefix for auto-created snapshots.
    pub auto_label: String,
    /// paccache: how many old versions to keep when cleaning cache.
    pub paccache_keep: u32,
}

impl Default for SnapshotsConfig {
    fn default() -> Self {
        Self {
            keep_count: 20,
            auto_label: "manual".into(),
            paccache_keep: 2,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct ThresholdsConfig {
    pub cpu_warn: f32,
    pub cpu_crit: f32,
    pub mem_warn: f32,
    pub mem_crit: f32,
    pub disk_warn: f32,
    pub disk_crit: f32,
    pub swap_warn: f32,
    pub load_warn: f32,
    pub load_crit: f32,
    pub proc_cpu_crit: f32,
    pub proc_mem_crit: f32,
}

impl Default for ThresholdsConfig {
    fn default() -> Self {
        let t = Thresholds::default();
        Self {
            cpu_warn: t.cpu_warn,
            cpu_crit: t.cpu_crit,
            mem_warn: t.mem_warn,
            mem_crit: t.mem_crit,
            disk_warn: t.disk_warn,
            disk_crit: t.disk_crit,
            swap_warn: t.swap_warn,
            load_warn: t.load_warn,
            load_crit: t.load_crit,
            proc_cpu_crit: t.proc_cpu_crit,
            proc_mem_crit: t.proc_mem_crit,
        }
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct NotificationsConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub disk_alert: bool,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct MonitoringConfig {
    pub stats_interval_secs: u64,
    pub history_keep_records: usize,
    /// TUI poll interval in milliseconds (how fast input is checked)
    #[serde(default = "default_refresh_rate")]
    pub refresh_rate_ms: u64,
}

fn default_refresh_rate() -> u64 {
    150
}

impl Default for MonitoringConfig {
    fn default() -> Self {
        Self {
            stats_interval_secs: 1,
            history_keep_records: 10_000,
            refresh_rate_ms: 150,
        }
    }
}

/// Keybind configuration — every action maps to a single character key.
/// Defaults mirror the original hardcoded keys.
/// Only single-char bindings are supported (modifier keys are not configurable).
#[derive(Debug, Deserialize, Clone)]
pub struct KeybindsConfig {
    // Global
    #[serde(default = "kb_quit")]
    pub quit: char,
    #[serde(default = "kb_refresh")]
    pub refresh: char,
    // Packages
    #[serde(default = "kb_install")]
    pub pkg_install: char,
    #[serde(default = "kb_remove")]
    pub pkg_remove: char,
    #[serde(default = "kb_upgrade")]
    pub pkg_upgrade: char,
    #[serde(default = "kb_orphans")]
    pub pkg_orphans: char,
    #[serde(default = "kb_files")]
    pub pkg_files: char,
    #[serde(default = "kb_search")]
    pub search: char,
    // Processes
    #[serde(default = "kb_sort_cpu")]
    pub proc_sort_cpu: char,
    #[serde(default = "kb_sort_mem")]
    pub proc_sort_mem: char,
    #[serde(default = "kb_sort_pid")]
    pub proc_sort_pid: char,
    #[serde(default = "kb_sort_name")]
    pub proc_sort_name: char,
    #[serde(default = "kb_kill")]
    pub proc_kill: char,
    // Services
    #[serde(default = "kb_svc_start")]
    pub svc_start_enter: bool, // always Enter
    #[serde(default = "kb_svc_stop")]
    pub svc_stop: char,
    #[serde(default = "kb_svc_restart")]
    pub svc_restart: char,
    #[serde(default = "kb_svc_enable")]
    pub svc_enable: char,
    #[serde(default = "kb_svc_disable")]
    pub svc_disable: char,
    #[serde(default = "kb_svc_journal")]
    pub svc_journal: char,
    #[serde(default = "kb_svc_filter_all")]
    pub svc_filter_all: char,
    #[serde(default = "kb_svc_filter_active")]
    pub svc_filter_active: char,
    #[serde(default = "kb_svc_filter_failed")]
    pub svc_filter_failed: char,
    #[serde(default = "kb_svc_clear_journal")]
    pub svc_clear_journal: char,
    // Snapshots
    #[serde(default = "kb_snap_create")]
    pub snap_create: char,
    #[serde(default = "kb_snap_diff")]
    pub snap_diff: char,
    // Log
    #[serde(default = "kb_log_all")]
    pub log_all: char,
    #[serde(default = "kb_log_installs")]
    pub log_installs: char,
    #[serde(default = "kb_log_upgrades")]
    pub log_upgrades: char,
    #[serde(default = "kb_log_removes")]
    pub log_removes: char,
    #[serde(default = "kb_log_warnings")]
    pub log_warnings: char,
    // Config tab
    #[serde(default = "kb_backup")]
    pub cfg_backup: char,
    // Export
    #[serde(default = "kb_export")]
    pub export_health: char,
}

impl Default for KeybindsConfig {
    fn default() -> Self {
        Self {
            quit: 'q',
            refresh: 'r',
            pkg_install: 'i',
            pkg_remove: 'd',
            pkg_upgrade: 'u',
            pkg_orphans: 'o',
            pkg_files: 'f',
            search: '/',
            proc_sort_cpu: 'c',
            proc_sort_mem: 'm',
            proc_sort_pid: 'p',
            proc_sort_name: 'n',
            proc_kill: 'K',
            svc_start_enter: true,
            svc_stop: 'X',
            svc_restart: 'R',
            svc_enable: 'e',
            svc_disable: 'D',
            svc_journal: 'L',
            svc_filter_all: 'a',
            svc_filter_active: 'x',
            svc_filter_failed: 'f',
            svc_clear_journal: 'c',
            snap_create: 'S',
            snap_diff: 'D',
            log_all: 'a',
            log_installs: 'i',
            log_upgrades: 'u',
            log_removes: 'r',
            log_warnings: 'w',
            cfg_backup: 'B',
            export_health: 'E',
        }
    }
}

// Default value fns required by serde
fn kb_quit() -> char {
    'q'
}
fn kb_refresh() -> char {
    'r'
}
fn kb_install() -> char {
    'i'
}
fn kb_remove() -> char {
    'd'
}
fn kb_upgrade() -> char {
    'u'
}
fn kb_orphans() -> char {
    'o'
}
fn kb_files() -> char {
    'f'
}
fn kb_search() -> char {
    '/'
}
fn kb_sort_cpu() -> char {
    'c'
}
fn kb_sort_mem() -> char {
    'm'
}
fn kb_sort_pid() -> char {
    'p'
}
fn kb_sort_name() -> char {
    'n'
}
fn kb_kill() -> char {
    'K'
}
fn kb_svc_start() -> bool {
    true
}
fn kb_svc_stop() -> char {
    'X'
}
fn kb_svc_restart() -> char {
    'R'
}
fn kb_svc_enable() -> char {
    'e'
}
fn kb_svc_disable() -> char {
    'D'
}
fn kb_svc_journal() -> char {
    'L'
}
fn kb_svc_filter_all() -> char {
    'a'
}
fn kb_svc_filter_active() -> char {
    'x'
}
fn kb_svc_filter_failed() -> char {
    'f'
}
fn kb_svc_clear_journal() -> char {
    'c'
}
fn kb_snap_create() -> char {
    'S'
}
fn kb_snap_diff() -> char {
    'D'
}
fn kb_log_all() -> char {
    'a'
}
fn kb_log_installs() -> char {
    'i'
}
fn kb_log_upgrades() -> char {
    'u'
}
fn kb_log_removes() -> char {
    'r'
}
fn kb_log_warnings() -> char {
    'w'
}
fn kb_backup() -> char {
    'B'
}
fn kb_export() -> char {
    'E'
}

fn default_true() -> bool {
    true
}

impl AppConfig {
    /// Load config from ~/.config/pac-manager/pac-manager.toml.
    /// Falls back to defaults silently if file is missing or malformed.
    pub fn load() -> Self {
        config_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn to_thresholds(&self) -> Thresholds {
        let t = &self.thresholds;
        Thresholds {
            cpu_warn: t.cpu_warn,
            cpu_crit: t.cpu_crit,
            mem_warn: t.mem_warn,
            mem_crit: t.mem_crit,
            disk_warn: t.disk_warn,
            disk_crit: t.disk_crit,
            swap_warn: t.swap_warn,
            load_warn: t.load_warn,
            load_crit: t.load_crit,
            proc_cpu_crit: t.proc_cpu_crit,
            proc_mem_crit: t.proc_mem_crit,
        }
    }
}

/// Validate that all percentage-based threshold values are within 0–100%.
/// Returns `Some(warning_message)` if any value is out of range, else `None`.
///
/// This is the single source of truth for config validation — both `app.rs`
/// (at startup) and `test_config.rs` import and call this function. Keeping it
/// here prevents the test suite from drifting away from the real validation
/// logic (a bug that previously existed when the function was duplicated).
pub fn validate_config(cfg: &AppConfig) -> Option<String> {
    let t = &cfg.thresholds;
    let mut bad = vec![];
    if t.cpu_warn > 100.0 || t.cpu_warn < 0.0 {
        bad.push("cpu_warn");
    }
    if t.cpu_crit > 100.0 || t.cpu_crit < 0.0 {
        bad.push("cpu_crit");
    }
    if t.mem_warn > 100.0 || t.mem_warn < 0.0 {
        bad.push("mem_warn");
    }
    if t.mem_crit > 100.0 || t.mem_crit < 0.0 {
        bad.push("mem_crit");
    }
    if t.disk_warn > 100.0 || t.disk_warn < 0.0 {
        bad.push("disk_warn");
    }
    if t.disk_crit > 100.0 || t.disk_crit < 0.0 {
        bad.push("disk_crit");
    }
    if bad.is_empty() {
        None
    } else {
        Some(format!(
            "⚠ Invalid config values (out of 0-100%): {} — using defaults",
            bad.join(", ")
        ))
    }
}

fn config_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "pac-manager")
        .map(|d| d.config_dir().join("pac-manager.toml"))
}
