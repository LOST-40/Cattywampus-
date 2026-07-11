//! pac-manager — Intelligent TUI system manager for Arch Linux.
//!
//! This crate is primarily a binary (the `pac-manager` TUI), but the core
//! modules are reusable. The re-exports below let downstream code embed the
//! package manager, system monitor, health scorer, anomaly detector, and
//! predictor without reaching into private module paths.
//!
//! ## Example
//! ```no_run
//! use pac_manager::PackageManager;
//! let pm = PackageManager::new();
//! let pkgs = pm.get_installed_packages().unwrap_or_default();
//! println!("{} packages installed", pkgs.len());
//! ```

pub mod core;
pub mod database;
pub mod intelligence;
pub mod tui;
pub mod utils;

#[cfg(test)]
mod tests;

// ── Public API re-exports ───────────────────────────────────────────────────
//
// These make `pac_manager::PackageManager` etc. work directly, instead of
// requiring `pac_manager::core::package_manager::PackageManager`. This is
// the ergonomic surface a downstream embedding the library would expect.

pub use core::config_tracker::ConfigTracker;
pub use core::package_manager::{AurHelper, PaccacheInfo, Package, PackageFile, PackageOps, PackageManager, PackageSource};
pub use core::pacman_log::{LogEvent, LogEventKind, PacmanLog};
pub use core::process_monitor::{ProcessInfo, ProcessMonitor, SortBy};
pub use core::snapshot_manager::{Snapshot, SnapshotDiff, SnapshotManager};
pub use core::system_monitor::{DiskInfo, SystemMonitor, SystemStats};
pub use core::systemd_manager::{ServiceAction, ServiceInfo, ServiceOps, ServiceState, SystemdManager};

pub use database::db::Database;
pub use database::models::HealthRecord;

pub use intelligence::anomaly_detector::{
    Anomaly, AnomalyDetector, AnomalyKind, Severity, Thresholds,
};
pub use intelligence::health_scorer::{HealthReport, HealthScorer};
pub use intelligence::predictor::{DiskPrediction, Predictor, Trend};

pub use utils::config::{validate_config, AppConfig};
