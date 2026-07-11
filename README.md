# PAC-MANAGER v1.2.0

Intelligent TUI system manager for Arch Linux.

An 11-tab terminal interface that bundles package management, process monitoring,
systemd service control, snapshot diffing, anomaly detection, predictive disk
forecasting, and a persistent health history — all in a single `pac-manager` binary.

## Features

- **Dashboard** — At-a-glance system health (CPU, memory, disk, load, uptime, health score)
- **Packages** — Browse, search (fuzzy), install, remove, upgrade; AUR support (yay/paru)
- **Dependency Tree** — Visualize package dependency graphs
- **Processes** — Top-style process list with CPU/memory/PID/name sort; SIGTERM/SIGKILL
- **Services** — List, start, stop, restart, enable, disable systemd units; journal viewer
- **Snapshots** — Create pacman package lists, diff any two snapshots, auto-prune
- **Snapshot Diff** — Side-by-side added/removed packages between snapshots
- **Config** — Browse and track changes to key system config files; one-key backup
- **Anomalies** — Real-time anomaly detection with configurable thresholds
- **History** — Persistent health score timeline stored in SQLite
- **Pacman Log** — Searchable, filterable pacman activity log

## Quick Start

```bash
# Build from source
cargo build --release

# Run (requires a terminal with truecolor support)
./target/release/pac-manager

# Run with cargo
cargo run
```

## Requirements

- Rust 1.75+ (edition 2021)
- Arch Linux (or compatible distro with pacman + systemd)
- A terminal with truecolor support (e.g. kitty, foot, alacritty, wezterm)

For development on non-Arch systems, all system-touching modules degrade gracefully
to mock data — the TUI builds and runs with demo content.

## Configuration

Configuration is loaded from `~/.config/pac-manager/pac-manager.toml`.
If the file is missing, sensible defaults are used. See `config/pac-manager.toml`
for the full template with comments.

Key configurable sections:
- `[thresholds]` — Anomaly detection thresholds (CPU, memory, disk, swap, load)
- `[notifications]` — Desktop notification toggles
- `[monitoring]` — Stats interval, health history retention, TUI poll rate
- `[keybinds]` — Remappable single-key bindings for all actions
- `[snapshots]` — Snapshot retention limit, paccache keep count

## Keybindings

All keybindings are remappable via the `[keybinds]` config section. Default bindings:

| Key | Action |
|-----|--------|
| `1-0, -` | Switch tabs (11 tabs) |
| `Tab / Backtab` | Cycle tabs |
| `j/k` or Up/Down | Navigate list |
| `g/G` | Go to top/bottom |
| `q` or `Q` | Quit |
| `r` or `R` | Refresh data |
| `/` | Search (packages, log) |
| `i` | Install package |
| `d` | Remove package |
| `u` | System upgrade |
| `o` | Remove orphans |
| `f` | Toggle file list |
| `A` | AUR search (uninstalled) |

Tab-specific keys are documented in the on-screen help within each tab.

## Architecture

```
src/
  main.rs              CLI entry point
  lib.rs               Public API re-exports
  core/                System interactions (pacman, systemd, sysinfo, fs)
  intelligence/        Health scorer, anomaly detector, OLS predictor
  database/            SQLite health-record persistence
  utils/               Config, helpers, notify, logger
  tui/                 State, event loop, drawing (split by tab), components
```

Drawing logic is fully decoupled from state — `tui/draw/*.rs` takes `&App` and
renders, never mutates. Background package refresh uses `Arc<Mutex<BgResult>>`
for async-safe shared state.

## What's New

### v1.1.1 (2026-07-11)

Patch release fixing build-breaking and metadata issues from 1.1.0:

- **Fixed**: Duplicate `get_installed_packages()` signature causing unclosed delimiter compile error
- **Fixed**: Removed dead `tokio` dependency (was pulling ~30 unused transitive crates)
- **Fixed**: Replaced `Vec::remove(0)` with `VecDeque::pop_front()` in all hot paths (anomaly detector, predictor, CPU/memory/alert histories)
- **Fixed**: Replaced `partial_cmp().unwrap()` with `.unwrap_or(Ordering::Equal)` in process_monitor and health_scorer for NaN safety
- **Fixed**: Wired up previously-dead config fields (`paccache_keep`, `history_keep_records`) so they now drive actual behavior
- **Fixed**: Extracted `validate_config()` to `utils/config.rs` as single source of truth (prevents test drift)
- **Fixed**: Removed duplicate `if/else` branches in `refresh_processes()` that claimed a "light refresh" optimization
- **Fixed**: DB writes throttled to every 30 seconds (was every 1 second — 86k inserts/day → ~2.9k/day)
- **Fixed**: Removed unused `AppError` enum and `thiserror` direct dependency
- **Fixed**: Added comprehensive public API re-exports from `lib.rs`
- **Added**: LICENSE file with dual MIT OR GPL-3.0-only text
- **Added**: Schema versioning via `PRAGMA user_version` in SQLite database
- **Added**: Database batch insert method and WAL mode configuration
- **Added**: Index on `health.timestamp` for time-range query performance

### v0.5.0

- 11-tab interface (Dashboard, Packages, Dep Tree, Processes, Services, Snapshots, Diff, Config, Anomalies, History, Log)
- Mock fallbacks for non-Arch development
- Arc-Mutex background refresh pattern
- Confirmation modal for all destructive actions
- Configurable keybinds with serde defaults
- Unit test suite for pure-logic modules

## License

Dual-licensed under MIT OR GPL-3.0-only. See [LICENSE](LICENSE) for details.
