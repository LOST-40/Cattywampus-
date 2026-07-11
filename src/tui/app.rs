/// app.rs — Application state, event loop, and input handling.
/// All drawing logic lives in tui/draw/*.rs (split by tab).
use anyhow::Result;
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyModifiers, MouseButton,
        MouseEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    widgets::{ListState, TableState},
    Terminal,
};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::core::config_tracker::ConfigTracker;
use crate::core::package_manager::{Package, PackageFile, PackageManager};
use crate::core::pacman_log::{LogEvent, PacmanLog};
use crate::core::process_monitor::{ProcessInfo, ProcessMonitor, SortBy};
use crate::core::snapshot_manager::{Snapshot, SnapshotDiff, SnapshotManager};
use crate::core::system_monitor::{SystemMonitor, SystemStats};
use crate::core::systemd_manager::{ServiceAction, ServiceInfo, SystemdManager};
use crate::database::db::Database;
use crate::database::models::HealthRecord;
use crate::intelligence::anomaly_detector::AnomalyDetector;
use crate::intelligence::health_scorer::{HealthReport, HealthScorer};
use crate::intelligence::predictor::Predictor;
use crate::tui::components::{
    confirmation::ConfirmModal, log_view::LogFilter, package_view::DetailMode,
    systemd_view::ServiceFilter,
};
use crate::utils::config::{validate_config, AppConfig};
use crate::utils::helpers::format_bytes;
use crate::utils::notify;

// ── Tabs ──────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Dashboard = 0,
    Packages = 1,
    DepTree = 2,
    Processes = 3,
    Services = 4,
    Snapshots = 5,
    SnapshotDiff = 6,
    Config = 7,
    Anomalies = 8,
    History = 9,
    PacmanLog = 10,
}

impl Tab {
    pub fn count() -> usize {
        11
    }
    pub fn titles() -> Vec<&'static str> {
        vec![
            " 1 Dashboard ",
            " 2 Packages ",
            " 3 Dep Tree ",
            " 4 Processes ",
            " 5 Services ",
            " 6 Snapshots ",
            " 7 Diff ",
            " 8 Config ",
            " 9 Anomalies ",
            " 0 History ",
            " - Log ",
        ]
    }
    pub fn from_index(i: usize) -> Self {
        match i {
            0 => Tab::Dashboard,
            1 => Tab::Packages,
            2 => Tab::DepTree,
            3 => Tab::Processes,
            4 => Tab::Services,
            5 => Tab::Snapshots,
            6 => Tab::SnapshotDiff,
            7 => Tab::Config,
            8 => Tab::Anomalies,
            9 => Tab::History,
            _ => Tab::PacmanLog,
        }
    }
}

// ── Async background result ───────────────────────────────────────────────────

/// Shared state updated by background threads, read by the main loop.
#[derive(Default)]
pub struct BgResult {
    pub packages: Option<(Vec<Package>, usize, usize)>, // (packages, orphans, updates)
    pub pkg_files: Option<Vec<PackageFile>>,
    pub aur_results: Option<Vec<crate::core::package_manager::AurSearchResult>>,
}

// ── State slices ──────────────────────────────────────────────────────────────

/// Package-related state
pub struct PackageState {
    pub packages: Vec<Package>,
    pub filtered_packages: Vec<Package>,
    pub total_size: u64,
    pub owned_files: Vec<PackageFile>,
    pub detail_mode: DetailMode,
    pub pkg_loading: bool,
    pub pkg_table_state: TableState,
    pub search_input: String,
    pub search_mode: bool,
    pub aur_search_query: String,
    pub aur_search_mode: bool,
    pub aur_search_results: Vec<crate::core::package_manager::AurSearchResult>,
    pub aur_searching: bool,
    pub aur_results_state: TableState,
    pub orphan_count: usize,
    pub update_count: usize,
}

/// Process-related state
pub struct ProcessState {
    pub processes: Vec<ProcessInfo>,
    pub proc_sort: SortBy,
    pub proc_table_state: TableState,
    pub last_proc_refresh: Instant,
}

/// Service-related state
pub struct ServiceState {
    pub services: Vec<ServiceInfo>,
    pub journal_lines: Vec<String>,
    pub journal_scroll: u16,
    pub svc_table_state: TableState,
    pub svc_filter: ServiceFilter,
}

/// Snapshot-related state
pub struct SnapshotState {
    pub snap_list_state: ListState,
    pub snap_diff_a: Option<Snapshot>,
    pub snap_diff_b: Option<Snapshot>,
    pub snap_diff: Option<SnapshotDiff>,
    pub diff_added_state: ListState,
    pub diff_removed_state: ListState,
}

/// Health-related state
pub struct HealthState {
    pub stats: Option<SystemStats>,
    pub health: Option<HealthReport>,
    pub health_history_db: std::collections::VecDeque<HealthRecord>,
    pub cpu_history: std::collections::VecDeque<u64>,
    pub mem_history: std::collections::VecDeque<u64>,
    pub pending_db_records: Vec<HealthRecord>,
    pub last_db_write: Instant,
    pub last_db_prune: Instant,
}

// ── Application state ─────────────────────────────────────────────────────────

pub struct App {
    pub should_quit: bool,
    pub active_tab: Tab,
    pub tab_index: usize,

    // State slices
    pub packages: PackageState,
    pub processes: ProcessState,
    pub services: ServiceState,
    pub snapshots: SnapshotState,
    pub health: HealthState,

    // UI state
    pub dep_tree_state: ListState,
    pub cfg_table_state: TableState,
    pub log_table_state: TableState,
    pub log_events: Vec<LogEvent>,
    pub log_filter: LogFilter,
    pub log_search: String,
    pub log_search_mode: bool,

    // Status bar
    pub status_msg: Option<(String, bool, Instant)>,

    // Config change tracking
    pub changed_configs: Vec<PathBuf>,

    // Last action output
    pub action_output: Vec<String>,
    pub action_success: Option<bool>,

    // Confirmation modal
    pub confirm_modal: Option<ConfirmModal>,

    // Notification history
    pub alert_history: std::collections::VecDeque<(String, Instant)>,

    // Root detection
    pub is_root: bool,

    // Config validation warning
    pub config_warning: Option<String>,

    // Config-driven settings
    pub snap_keep_count: usize,
    pub paccache_keep: u32,
    pub history_keep_records: usize,
    pub paccache_info: crate::core::package_manager::PaccacheInfo,

    // Process kill escalation
    pub kill_attempts: std::collections::HashMap<u32, Instant>,

    // Configurable keybinds
    pub kb: crate::utils::config::KeybindsConfig,

    // Timing
    pub tick_interval: Duration,
    pub poll_interval: Duration,
    pub last_refresh: Instant,
    pub notifications_enabled: bool,

    // Subsystems
    pub pkg_manager: PackageManager,
    pub sys_monitor: SystemMonitor,
    pub proc_monitor: ProcessMonitor,
    pub snap_manager: SnapshotManager,
    pub cfg_tracker: ConfigTracker,
    pub health_scorer: HealthScorer,
    pub anomaly_detector: AnomalyDetector,
    pub predictor: Predictor,
    pub systemd: SystemdManager,
    pub db: Option<Database>,

    // Background
    pub bg: Arc<Mutex<BgResult>>,
}

impl App {
    pub fn new() -> Result<Self> {
        let cfg = AppConfig::load();

        // Validate config values — warn if thresholds are outside 0-100%
        let config_warning = validate_config(&cfg);

        let pkg_manager = PackageManager::new();
        let packages = pkg_manager
            .get_installed_packages_cached(false)
            .unwrap_or_default();
        let total_size = PackageManager::total_installed_size(&packages);
        let filtered_packages = packages.clone();
        let orphan_count = pkg_manager.get_orphans().unwrap_or_default().len();
        let update_count = pkg_manager.get_update_count();

        let sys_monitor = SystemMonitor::new();
        let stats = sys_monitor.get_stats();

        let mut health_scorer = HealthScorer::new();
        let health = Some(health_scorer.calculate(&stats, orphan_count, update_count));

        let db = Database::open().ok();
        let health_history_db: std::collections::VecDeque<HealthRecord> = db
            .as_ref()
            .and_then(|d| d.get_recent_health(500).ok())
            .map(|v| v.into_iter().collect())
            .unwrap_or_default();

        let mut cfg_tracker = ConfigTracker::new();
        let changed_configs = cfg_tracker.detect_changes();

        let proc_monitor = ProcessMonitor::new();
        let processes = proc_monitor.get_processes(SortBy::Cpu, 100);

        let systemd = SystemdManager::new();
        let services = systemd.list_services();

        let log_events = PacmanLog::read(500);

        let is_root = is_running_as_root();

        let mut pkg_table_state = TableState::default();
        if !packages.is_empty() {
            pkg_table_state.select(Some(0));
        }
        let mut proc_table_state = TableState::default();
        if !processes.is_empty() {
            proc_table_state.select(Some(0));
        }
        let mut svc_table_state = TableState::default();
        if !services.is_empty() {
            svc_table_state.select(Some(0));
        }

        Ok(Self {
            should_quit: false,
            active_tab: Tab::Dashboard,
            tab_index: 0,

            // State slices
            packages: PackageState {
                packages,
                filtered_packages,
                total_size,
                owned_files: vec![],
                detail_mode: DetailMode::Info,
                pkg_loading: false,
                pkg_table_state,
                search_input: String::new(),
                search_mode: false,
                aur_search_query: String::new(),
                aur_search_mode: false,
                aur_search_results: vec![],
                aur_searching: false,
                aur_results_state: TableState::default(),
                orphan_count,
                update_count,
            },
            processes: ProcessState {
                processes,
                proc_sort: SortBy::Cpu,
                proc_table_state,
                last_proc_refresh: Instant::now(),
            },
            services: ServiceState {
                services,
                journal_lines: vec![],
                journal_scroll: 0,
                svc_table_state,
                svc_filter: ServiceFilter::All,
            },
            snapshots: SnapshotState {
                snap_list_state: ListState::default(),
                snap_diff_a: None,
                snap_diff_b: None,
                snap_diff: None,
                diff_added_state: ListState::default(),
                diff_removed_state: ListState::default(),
            },
            health: HealthState {
                stats: Some(stats),
                health,
                health_history_db,
                cpu_history: std::collections::VecDeque::from(vec![0u64; 40]),
                mem_history: std::collections::VecDeque::from(vec![0u64; 40]),
                pending_db_records: vec![],
                last_db_write: Instant::now(),
                last_db_prune: Instant::now(),
            },

            // UI state
            dep_tree_state: ListState::default(),
            cfg_table_state: TableState::default(),
            log_table_state: TableState::default(),
            log_events,
            log_filter: LogFilter::All,
            log_search: String::new(),
            log_search_mode: false,

            // Status bar
            status_msg: None,

            // Config change tracking
            changed_configs,

            // Last action output
            action_output: vec![],
            action_success: None,

            // Confirmation modal
            confirm_modal: None,

            // Notification history
            alert_history: std::collections::VecDeque::new(),

            // Root detection
            is_root,

            // Config validation warning
            config_warning,

            // Config-driven settings
            snap_keep_count: cfg.snapshots.keep_count,
            paccache_keep: cfg.snapshots.paccache_keep,
            history_keep_records: cfg.monitoring.history_keep_records,
            paccache_info: PackageManager::get_paccache_info(),

            // Process kill escalation
            kill_attempts: std::collections::HashMap::new(),

            // Configurable keybinds
            kb: cfg.keybinds.clone(),

            // Timing
            tick_interval: Duration::from_secs(cfg.monitoring.stats_interval_secs.max(1)),
            poll_interval: Duration::from_millis(cfg.monitoring.refresh_rate_ms.max(50)),
            last_refresh: Instant::now(),
            notifications_enabled: cfg.notifications.enabled,

            // Subsystems
            pkg_manager,
            sys_monitor,
            proc_monitor,
            snap_manager: SnapshotManager::new(),
            cfg_tracker,
            health_scorer,
            anomaly_detector: AnomalyDetector::with_thresholds(cfg.to_thresholds()),
            predictor: Predictor::new(),
            systemd,
            db,

            // Background
            bg: Arc::new(Mutex::new(BgResult::default())),
        })
    }

    // ── Background result drain ───────────────────────────────────────────────

    fn drain_bg(&mut self) {
        // Take everything out of the shared cell first, then drop the guard so
        // we can freely mutate `self` without holding an immutable borrow alive.
        let (pkgs_taken, files_taken, aur_taken) = {
            let mut bg = match self.bg.try_lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            (
                bg.packages.take(),
                bg.pkg_files.take(),
                bg.aur_results.take(),
            )
        };
        if let Some((pkgs, orphans, updates)) = pkgs_taken {
            self.packages.total_size = PackageManager::total_installed_size(&pkgs);
            self.packages.packages = pkgs;
            self.packages.orphan_count = orphans;
            self.packages.update_count = updates;
            self.apply_filter();
            self.packages.pkg_loading = false;
            self.set_status("Packages refreshed", false);
        }
        if let Some(files) = files_taken {
            self.packages.owned_files = files;
            self.set_status("Files loaded", false);
        }
        if let Some(results) = aur_taken {
            let count = results.len();
            self.packages.aur_search_results = results;
            self.packages.aur_searching = false;
            self.set_status(&format!("AUR search: {} results", count), false);
        }
    }

    // ── Async package refresh (proper shared-state pattern) ───────────────────

    pub fn refresh_packages_async(&mut self) {
        if self.packages.pkg_loading {
            return;
        }
        self.packages.pkg_loading = true;
        self.set_status("Refreshing packages…", false);

        let bg = Arc::clone(&self.bg);
        std::thread::spawn(move || {
            let pm = PackageManager::new();
            // force=true bypasses the 5-minute cache on manual refresh
            let pkgs = pm.get_installed_packages_cached(true).unwrap_or_default();
            let orphans = pm.get_orphans().unwrap_or_default().len();
            let updates = pm.get_update_count();
            if let Ok(mut g) = bg.lock() {
                g.packages = Some((pkgs, orphans, updates));
            }
        });
    }

    pub fn load_files_async(&mut self) {
        let pkg_name = match self
            .packages
            .pkg_table_state
            .selected()
            .and_then(|i| self.packages.filtered_packages.get(i))
        {
            Some(p) => p.name.clone(),
            None => return,
        };
        self.packages.owned_files = vec![];
        self.set_status(&format!("Loading files for {}…", pkg_name), false);

        let bg = Arc::clone(&self.bg);
        std::thread::spawn(move || {
            let pm = PackageManager::new();
            let files = pm.get_package_files(&pkg_name);
            if let Ok(mut g) = bg.lock() {
                g.pkg_files = Some(files);
            }
        });
    }

    // ── Tick (1-second refresh) ───────────────────────────────────────────────

    fn tick(&mut self) {
        self.sys_monitor.refresh();
        let stats = self.sys_monitor.get_stats();
        self.anomaly_detector.feed(&stats);
        self.predictor.feed_disks(&stats.disks);

        self.health.cpu_history.push_back(stats.cpu_usage as u64);
        if self.health.cpu_history.len() > 40 {
            self.health.cpu_history.pop_front();
        }
        self.health.mem_history.push_back(stats.memory_usage_pct() as u64);
        if self.health.mem_history.len() > 40 {
            self.health.mem_history.pop_front();
        }

        let health = self
            .health_scorer
            .calculate(&stats, self.packages.orphan_count, self.packages.update_count);

        // Desktop notifications + in-app notification history
        if self.notifications_enabled {
            let anomalies = self.anomaly_detector.detect(&stats);
            let new_crits = self.anomaly_detector.new_critical_messages(&anomalies);
            for msg in &new_crits {
                notify::anomaly_alert(msg);
                self.alert_history.push_back((msg.clone(), Instant::now()));
            }
            for d in &stats.disks {
                if d.usage_pct > 95.0 {
                    let m = format!("{} is {:.0}% full", d.mount, d.usage_pct);
                    notify::disk_warning(&d.mount, d.usage_pct);
                    // Only push if not already in history for this mount
                    if !self.alert_history.iter().any(|(s, _)| s == &m) {
                        self.alert_history.push_back((m, Instant::now()));
                    }
                }
            }
            // Keep at most 50 alerts
            while self.alert_history.len() > 50 {
                self.alert_history.pop_front();
            }
        }

        // Config validation warning shown in status bar on startup
        if let Some(ref warn) = self.config_warning.clone() {
            if self.last_refresh.elapsed() < Duration::from_secs(10) {
                self.set_status(warn, true);
            }
        }

        let record = HealthRecord {
            timestamp: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            score: health.score,
            cpu_usage: stats.cpu_usage,
            memory_pct: stats.memory_usage_pct(),
        };
        // Batch DB writes: accumulate records and flush every ~30s via
        // insert_health_batch instead of per-insert transactions.
        self.health.health_history_db.push_back(record.clone());
        if self.health.health_history_db.len() > 500 {
            self.health.health_history_db.pop_front();
        }
        self.health.pending_db_records.push(record);
        if self.health.last_db_write.elapsed() >= Duration::from_secs(30) {
            if let Some(ref db) = self.db {
                if !self.health.pending_db_records.is_empty() {
                    let _ = db.insert_health_batch(&self.health.pending_db_records);
                    self.health.pending_db_records.clear();
                }
            }
            self.health.last_db_write = Instant::now();
        }

        if self.health.last_db_prune.elapsed() > Duration::from_secs(600) {
            let keep = self.history_keep_records;
            if let Some(ref db) = self.db {
                let _ = db.prune_health(keep);
            }
            self.health.last_db_prune = Instant::now();
        }

        if self.last_refresh.elapsed() > Duration::from_secs(30) {
            self.changed_configs = self.cfg_tracker.detect_changes();
        }

        self.health.health = Some(health);
        self.health.stats = Some(stats);
        self.last_refresh = Instant::now();
    }

    pub fn refresh_processes(&mut self) {
        self.proc_monitor.refresh();
        self.processes.processes = self.proc_monitor.get_processes(self.processes.proc_sort, 150);
        self.processes.last_proc_refresh = Instant::now();
    }

    pub fn apply_filter(&mut self) {
        self.packages.filtered_packages = if self.packages.search_input.is_empty() {
            self.packages.packages.clone()
        } else {
            self.pkg_manager.search(&self.packages.search_input, &self.packages.packages)
        };
        let sel = if self.packages.filtered_packages.is_empty() {
            None
        } else {
            Some(0)
        };
        self.packages.pkg_table_state.select(sel);
    }

    pub fn set_status(&mut self, msg: &str, err: bool) {
        self.status_msg = Some((msg.to_string(), err, Instant::now()));
    }

    pub fn sel_pkg(&self) -> Option<&Package> {
        self.packages
            .pkg_table_state
            .selected()
            .and_then(|i| self.packages.filtered_packages.get(i))
    }

    // ── Package action prompts ────────────────────────────────────────────────

    fn prompt_install(&mut self) {
        if let Some(p) = self.sel_pkg().cloned() {
            if !self.is_root {
                self.set_status("⚠ Not running as root — sudo will be prepended", false);
            }
            let cmd = self.pkg_manager.install_cmd(&p.name);
            self.confirm_modal = Some(ConfirmModal::new(
                "Install Package",
                vec![
                    format!("  Package: {}", p.name),
                    format!("  AUR helper: {}", self.pkg_manager.aur_helper.label()),
                    if !self.is_root {
                        "  ⚠ Requires sudo".into()
                    } else {
                        String::new()
                    },
                ],
                cmd,
            ));
        }
    }

    fn prompt_remove(&mut self) {
        if let Some(p) = self.sel_pkg().cloned() {
            let cmd = self.pkg_manager.remove_cmd(&p.name);
            self.confirm_modal = Some(ConfirmModal::new(
                "Remove Package",
                vec![
                    format!("  Remove: {} + unneeded deps", p.name),
                    "  ⚠ Cannot be undone without a snapshot.".into(),
                ],
                cmd,
            ));
        }
    }

    fn prompt_upgrade(&mut self) {
        let cmd = self.pkg_manager.upgrade_cmd();
        self.confirm_modal = Some(ConfirmModal::new(
            "System Upgrade",
            vec![
                format!("  {} packages pending", self.packages.update_count),
                format!("  AUR helper: {}", self.pkg_manager.aur_helper.label()),
            ],
            cmd,
        ));
    }

    fn prompt_paccache_clean(&mut self) {
        let info = &self.paccache_info;
        if info.file_count == 0 {
            self.set_status("paccache: no cached packages found", true);
            return;
        }
        let keep = self.paccache_keep;
        let cmd = PackageManager::paccache_clean_cmd(keep);
        self.confirm_modal = Some(ConfirmModal::new(
            "Clean Package Cache",
            vec![
                format!(
                    "  Cache: {} in {} files at {}",
                    format_bytes(info.size_bytes),
                    info.file_count,
                    info.dir
                ),
                format!("  Will keep the last {} versions of each package.", keep),
                "  Requires paccache (pacman-contrib).".into(),
            ],
            cmd,
        ));
    }

    fn prompt_orphans(&mut self) {
        let cmd = self.pkg_manager.remove_orphans_cmd();
        self.confirm_modal = Some(ConfirmModal::new(
            "Remove Orphans",
            vec![
                format!("  {} orphaned packages", self.packages.orphan_count),
                "  ⚠ Review the list before confirming.".into(),
            ],
            cmd,
        ));
    }

    fn prompt_kill(&mut self) {
        if let Some(p) = self
            .processes
            .proc_table_state
            .selected()
            .and_then(|i| self.processes.processes.get(i))
            .cloned()
        {
            self.confirm_modal = Some(ConfirmModal::new(
                "Kill Process",
                vec![
                    format!("  SIGTERM → {} (PID {})", p.name, p.pid),
                    format!(
                        "  CPU: {:.1}%   RAM: {}",
                        p.cpu_pct,
                        format_bytes(p.mem_bytes)
                    ),
                    "  Force kill (SIGKILL) if unresponsive? → use K again after 5s".into(),
                ],
                vec!["kill".into(), p.pid.to_string()],
            ));
        }
    }

    fn prompt_service(&mut self, action: ServiceAction) {
        // Resolve the selected service in a scope so the immutable borrows
        // (svc_filter.apply -> &self.services, svc_table_state) are released
        // before we call self.set_status / write self.confirm_modal below.
        let svc = {
            let visible = self.services.svc_filter.apply(&self.services.services);
            // visible.get(i) is Option<&&ServiceInfo>; we need to clone the
            // inner ServiceInfo (not just the reference) so the borrow on
            // self.services is released before we mutate self below.
            self.services
                .svc_table_state
                .selected()
                .and_then(|i| visible.get(i).map(|s| (*s).clone()))
        };
        if let Some(svc) = svc {
            if !self.is_root {
                self.set_status("⚠ Service actions require sudo / root", true);
            }
            let cmd = crate::core::systemd_manager::SystemdManager::action_cmd(
                action,
                &format!("{}.service", svc.name),
            );
            self.confirm_modal = Some(ConfirmModal::new(
                &format!("{} Service", action.label()),
                vec![
                    format!("  {}: {}", action.label(), svc.name),
                    format!("  Current state: {}", svc.state.label()),
                ],
                cmd,
            ));
        }
    }

    // ── Execute confirmed action ──────────────────────────────────────────────

    fn execute_confirmed(&mut self) {
        let modal = match self.confirm_modal.take() {
            Some(m) => m,
            None => return,
        };
        if !modal.confirmed() {
            return;
        }
        let cmd = modal.command.clone();

        // Snapshot deletion
        if cmd.first().map(|s| s.as_str()) == Some("delete-snapshot") {
            if let Some(name) = cmd.get(1) {
                match self.snap_manager.delete_snapshot(name) {
                    Ok(_) => self.set_status(&format!("Snapshot '{}' deleted", name), false),
                    Err(e) => self.set_status(&format!("Delete failed: {}", e), true),
                }
            }
            return;
        }

        // Process kill — SIGTERM first, SIGKILL if K pressed again within 10s
        if cmd.first().map(|s| s.as_str()) == Some("kill") {
            if let Some(pid_str) = cmd.get(1) {
                if let Ok(pid) = pid_str.parse::<u32>() {
                    let force = self
                        .kill_attempts
                        .get(&pid)
                        .map(|t| t.elapsed() < Duration::from_secs(10))
                        .unwrap_or(false);
                    let ok = if force {
                        self.kill_attempts.remove(&pid);
                        self.proc_monitor.kill_force(pid) // SIGKILL
                    } else {
                        self.kill_attempts.insert(pid, Instant::now());
                        self.proc_monitor.kill(pid) // SIGTERM
                    };
                    self.set_status(
                        if ok {
                            if force {
                                "Process force-killed (SIGKILL)"
                            } else {
                                "Process sent SIGTERM — press K again within 10s for SIGKILL"
                            }
                        } else {
                            "Kill failed"
                        },
                        !ok,
                    );
                    if ok {
                        self.refresh_processes();
                    }
                }
            }
            return;
        }

        // Package / systemd action
        self.action_output = vec![format!("$ {}", cmd.join(" ")), String::new()];
        let (success, lines) = PackageManager::run_action(&cmd);
        self.action_output.extend(lines);
        self.action_success = Some(success);

        if success {
            self.set_status("Command completed successfully", false);
            self.refresh_packages_async();
            self.services.services = self.systemd.list_services();
        } else {
            // Make the failure impossible to miss — red status + output panel visible
            self.set_status(
                "✗ Command FAILED — see output panel on Dashboard (press 1)",
                true,
            );
        }
    }

    // ── Snapshot diff ─────────────────────────────────────────────────────────

    fn prompt_delete_snapshot(&mut self) {
        let snaps = self.snap_manager.list_snapshots();
        let idx = self.snapshots.snap_list_state.selected().unwrap_or(0);
        if let Some(snap) = snaps.get(idx).cloned() {
            self.confirm_modal = Some(ConfirmModal::new(
                "Delete Snapshot",
                vec![
                    format!("  Delete: {}", snap.name),
                    format!("  Contains {} packages", snap.package_count),
                    "  ⚠ This cannot be undone.".into(),
                ],
                vec!["delete-snapshot".into(), snap.name.clone()],
            ));
        } else {
            self.set_status("No snapshot selected", true);
        }
    }

    /// Prune old snapshots so at most `keep_count` remain.
    fn prune_snapshots_to_limit(&mut self) {
        let keep = self.snap_keep_count;
        let snaps = self.snap_manager.list_snapshots();
        if snaps.len() > keep {
            // list_snapshots() is newest-first; remove oldest (end of vec)
            for snap in snaps.iter().skip(keep) {
                let _ = self.snap_manager.delete_snapshot(&snap.name);
            }
            let removed = snaps.len() - keep;
            self.set_status(&format!("Auto-pruned {} old snapshot(s)", removed), false);
        }
    }

    fn compute_diff(&mut self) {
        let snaps = self.snap_manager.list_snapshots();
        let idx = self.snapshots.snap_list_state.selected().unwrap_or(0);
        if let Some(b) = snaps.get(idx).cloned() {
            if let Some(ref a) = self.snapshots.snap_diff_a.clone() {
                let diff = SnapshotManager::diff(a, &b);
                self.snapshots.snap_diff_b = Some(b);
                self.snapshots.snap_diff = Some(diff);
                self.switch_tab(6);
                self.set_status("Diff computed — view in Diff tab", false);
            } else {
                self.snapshots.snap_diff_a = Some(b);
                self.set_status("Snapshot A marked — navigate to B and press D again", false);
            }
        }
    }

    fn load_journal(&mut self) {
        let visible = self.services.svc_filter.apply(&self.services.services);
        if let Some(svc) = self
            .services
            .svc_table_state
            .selected()
            .and_then(|i| visible.get(i))
            .cloned()
        {
            self.services.journal_lines =
                self.systemd
                    .journal(&format!("{}.service", svc.name), 40);
        }
    }

    // ── Config backup ─────────────────────────────────────────────────────────

    fn backup_selected_config(&mut self) {
        let files = self.cfg_tracker.scan();
        let idx = self.cfg_table_state.selected().unwrap_or(0);
        if let Some(cf) = files.get(idx) {
            let src = &cf.path;
            let backup_dir = directories::ProjectDirs::from("", "", "pac-manager")
                .map(|d| d.data_dir().join("config-backups"))
                .unwrap_or_else(|| std::path::PathBuf::from("/tmp/pac-manager/config-backups"));

            let _ = std::fs::create_dir_all(&backup_dir);

            let ts = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
            let file_name = src
                .file_name()
                .map(|n| format!("{}_{}", n.to_string_lossy(), ts))
                .unwrap_or_else(|| format!("backup_{}", ts));
            let dest = backup_dir.join(&file_name);

            match std::fs::copy(src, &dest) {
                Ok(_) => self.set_status(&format!("Backed up to {}", dest.display()), false),
                Err(e) => self.set_status(&format!("Backup failed: {}", e), true),
            }
        } else {
            self.set_status("No config file selected", true);
        }
    }

    // ── Health export ─────────────────────────────────────────────────────────

    fn export_health_report(&mut self) {
        let h = match &self.health.health {
            Some(h) => h.clone(),
            None => {
                self.set_status("No health data yet", true);
                return;
            }
        };
        let s = match &self.health.stats {
            Some(s) => s.clone(),
            None => {
                self.set_status("No system stats yet", true);
                return;
            }
        };

        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let mut md = String::new();
        md.push_str("# pac-manager Health Report\n\n");
        md.push_str(&format!("**Generated:** {}  \n", ts));
        md.push_str(&format!("**Host:** {}  \n", s.hostname));
        md.push_str(&format!("**OS:** {}  \n", s.os_version));
        md.push_str(&format!("**Kernel:** {}  \n", s.kernel_version));
        md.push_str(&format!("**Uptime:** {}  \n\n", s.uptime_fmt()));

        md.push_str("## Health Score\n\n");
        md.push_str("| Category | Score |\n|---|---|\n");
        md.push_str(&format!(
            "| **Overall** | **{:.0}%** ({}) |\n",
            h.score,
            h.summary()
        ));
        md.push_str(&format!("| CPU | {:.0}% |\n", h.cpu_score));
        md.push_str(&format!("| Memory | {:.0}% |\n", h.memory_score));
        md.push_str(&format!("| Disk | {:.0}% |\n", h.disk_score));
        md.push_str(&format!("| Packages | {:.0}% |\n\n", h.package_score));

        md.push_str("## System Resources\n\n");
        md.push_str(&format!("- **CPU usage:** {:.1}%\n", s.cpu_usage));
        md.push_str(&format!(
            "- **Memory:** {} / {} ({:.0}%)\n",
            s.memory_used_fmt(),
            s.memory_total_fmt(),
            s.memory_usage_pct()
        ));
        md.push_str(&format!("- **Swap:** {:.0}%\n", s.swap_usage_pct()));
        md.push_str(&format!(
            "- **Load avg:** {:.2} {:.2} {:.2}\n\n",
            s.load_avg.0, s.load_avg.1, s.load_avg.2
        ));

        md.push_str("## Disks\n\n");
        md.push_str("| Mount | Used | Total | Usage |\n|---|---|---|---|\n");
        for d in &s.disks {
            md.push_str(&format!(
                "| {} | {} | {} | {:.0}% |\n",
                d.mount,
                crate::utils::helpers::format_bytes(d.used),
                crate::utils::helpers::format_bytes(d.total),
                d.usage_pct,
            ));
        }
        md.push('\n');

        md.push_str("## Packages\n\n");
        md.push_str(&format!("- **Total installed:** {}\n", self.packages.packages.len()));
        md.push_str(&format!(
            "- **Explicit:** {}\n",
            self.packages.packages.iter().filter(|p| p.is_explicit).count()
        ));
        md.push_str(&format!("- **Orphans:** {}\n", self.packages.orphan_count));
        md.push_str(&format!("- **Updates available:** {}\n", self.packages.update_count));
        md.push_str(&format!(
            "- **AUR packages:** {}\n\n",
            crate::core::package_manager::PackageManager::aur_packages(&self.packages.packages).len()
        ));

        if !h.issues.is_empty() {
            md.push_str("## Issues\n\n");
            for i in &h.issues {
                md.push_str(&format!("- ✗ {}\n", i));
            }
            md.push('\n');
        }
        if !h.suggestions.is_empty() {
            md.push_str("## Suggestions\n\n");
            for s in &h.suggestions {
                md.push_str(&format!("- → {}\n", s));
            }
            md.push('\n');
        }

        // Also export JSON sidecar
        let json = serde_json::json!({
            "generated": ts,
            "host": s.hostname,
            "score": h.score,
            "summary": h.summary(),
            "cpu_score": h.cpu_score,
            "memory_score": h.memory_score,
            "disk_score": h.disk_score,
            "package_score": h.package_score,
            "cpu_usage": s.cpu_usage,
            "memory_pct": s.memory_usage_pct(),
            "packages": self.packages.packages.len(),
            "orphans": self.packages.orphan_count,
            "updates": self.packages.update_count,
            "issues": h.issues,
            "suggestions": h.suggestions,
        });

        // Write to ~/pac-manager-health-<timestamp>.md + .json
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let base = format!(
            "{}/pac-manager-health-{}",
            home,
            chrono::Local::now().format("%Y%m%d_%H%M%S")
        );

        let md_path = format!("{}.md", base);
        let json_path = format!("{}.json", base);

        match std::fs::write(&md_path, &md) {
            Ok(_) => {
                let _ = std::fs::write(&json_path, json.to_string());
                self.set_status(&format!("Exported to {}.md + .json", base), false);
            }
            Err(e) => self.set_status(&format!("Export failed: {}", e), true),
        }
    }

    // ── AUR uninstalled search (async) ────────────────────────────────────────

    pub fn search_aur_async(&mut self) {
        if self.packages.aur_search_query.trim().is_empty() {
            return;
        }
        self.packages.aur_searching = true;
        self.set_status(
            &format!(
                "Searching AUR for '{}'…",
                self.packages.aur_search_query
            ),
            false,
        );

        let query = self.packages.aur_search_query.clone();
        let bg = Arc::clone(&self.bg);

        std::thread::spawn(move || {
            let pm = PackageManager::new();
            let results = pm.search_aur_uninstalled(&query);
            if let Ok(mut g) = bg.lock() {
                g.aur_results = Some(results);
            }
        });
    }

    // ── Event loop ────────────────────────────────────────────────────────────

    pub fn run(&mut self) -> Result<()> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
        let backend = CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend)?;

        loop {
            self.drain_bg();

            if self.last_refresh.elapsed() >= self.tick_interval {
                self.tick();
            }
            if self.processes.last_proc_refresh.elapsed() >= self.tick_interval * 2 {
                self.refresh_processes();
            }
            if let Some((_, _, t)) = &self.status_msg {
                if t.elapsed() > Duration::from_secs(6) {
                    self.status_msg = None;
                }
            }

            terminal.draw(|f| self.draw(f))?;

            if event::poll(self.poll_interval)? {
                match event::read()? {
                    Event::Key(k) => self.handle_key(k.code, k.modifiers),
                    Event::Mouse(m) => self.handle_mouse(m.kind, m.column, m.row),
                    Event::Resize(_, _) => { /* ratatui handles resize automatically */ }
                    _ => {}
                }
            }

            if self.should_quit {
                break;
            }
        }

        disable_raw_mode()?;
        execute!(
            terminal.backend_mut(),
            LeaveAlternateScreen,
            DisableMouseCapture,
        )?;
        terminal.show_cursor()?;
        Ok(())
    }

    // ── Input handling ────────────────────────────────────────────────────────

    fn handle_key(&mut self, code: KeyCode, _mods: KeyModifiers) {
        // Modal captures all input
        if let Some(ref mut modal) = self.confirm_modal {
            match code {
                KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                    self.confirm_modal = None;
                }
                KeyCode::Left | KeyCode::Right | KeyCode::Tab => {
                    modal.toggle();
                }
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    modal.focused_yes = true;
                    self.execute_confirmed();
                }
                KeyCode::Enter => {
                    self.execute_confirmed();
                }
                _ => {}
            }
            return;
        }

        // Search mode (packages)
        if self.packages.search_mode {
            match code {
                KeyCode::Esc => {
                    self.packages.search_mode = false;
                    self.packages.search_input.clear();
                    self.apply_filter();
                }
                KeyCode::Enter => {
                    self.packages.search_mode = false;
                }
                KeyCode::Backspace => {
                    self.packages.search_input.pop();
                    self.apply_filter();
                }
                KeyCode::Char(c) => {
                    self.packages.search_input.push(c);
                    self.apply_filter();
                }
                _ => {}
            }
            return;
        }

        // AUR search input mode (Packages tab)
        if self.packages.aur_search_mode {
            match code {
                KeyCode::Esc => {
                    self.packages.aur_search_mode = false;
                    self.packages.aur_search_query.clear();
                }
                KeyCode::Enter => {
                    self.packages.aur_search_mode = false;
                    self.search_aur_async();
                }
                KeyCode::Backspace => {
                    self.packages.aur_search_query.pop();
                }
                KeyCode::Char(c) => {
                    self.packages.aur_search_query.push(c);
                }
                _ => {}
            }
            return;
        }

        // Log search mode
        if self.log_search_mode {
            match code {
                KeyCode::Esc => {
                    self.log_search_mode = false;
                    self.log_search.clear();
                }
                KeyCode::Enter => {
                    self.log_search_mode = false;
                }
                KeyCode::Backspace => {
                    self.log_search.pop();
                }
                KeyCode::Char(c) => {
                    self.log_search.push(c);
                }
                _ => {}
            }
            return;
        }

        // Tab-specific keys that would be eaten by the global match
        match (self.active_tab, code) {
            (Tab::Services, KeyCode::Char(c)) if c == self.kb.svc_restart => {
                self.handle_tab_key(code);
                return;
            }
            (Tab::PacmanLog, KeyCode::Char(c)) if c == self.kb.log_removes => {
                self.handle_tab_key(code);
                return;
            }
            _ => {}
        }

        // Global keys
        match code {
            KeyCode::Char(c) if c == self.kb.quit || c == 'Q' => self.should_quit = true,

            // Tab switching by number
            KeyCode::Char('1') => self.switch_tab(0),
            KeyCode::Char('2') => self.switch_tab(1),
            KeyCode::Char('3') => self.switch_tab(2),
            KeyCode::Char('4') => self.switch_tab(3),
            KeyCode::Char('5') => self.switch_tab(4),
            KeyCode::Char('6') => self.switch_tab(5),
            KeyCode::Char('7') => self.switch_tab(6),
            KeyCode::Char('8') => self.switch_tab(7),
            KeyCode::Char('9') => self.switch_tab(8),
            KeyCode::Char('0') => self.switch_tab(9),
            KeyCode::Char('-') => self.switch_tab(10),

            // Tab cycling
            KeyCode::Tab => self.switch_tab((self.tab_index + 1) % Tab::count()),
            KeyCode::BackTab => {
                let prev = if self.tab_index == 0 {
                    Tab::count() - 1
                } else {
                    self.tab_index - 1
                };
                self.switch_tab(prev);
            }

            // Navigation
            KeyCode::Down | KeyCode::Char('j') => self.next_item(),
            KeyCode::Up | KeyCode::Char('k') => self.prev_item(),
            KeyCode::Char('g') => self.go_top(),
            KeyCode::Char('G') => self.go_bottom(),

            // Global refresh
            KeyCode::Char(c) if c == self.kb.refresh || c == 'R' => {
                self.refresh_packages_async();
                self.log_events = PacmanLog::read(500);
                self.paccache_info = PackageManager::get_paccache_info();
            }

            _ => self.handle_tab_key(code),
        }
    }

    fn handle_tab_key(&mut self, code: KeyCode) {
        let kb = self.kb.clone();
        match self.active_tab {
            Tab::Packages => match code {
                KeyCode::Char(c) if c == kb.search => {
                    self.packages.search_mode = true;
                    self.packages.search_input.clear();
                }
                KeyCode::Esc => {
                    self.packages.search_input.clear();
                    self.apply_filter();
                }
                KeyCode::Char(c) if c == kb.pkg_files => {
                    self.packages.detail_mode =
                        if self.packages.detail_mode == DetailMode::Info {
                            DetailMode::Files
                        } else {
                            DetailMode::Info
                        };
                    if self.packages.detail_mode == DetailMode::Files {
                        self.load_files_async();
                    }
                }
                KeyCode::Char(c) if c == kb.pkg_install => self.prompt_install(),
                KeyCode::Char(c) if c == kb.pkg_remove => self.prompt_remove(),
                KeyCode::Char(c) if c == kb.pkg_upgrade => self.prompt_upgrade(),
                KeyCode::Char(c) if c == kb.pkg_orphans && self.packages.orphan_count > 0 => {
                    self.prompt_orphans()
                }
                // AUR search for uninstalled packages
                KeyCode::Char('A') => {
                    self.packages.aur_search_mode = true;
                    self.packages.aur_search_query.clear();
                }
                _ => {}
            },

            Tab::Processes => match code {
                KeyCode::Char(c) if c == kb.proc_sort_cpu => {
                    self.processes.proc_sort = SortBy::Cpu;
                    self.refresh_processes();
                }
                KeyCode::Char(c) if c == kb.proc_sort_mem => {
                    self.processes.proc_sort = SortBy::Memory;
                    self.refresh_processes();
                }
                KeyCode::Char(c) if c == kb.proc_sort_pid => {
                    self.processes.proc_sort = SortBy::Pid;
                    self.refresh_processes();
                }
                KeyCode::Char(c) if c == kb.proc_sort_name => {
                    self.processes.proc_sort = SortBy::Name;
                    self.refresh_processes();
                }
                KeyCode::Char(c) if c == kb.proc_kill => self.prompt_kill(),
                _ => {}
            },

            Tab::Services => match code {
                KeyCode::Char(c) if c == kb.svc_filter_all => {
                    self.services.svc_filter = ServiceFilter::All;
                    self.services.journal_scroll = 0;
                }
                KeyCode::Char(c) if c == kb.svc_filter_active => {
                    self.services.svc_filter = ServiceFilter::Active;
                    self.services.journal_scroll = 0;
                }
                KeyCode::Char(c) if c == kb.svc_filter_failed => {
                    self.services.svc_filter = ServiceFilter::Failed;
                    self.services.journal_scroll = 0;
                }
                KeyCode::Enter => self.prompt_service(ServiceAction::Start),
                KeyCode::Char(c) if c == kb.svc_stop => self.prompt_service(ServiceAction::Stop),
                KeyCode::Char(c) if c == kb.svc_restart => {
                    self.prompt_service(ServiceAction::Restart)
                }
                KeyCode::Char(c) if c == kb.svc_enable => {
                    self.prompt_service(ServiceAction::Enable)
                }
                KeyCode::Char(c) if c == kb.svc_disable => {
                    self.prompt_service(ServiceAction::Disable)
                }
                KeyCode::Char(c) if c == kb.svc_journal || c == 'l' => {
                    self.load_journal();
                    self.services.journal_scroll = 0;
                }
                KeyCode::Char(c) if c == kb.svc_clear_journal => {
                    self.services.journal_lines.clear();
                    self.services.journal_scroll = 0;
                }
                _ => {}
            },

            Tab::Snapshots => match code {
                KeyCode::Char(c) if c == kb.snap_create || c == 's' => {
                    match self.snap_manager.create_snapshot("manual") {
                        Ok(s) => {
                            self.set_status(&format!("Snapshot saved: {}", s.name), false);
                            self.prune_snapshots_to_limit();
                        }
                        Err(e) => self.set_status(&format!("Snapshot failed: {}", e), true),
                    }
                }
                KeyCode::Char(c) if c == kb.snap_diff => self.compute_diff(),
                KeyCode::Char('x') | KeyCode::Delete => self.prompt_delete_snapshot(),
                _ => {}
            },

            Tab::Config => match code {
                KeyCode::Char(c) if c == kb.cfg_backup => self.backup_selected_config(),
                KeyCode::Char(c) if c == kb.export_health => self.export_health_report(),
                _ => {}
            },

            Tab::PacmanLog => match code {
                KeyCode::Char(c) if c == kb.search => {
                    self.log_search_mode = true;
                    self.log_search.clear();
                }
                KeyCode::Esc => {
                    self.log_search.clear();
                }
                KeyCode::Char(c) if c == kb.log_all => self.log_filter = LogFilter::All,
                KeyCode::Char(c) if c == kb.log_installs => self.log_filter = LogFilter::Installs,
                KeyCode::Char(c) if c == kb.log_upgrades => self.log_filter = LogFilter::Upgrades,
                KeyCode::Char(c) if c == kb.log_removes => self.log_filter = LogFilter::Removes,
                KeyCode::Char(c) if c == kb.log_warnings => self.log_filter = LogFilter::Warnings,
                _ => {}
            },

            Tab::Dashboard => match code {
                KeyCode::Char(c) if c == kb.export_health => self.export_health_report(),
                KeyCode::Char('P') => self.prompt_paccache_clean(),
                _ => {}
            },

            _ => {}
        }
    }

    fn handle_mouse(&mut self, kind: MouseEventKind, col: u16, row: u16) {
        // Click on tab bar (rows 0-2) — use cumulative title widths, not fixed /13
        if row <= 2 {
            if let MouseEventKind::Down(MouseButton::Left) = kind {
                let idx = tab_index_from_col(col);
                self.switch_tab(idx);
                return;
            }
        }
        // Row click — select the item under the cursor (row > 2, below header)
        if let MouseEventKind::Down(MouseButton::Left) = kind {
            if row > 4 {
                // rows 0-2 = tab bar, row 3 = border, row 4 = table header
                let table_row = (row - 5) as usize; // 0-based table body row
                match self.active_tab {
                    Tab::Packages => {
                        if table_row < self.packages.filtered_packages.len() {
                            self.packages.pkg_table_state.select(Some(table_row));
                        }
                    }
                    Tab::Processes => {
                        if table_row < self.processes.processes.len() {
                            self.processes.proc_table_state.select(Some(table_row));
                        }
                    }
                    Tab::Services => {
                        if table_row < self.services.services.len() {
                            self.services.svc_table_state.select(Some(table_row));
                        }
                    }
                    Tab::PacmanLog if table_row < self.log_events.len() => {
                        self.log_table_state.select(Some(table_row));
                    }
                    _ => {}
                }
            }
        }
        // Scroll wheel
        match kind {
            MouseEventKind::ScrollDown => self.next_item(),
            MouseEventKind::ScrollUp => self.prev_item(),
            _ => {}
        }
    }

    pub fn switch_tab(&mut self, i: usize) {
        self.tab_index = i;
        self.active_tab = Tab::from_index(i);
    }

    fn next_item(&mut self) {
        use crate::tui::draw::{scroll_list, scroll_table};
        match self.active_tab {
            Tab::Packages => scroll_table(
                &mut self.packages.pkg_table_state,
                self.packages.filtered_packages.len(),
                1,
            ),
            Tab::DepTree => scroll_list(&mut self.dep_tree_state, 1),
            Tab::Processes => scroll_table(
                &mut self.processes.proc_table_state,
                self.processes.processes.len(),
                1,
            ),
            Tab::Services => {
                // If journal is loaded, j/k scrolls it; otherwise navigate service list
                if !self.services.journal_lines.is_empty()
                    && self.services.journal_scroll as usize + 1
                        < self.services.journal_lines.len()
                {
                    self.services.journal_scroll += 1;
                } else if self.services.journal_lines.is_empty() {
                    scroll_table(
                        &mut self.services.svc_table_state,
                        self.services.services.len(),
                        1,
                    );
                }
            }
            Tab::Snapshots => scroll_list(&mut self.snapshots.snap_list_state, 1),
            Tab::SnapshotDiff => scroll_list(&mut self.snapshots.diff_added_state, 1),
            Tab::Config => scroll_table(
                &mut self.cfg_table_state,
                self.cfg_tracker.scan().len(),
                1,
            ),
            Tab::PacmanLog => scroll_table(&mut self.log_table_state, self.log_events.len(), 1),
            _ => {}
        }
    }

    fn prev_item(&mut self) {
        use crate::tui::draw::{scroll_list, scroll_table};
        match self.active_tab {
            Tab::Packages => scroll_table(
                &mut self.packages.pkg_table_state,
                self.packages.filtered_packages.len(),
                -1,
            ),
            Tab::DepTree => scroll_list(&mut self.dep_tree_state, -1),
            Tab::Processes => scroll_table(
                &mut self.processes.proc_table_state,
                self.processes.processes.len(),
                -1,
            ),
            Tab::Services => {
                if !self.services.journal_lines.is_empty() && self.services.journal_scroll > 0 {
                    self.services.journal_scroll -= 1;
                } else if self.services.journal_lines.is_empty() {
                    scroll_table(
                        &mut self.services.svc_table_state,
                        self.services.services.len(),
                        -1,
                    );
                }
            }
            Tab::Snapshots => scroll_list(&mut self.snapshots.snap_list_state, -1),
            Tab::SnapshotDiff => scroll_list(&mut self.snapshots.diff_added_state, -1),
            Tab::Config => scroll_table(
                &mut self.cfg_table_state,
                self.cfg_tracker.scan().len(),
                -1,
            ),
            Tab::PacmanLog => scroll_table(&mut self.log_table_state, self.log_events.len(), -1),
            _ => {}
        }
    }

    fn go_top(&mut self) {
        match self.active_tab {
            Tab::Packages => self.packages.pkg_table_state.select(Some(0)),
            Tab::Processes => self.processes.proc_table_state.select(Some(0)),
            Tab::Services => self.services.svc_table_state.select(Some(0)),
            Tab::Snapshots => self.snapshots.snap_list_state.select(Some(0)),
            Tab::PacmanLog => self.log_table_state.select(Some(0)),
            _ => {}
        }
    }

    fn go_bottom(&mut self) {
        let go = |s: &mut TableState, l: usize| {
            if l > 0 {
                s.select(Some(l - 1));
            }
        };
        match self.active_tab {
            Tab::Packages => go(
                &mut self.packages.pkg_table_state,
                self.packages.filtered_packages.len(),
            ),
            Tab::Processes => go(
                &mut self.processes.proc_table_state,
                self.processes.processes.len(),
            ),
            Tab::Services => go(
                &mut self.services.svc_table_state,
                self.services.services.len(),
            ),
            Tab::PacmanLog => go(&mut self.log_table_state, self.log_events.len()),
            _ => {}
        }
    }
}

// ── Config validation ─────────────────────────────────────────────────────────

/// Maps a terminal column position to a tab index using the actual
/// cumulative widths of tab titles, so clicking is accurate at any terminal width.
fn tab_index_from_col(col: u16) -> usize {
    let titles = Tab::titles();
    let mut offset: u16 = 1; // account for the border
    for (i, title) in titles.iter().enumerate() {
        let width = title.chars().count() as u16;
        if col < offset + width {
            return i;
        }
        offset += width;
    }
    titles.len() - 1 // clicked past the last tab
}

// ── Root detection ────────────────────────────────────────────────────────────

/// Returns true if the current process is running as uid 0 (root).
/// Reads /proc/self/status on Linux; assumes non-root elsewhere.
fn is_running_as_root() -> bool {
    #[cfg(target_os = "linux")]
    {
        if let Ok(s) = std::fs::read_to_string("/proc/self/status") {
            for line in s.lines() {
                if line.starts_with("Uid:") {
                    // Format: "Uid:  RUID  EUID  SUID  FSUID"
                    return line
                        .split_whitespace()
                        .nth(1)
                        .and_then(|s| s.parse::<u32>().ok())
                        .map(|uid| uid == 0)
                        .unwrap_or(false);
                }
            }
        }
        false
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}