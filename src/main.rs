use anyhow::Result;
use pac_manager::tui::app::App;
use pac_manager::utils::logger;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const NAME: &str = env!("CARGO_PKG_NAME");

fn main() -> Result<()> {
    // Handle --version and --help before entering TUI. Only the first
    // argument is inspected — every branch returns or exits, so a loop
    // would never iterate more than once.
    let args: Vec<String> = std::env::args().collect();
    if let Some(arg) = args.get(1) {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("{} {}", NAME, VERSION);
                return Ok(());
            }
            "--help" | "-h" => {
                print_help();
                return Ok(());
            }
            other => {
                eprintln!("Unknown argument: {}", other);
                eprintln!("Run '{} --help' for usage.", NAME);
                std::process::exit(1);
            }
        }
    }

    logger::init()?;
    eprintln!("{} v{} — loading...", NAME, VERSION);

    let mut app = App::new()?;
    app.run()?;
    Ok(())
}

fn print_help() {
    println!(
        "{} {} — Intelligent TUI system manager for Arch Linux",
        NAME, VERSION
    );
    println!();
    println!("USAGE:");
    println!("  {}              Launch the TUI", NAME);
    println!("  {} --version    Print version and exit", NAME);
    println!("  {} --help       Show this help", NAME);
    println!();
    println!("TABS (switch with 1-9, 0, -):");
    println!("  1  Dashboard     Live system stats, health score, disk usage");
    println!("  2  Packages      Installed packages with fuzzy search and actions");
    println!("  3  Dep Tree      Dependency tree for the selected package");
    println!("  4  Processes     Running processes, sortable, with kill");
    println!("  5  Services      Systemd service manager with journal viewer");
    println!("  6  Snapshots     Package list backups and side-by-side diff");
    println!("  7  Diff          Snapshot diff: added vs removed packages");
    println!("  8  Config        Config file change tracker (FNV-1a checksums)");
    println!("  9  Anomalies     System + per-process anomaly detection, disk forecasts");
    println!("  0  History       Persistent health score + resource charts from SQLite");
    println!("  -  Log           /var/log/pacman.log install/upgrade/remove timeline");
    println!();
    println!("GLOBAL KEYBINDS:");
    println!("  q / Q          Quit");
    println!("  Tab / Shift+Tab  Cycle tabs");
    println!("  j / k          Navigate down / up");
    println!("  g / G          Jump to top / bottom");
    println!("  r / R          Refresh packages + log");
    println!();
    println!("PACKAGES TAB:");
    println!("  /              Fuzzy search installed packages");
    println!("  A              Search AUR for uninstalled packages (requires yay/paru)");
    println!("  f              Toggle file browser (pacman -Ql)");
    println!("  i              Install selected package");
    println!("  d              Remove selected package");
    println!("  u              Full system upgrade");
    println!("  o              Remove orphaned packages");
    println!();
    println!("PROCESSES TAB:");
    println!("  c/m/p/n        Sort by CPU / memory / PID / name");
    println!("  K              Kill selected process (SIGTERM, with confirmation)");
    println!();
    println!("SERVICES TAB:");
    println!("  Enter          Start   X: Stop   R: Restart");
    println!("  e              Enable  D: Disable");
    println!("  L              Load journal (last 40 lines)");
    println!("  a/x/f          Filter: all / active / failed");
    println!();
    println!("SNAPSHOTS TAB:");
    println!("  S              Create snapshot");
    println!("  D              Mark A (1st press) / compute diff vs B (2nd press)");
    println!();
    println!("CONFIG TAB:");
    println!("  B              Backup selected config file to ~/.local/share/pac-manager/config-backups/");
    println!(
        "  E              Export health report to ~/pac-manager-health-<timestamp>.md + .json"
    );
    println!();
    println!("DASHBOARD:");
    println!("  P              Clean pacman package cache (paccache -r -k<N>, configured in [snapshots])");
    println!("  E              Export health report");
    println!();
    println!("LOG TAB:");
    println!("  /              Search by package name or detail");
    println!("  a/i/u/r/w      Filter: all / installs / upgrades / removes / warnings");
    println!();
    println!("CONFIRMATION MODAL:");
    println!("  y / Enter      Confirm    n / Esc: Cancel");
    println!("  ← / →          Toggle Yes/No");
    println!();
    println!("CONFIGURATION:");
    println!("  ~/.config/pac-manager/pac-manager.toml");
    println!("  All keybinds are remappable via [keybinds] section.");
    println!("  All alert thresholds configurable via [thresholds] section.");
    println!();
    println!("PACKAGE CACHE:");
    println!("  ~/.cache/pac-manager/packages.json  (auto-refreshed, max 5 min old)");
    println!("  Press R to force a fresh fetch.");
    println!();
    println!("DESKTOP NOTIFICATIONS:");
    println!("  Requires notify-send. Disable with notifications.enabled = false in config.");
}
