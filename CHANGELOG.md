# Changelog

All notable changes to pac-manager are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [1.2.0] - 2026-07-12

### Fixed

- **Zombie `proc_sort_changed` flag**: Removed the dead state field that was set in four places and reset in `refresh_processes()` but never read to gate any logic. Carrying dead state in the already-large `App` struct was the wrong default
- **Dead code silenced with `#[allow(dead_code)]`**: Wired up `Database::insert_health_batch()` — the tick loop now accumulates pending records during the 30-second write window and flushes them in a single transaction, reducing per-insert transaction overhead. Removed `#[allow(dead_code)]` annotation
- **Dead code silenced with `#[allow(dead_code)]`**: Made `HealthScorer::safe_cmp()` public and added test coverage. The method provides NaN-safe float comparison that downstream consumers and tests can use
- **Hardcoded Services-tab shortcuts**: Moved the `a/x/f/c` filter shortcuts into `KeybindsConfig` (`svc_filter_all`, `svc_filter_active`, `svc_filter_failed`, `svc_clear_journal`), making them consistent with all other configurable keybinds
- **Clippy warnings in test code**: Replaced `&[disk.clone()]` with `std::slice::from_ref(&disk)` in predictor tests to satisfy `clippy::cloned_ref_to_slice_refs`

### Added

- **Trait abstractions**: Introduced `PackageOps` trait for `PackageManager` and `ServiceOps` trait for `SystemdManager`. These enable mock-based unit testing of the event loop without requiring a real terminal, real `pacman`, or real `systemctl`
- **App state decomposition**: Extracted the 1,569-line `App` god object into five focused state slices (`PackageState`, `ProcessState`, `ServiceState`, `SnapshotState`, `HealthState`) while preserving the existing draw/state separation. The `App` struct is now a coordinator that owns these slices
- **Integration test suite**: Added `tests/test_package_commands.rs` with 12 integration tests covering edge cases for command generation: empty package names, shell-special characters, AUR-vs-Official routing, orphan removal subshell, paccache keep-count, and `run_action` failure modes

### Changed

- **Version bumped to 1.2.0** reflecting the architectural improvements

## [1.1.1] - 2026-07-11

### Fixed

- **Build-breaking compile error**: Removed duplicate `get_installed_packages()` function signature at `src/core/package_manager.rs:132` that caused an unclosed delimiter error, blocking `cargo check`, `cargo clippy`, and `cargo test`
- **Dead tokio dependency**: Removed `tokio = { version = "1.41", features = ["full"] }` from `Cargo.toml` and `#[tokio::main]` from `main.rs`. The project uses synchronous `std::thread::spawn` with `Arc<Mutex<BgResult>>` for background work. Tokio was contributing ~30 unused transitive crates, inflating build time and binary size
- **O(n) history buffer operations**: Replaced all `Vec::remove(0)` calls with `VecDeque::pop_front()` in `AnomalyDetector::feed`, `Predictor::feed_disks`, and the four history buffers in `App::tick` (`cpu_history`, `mem_history`, `alert_history`, `health_history_db`)
- **NaN panic on virtualized hardware**: Replaced `partial_cmp().unwrap()` with `.unwrap_or(Ordering::Equal)` in `process_monitor.rs` (sort comparison and `top_cpu_process`) and `health_scorer.rs` (score calculations). Virtualized environments can report NaN CPU usage, which previously caused runtime panics
- **Dead config fields**: Wired up `paccache_keep` (from `[snapshots].paccache_keep`) to drive the `paccache -r -k<N>` command instead of hardcoded value 2. Wired up `history_keep_records` (from `[monitoring].history_keep_records`) to drive `Database::prune_health()` instead of magic literal `10_000`. Both fields now flow from TOML → `AppConfig` → `App` → actual behavior
- **Config validation drift**: Extracted `validate_config()` from `app.rs` to `utils/config.rs` as the canonical implementation, and removed the stale duplicate in the test module. The test now imports the real function, preventing future drift
- **Phantom "light refresh" optimization**: Merged the two identical branches of the `if proc_sort_changed { ... } else { ... }` in `refresh_processes()` into a single code path. The `proc_sort_changed` flag is retained for future in-place sort optimization
- **Database write amplification**: Throttled `INSERT` calls from every tick (1 second) to every 30 seconds. In-memory history still updates every tick so the UI stays live. This reduces database writes from ~86,400/day to ~2,880/day
- **Unused AppError enum and thiserror dependency**: Removed the `AppError` enum from `utils/error.rs` and the direct `thiserror` dependency from `Cargo.toml`. The project standardized on `anyhow::Result`, making `thiserror` dead weight

### Added

- **LICENSE file**: Dual-licensing text (MIT OR GPL-3.0-only) with SPDX identifier and GPL-3.0 reference URL
- **Database schema versioning**: Added `PRAGMA user_version` tracking (current version: 1) and a `run_migrations()` method for future schema evolution
- **Database WAL mode**: Enabled `PRAGMA journal_mode=WAL` and `PRAGMA busy_timeout=5000` for concurrent read/write safety
- **Database batch insert**: Added `insert_health_batch()` method wrapping multiple inserts in a single transaction
- **Database index**: Added `CREATE INDEX idx_health_timestamp ON health(timestamp)` for time-range query performance
- **Public API re-exports**: Comprehensive `pub use` declarations in `lib.rs` for all core types (`PackageManager`, `SystemMonitor`, `ProcessMonitor`, `SnapshotManager`, `ConfigTracker`, `SystemdManager`, `Database`, `HealthScorer`, `AnomalyDetector`, `Predictor`, `AppConfig`, `validate_config`, and all associated structs/enums)
- **Unit tests**: Added test coverage for anomaly detector, health scorer, predictor, config validation, package manager command generation, pacman log parsing, and database operations

## [1.1.0] - 2026-07-10

### Note

This release was tagged but could not compile due to a duplicate function signature.
The 1.1.1 patch release addresses this and all other issues listed above.

### Changed

- Stabilized all features from previous beta versions

## [0.5.0] - 2024-12-01

### Added

- 11-tab ratatui interface (Dashboard, Packages, Dep Tree, Processes, Services, Snapshots, Diff, Config, Anomalies, History, Log)
- Drawing/state separation (all rendering in `tui/draw/`)
- Mock fallbacks for non-Arch development and testing
- Arc-Mutex background refresh for package list, file list, and AUR search
- Confirmation modal for destructive actions (install, remove, upgrade, kill, service stop/disable, orphan clean, paccache clean, snapshot delete)
- Configurable keybinds with `#[serde(default = "fn_name")]` for partial TOML overrides
- Health scorer with weighted composite score (CPU 30%, Memory 30%, Disk 25%, Packages 15%)
- Anomaly detector with configurable thresholds and sustained-activation window
- OLS-based disk usage predictor
- Config file change tracker with checksum-based diffing
- Health report export (Markdown + JSON sidecar)
- AUR uninstalled package search
- paccache cache statistics and cleanup
- Process kill escalation (SIGTERM → SIGKILL within 10 seconds)
- Desktop notifications via notify-send

### Fixed

- Missing `fn prompt_orphans()` signature (compile error)
- Channel-swap race condition in background refresh (replaced with Arc-Mutex)
- Various UI rendering improvements
