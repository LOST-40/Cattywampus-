use crate::core::package_manager::PackageManager;
use crate::core::pacman_log::PacmanLog;
use crate::database::db::Database;
use crate::database::models::HealthRecord;
use crate::intelligence::anomaly_detector::{AnomalyDetector, Severity};
use crate::intelligence::health_scorer::HealthScorer;
use crate::intelligence::predictor::Predictor;
use crate::utils::config::{validate_config, AppConfig};

// ── Anomaly Detector ─────────────────────────────────────────────────────────

#[test]
fn anomaly_detector_default_construction() {
    let _ad = AnomalyDetector::new();
    // If construction succeeds without panic, the thresholds are valid.
    // We cannot inspect private fields, but we can verify behavior.
}

#[test]
fn anomaly_detector_no_anomalies_on_healthy_stats() {
    let mut ad = AnomalyDetector::new();
    let stats = healthy_stats();
    // Feed enough samples to fill the sustain window
    for _ in 0..6 {
        ad.feed(&stats);
    }
    let anomalies = ad.detect(&stats);
    assert!(anomalies.is_empty(), "Expected no anomalies for healthy stats, got {:?}", anomalies);
}

#[test]
fn anomaly_detector_critical_cpu() {
    let mut ad = AnomalyDetector::new();
    let mut stats = healthy_stats();
    stats.cpu_usage = 95.0;
    // Sustain the high CPU for enough ticks
    for _ in 0..6 {
        ad.feed(&stats);
    }
    let anomalies = ad.detect(&stats);
    assert!(!anomalies.is_empty());
    let cpu_anomaly = anomalies.iter().find(|a| matches!(a.severity, Severity::Critical));
    assert!(cpu_anomaly.is_some(), "Expected a critical CPU anomaly");
}

#[test]
fn anomaly_detector_new_critical_messages_dedupes() {
    let mut ad = AnomalyDetector::new();
    let mut stats = healthy_stats();
    stats.cpu_usage = 95.0;
    for _ in 0..6 {
        ad.feed(&stats);
    }
    let anomalies = ad.detect(&stats);
    let new1 = ad.new_critical_messages(&anomalies);
    assert!(!new1.is_empty(), "First call should return new messages");
    let new2 = ad.new_critical_messages(&anomalies);
    assert!(new2.is_empty(), "Second call with same anomalies should return nothing new");
}

// ── Health Scorer ─────────────────────────────────────────────────────────────

#[test]
fn health_scorer_healthy_system() {
    let mut hs = HealthScorer::new();
    let stats = healthy_stats();
    let report = hs.calculate(&stats, 0, 0);
    assert!(report.score >= 80.0, "Healthy system should score >= 80, got {:.0}", report.score);
    assert!(report.issues.is_empty() || report.issues.len() <= 1);
}

#[test]
fn health_scorer_high_cpu_reduces_score() {
    let mut hs = HealthScorer::new();
    let mut stats = healthy_stats();
    stats.cpu_usage = 95.0;
    let report = hs.calculate(&stats, 0, 0);
    assert!(report.cpu_score < 15.0, "High CPU should reduce cpu_score, got {:.0}", report.cpu_score);
    assert!(report.score < 80.0, "High CPU should reduce overall score");
}

#[test]
fn health_scorer_orphans_reduce_package_score() {
    let mut hs = HealthScorer::new();
    let stats = healthy_stats();
    let report = hs.calculate(&stats, 20, 0);
    assert!(report.package_score <= 70.0, "20 orphans should reduce package_score to <= 70, got {:.0}", report.package_score);
}

#[test]
fn health_scorer_nan_safety() {
    let mut hs = HealthScorer::new();
    let mut stats = healthy_stats();
    stats.cpu_usage = f32::NAN;
    let report = hs.calculate(&stats, 0, 0);
    // Should not panic; score should be a finite number
    assert!(!report.score.is_nan(), "Score should not be NaN");
}

// ── Predictor ─────────────────────────────────────────────────────────────────

#[test]
fn predictor_stable_disk() {
    let mut pred = Predictor::new();
    let disk = crate::core::system_monitor::DiskInfo {
        name: "sda".into(),
        mount: "/".into(),
        used: 50_000_000_000,
        total: 100_000_000_000,
        usage_pct: 50.0,
    };
    // Feed constant usage — should be stable
    for _ in 0..20 {
        pred.feed_disks(std::slice::from_ref(&disk));
    }
    let predictions = pred.predict(std::slice::from_ref(&disk));
    assert_eq!(predictions.len(), 1);
    assert_eq!(predictions[0].trend, crate::intelligence::predictor::Trend::Stable);
    assert!(predictions[0].days_until_full.is_none());
}

#[test]
fn predictor_growing_disk() {
    let mut pred = Predictor::new();
    // Simulate a disk that's growing 0.5% per sample
    for i in 0..20 {
        let disk = crate::core::system_monitor::DiskInfo {
            name: "sda".into(),
            mount: "/".into(),
            used: 50_000_000_000,
            total: 100_000_000_000,
            usage_pct: 50.0 + i as f32 * 0.5,
        };
        pred.feed_disks(&[disk]);
    }
    let final_disk = crate::core::system_monitor::DiskInfo {
        name: "sda".into(),
        mount: "/".into(),
        used: 60_000_000_000,
        total: 100_000_000_000,
        usage_pct: 59.5,
    };
    let predictions = pred.predict(&[final_disk]);
    assert_eq!(predictions.len(), 1);
    assert_eq!(predictions[0].trend, crate::intelligence::predictor::Trend::Growing);
    assert!(predictions[0].days_until_full.is_some());
}

// ── Config Validation ────────────────────────────────────────────────────────

#[test]
fn config_validation_passes_for_defaults() {
    let cfg = AppConfig::load();
    // Default config should validate cleanly (or be missing, which also defaults cleanly)
    let result = validate_config(&cfg);
    assert!(result.is_none(), "Default config should validate, got warning: {:?}", result);
}

#[test]
fn config_validation_catches_out_of_range() {
    let mut cfg = AppConfig::default();
    cfg.thresholds.cpu_warn = 150.0; // out of 0-100 range
    let result = validate_config(&cfg);
    assert!(result.is_some(), "Out-of-range config should produce a warning");
    let msg = result.unwrap();
    assert!(msg.contains("cpu_warn"), "Warning should mention cpu_warn, got: {}", msg);
}

// ── Package Manager (command generation) ──────────────────────────────────────

#[test]
fn install_cmd_contains_package_name() {
    let pm = PackageManager::new();
    let cmd = pm.install_cmd("neovim");
    assert!(cmd.iter().any(|s| s.contains("neovim")),
        "Install command should reference the package name");
}

#[test]
fn remove_cmd_contains_package_name() {
    let pm = PackageManager::new();
    let cmd = pm.remove_cmd("vim");
    assert!(cmd.iter().any(|s| s.contains("vim")),
        "Remove command should reference the package name");
}

#[test]
fn upgrade_cmd_is_valid() {
    let pm = PackageManager::new();
    let cmd = pm.upgrade_cmd();
    assert!(!cmd.is_empty(), "Upgrade command should not be empty");
}

// ── Pacman Log Parsing ───────────────────────────────────────────────────────

#[test]
fn pacman_log_reads_without_panic() {
    // On a non-Arch system, this returns mock data
    let events = PacmanLog::read(10);
    assert!(!events.is_empty(), "PacmanLog::read should return mock data on non-Arch");
}

// ── Database ──────────────────────────────────────────────────────────────────
//
// Database tests use a temporary directory to avoid file-lock contention
// when tests run in parallel. Each test gets its own isolated DB.

fn temp_db() -> Database {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("pac-manager-test-{}-{}", std::process::id(), id));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("health.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS health (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            timestamp  TEXT    NOT NULL,
            score      REAL    NOT NULL,
            cpu_usage  REAL    NOT NULL,
            memory_pct REAL    NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_health_timestamp ON health(timestamp);"
    ).unwrap();
    Database { conn }
}

#[test]
fn database_open_and_insert() {
    let db = temp_db();

    let record = HealthRecord {
        timestamp: "2026-07-11 12:00:00".into(),
        score: 85.0,
        cpu_usage: 25.0,
        memory_pct: 45.0,
    };
    let result = db.insert_health(&record);
    assert!(result.is_ok(), "Insert should succeed");
}

#[test]
fn database_get_recent() {
    let db = temp_db();
    let record = HealthRecord {
        timestamp: "2026-07-11 12:00:01".into(),
        score: 90.0,
        cpu_usage: 10.0,
        memory_pct: 30.0,
    };
    let _ = db.insert_health(&record);
    let result = db.get_recent_health(10);
    assert!(result.is_ok(), "get_recent_health should succeed");
    let records = result.unwrap();
    assert!(!records.is_empty(), "Should have at least one record");
}

#[test]
fn database_prune() {
    let db = temp_db();
    // Insert a few records
    for i in 0..5 {
        let record = HealthRecord {
            timestamp: format!("2026-07-11 12:00:{:02}", i),
            score: 80.0 + i as f32,
            cpu_usage: 20.0,
            memory_pct: 40.0,
        };
        let _ = db.insert_health(&record);
    }
    let result = db.prune_health(2);
    assert!(result.is_ok(), "prune_health should succeed");
    let pruned = result.unwrap();
    assert!(pruned >= 3, "Should have pruned at least 3 records, got {}", pruned);
}

// ── safe_cmp ───────────────────────────────────────────────────────────────────

#[test]
fn safe_cmp_normal_values() {
    let hs = HealthScorer::new();
    assert_eq!(hs.safe_cmp(1.0, 2.0), std::cmp::Ordering::Less);
    assert_eq!(hs.safe_cmp(3.0, 2.0), std::cmp::Ordering::Greater);
    assert_eq!(hs.safe_cmp(5.0, 5.0), std::cmp::Ordering::Equal);
}

#[test]
fn safe_cmp_nan_returns_equal() {
    let hs = HealthScorer::new();
    assert_eq!(hs.safe_cmp(f32::NAN, 1.0), std::cmp::Ordering::Equal);
    assert_eq!(hs.safe_cmp(1.0, f32::NAN), std::cmp::Ordering::Equal);
    assert_eq!(hs.safe_cmp(f32::NAN, f32::NAN), std::cmp::Ordering::Equal);
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn healthy_stats() -> crate::core::system_monitor::SystemStats {
    crate::core::system_monitor::SystemStats {
        cpu_usage: 15.0,
        memory_used: 4_000_000_000,
        memory_total: 16_000_000_000,
        swap_used: 0,
        swap_total: 8_000_000_000,
        uptime_secs: 86_400,
        hostname: "test-host".into(),
        kernel_version: "6.12.0".into(),
        os_version: "Arch Linux".into(),
        disks: vec![crate::core::system_monitor::DiskInfo {
            name: "sda".into(),
            mount: "/".into(),
            used: 50_000_000_000,
            total: 200_000_000_000,
            usage_pct: 25.0,
        }],
        load_avg: (0.5, 0.4, 0.3),
    }
}
