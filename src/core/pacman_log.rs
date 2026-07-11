use std::fs;
use std::path::PathBuf;

const PACMAN_LOG: &str = "/var/log/pacman.log";

#[derive(Debug, Clone, PartialEq)]
pub enum LogEventKind {
    Installed,
    Upgraded,
    Removed,
    Warning,
    Other,
}

#[derive(Debug, Clone)]
pub struct LogEvent {
    pub timestamp: String,
    pub kind: LogEventKind,
    pub package: String,
    pub detail: String,
    pub raw: String,
}

impl LogEvent {
    pub fn kind_label(&self) -> &'static str {
        match self.kind {
            LogEventKind::Installed => "INSTALL",
            LogEventKind::Upgraded => "UPGRADE",
            LogEventKind::Removed => "REMOVE ",
            LogEventKind::Warning => "WARN   ",
            LogEventKind::Other => "INFO   ",
        }
    }

    pub fn kind_color_index(&self) -> u8 {
        // 0=green, 1=cyan, 2=red, 3=yellow, 4=gray
        match self.kind {
            LogEventKind::Installed => 0,
            LogEventKind::Upgraded => 1,
            LogEventKind::Removed => 2,
            LogEventKind::Warning => 3,
            LogEventKind::Other => 4,
        }
    }
}

pub struct PacmanLog;

impl PacmanLog {
    /// Parse the pacman log, returning events newest-first, up to `limit`.
    ///
    /// On non-Arch systems (or if the log is unreadable), falls back to a
    /// curated mock log. The mock is also truncated to `limit` so callers
    /// can rely on the limit being respected in all environments.
    pub fn read(limit: usize) -> Vec<LogEvent> {
        let path = PathBuf::from(PACMAN_LOG);
        if !path.exists() {
            let mut mock = mock_log();
            mock.truncate(limit);
            return mock;
        }

        let content = match fs::read_to_string(&path) {
            Ok(c) => c,
            Err(_) => {
                let mut mock = mock_log();
                mock.truncate(limit);
                return mock;
            }
        };

        let mut events: Vec<LogEvent> = content.lines().filter_map(parse_line).collect();

        events.reverse(); // newest first
        events.truncate(limit);
        events
    }

    /// Return only package-action events (install/upgrade/remove) for a given package
    pub fn for_package(pkg_name: &str) -> Vec<LogEvent> {
        Self::read(10_000)
            .into_iter()
            .filter(|e| {
                e.package.to_lowercase() == pkg_name.to_lowercase()
                    && matches!(
                        e.kind,
                        LogEventKind::Installed | LogEventKind::Upgraded | LogEventKind::Removed
                    )
            })
            .collect()
    }

    /// Count events by kind for a summary
    pub fn summary(events: &[LogEvent]) -> (usize, usize, usize) {
        let installs = events
            .iter()
            .filter(|e| e.kind == LogEventKind::Installed)
            .count();
        let upgrades = events
            .iter()
            .filter(|e| e.kind == LogEventKind::Upgraded)
            .count();
        let removes = events
            .iter()
            .filter(|e| e.kind == LogEventKind::Removed)
            .count();
        (installs, upgrades, removes)
    }
}

/// Parse a single pacman.log line
/// Format: [2024-01-15T14:32:11+0000] [ALPM] installed bash (5.2.037-1)
fn parse_line(line: &str) -> Option<LogEvent> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }

    // Extract timestamp [YYYY-MM-DDTHH:MM:SS...]
    let ts_end = line.find(']')?;
    let timestamp_raw = &line[1..ts_end];
    // Normalize: take first 16 chars YYYY-MM-DDTHH:MM
    let timestamp = timestamp_raw
        .get(..16)
        .unwrap_or(timestamp_raw)
        .replace('T', " ");

    let rest = line[ts_end + 1..].trim();

    // Skip non-ALPM lines for package events, but keep ALPM-scriptlet for
    // warnings. Using `?` instead of an if/else chain keeps clippy's
    // `question_mark` lint happy and is more idiomatic.
    let (_source, body) = rest
        .strip_prefix("[ALPM] ")
        .map(|r| ("ALPM", r.trim()))
        .or_else(|| rest.strip_prefix("[PACMAN] ").map(|r| ("PACMAN", r.trim())))?;

    // Parse body: "installed bash (5.2.037-1)"
    let (kind, package, detail) = parse_body(body);

    Some(LogEvent {
        timestamp,
        kind,
        package,
        detail,
        raw: line.to_string(),
    })
}

fn parse_body(body: &str) -> (LogEventKind, String, String) {
    if let Some(rest) = body.strip_prefix("installed ") {
        let (pkg, ver) = split_pkg_ver(rest);
        return (LogEventKind::Installed, pkg, ver);
    }
    if let Some(rest) = body.strip_prefix("upgraded ") {
        let (pkg, ver) = split_pkg_ver(rest);
        return (LogEventKind::Upgraded, pkg, format!("→ {}", ver));
    }
    if let Some(rest) = body.strip_prefix("removed ") {
        let (pkg, ver) = split_pkg_ver(rest);
        return (LogEventKind::Removed, pkg, ver);
    }
    if body.contains("warning") || body.contains("WARNING") {
        return (LogEventKind::Warning, String::new(), body.to_string());
    }
    (
        LogEventKind::Other,
        String::new(),
        body.chars().take(80).collect(),
    )
}

fn split_pkg_ver(s: &str) -> (String, String) {
    // "bash (5.2.037-1)" or "bash (3.0.0-1 -> 3.1.0-1)"
    if let Some(paren) = s.find('(') {
        let pkg = s[..paren].trim().to_string();
        let ver = s[paren + 1..].trim_end_matches(')').trim().to_string();
        (pkg, ver)
    } else {
        (s.trim().to_string(), String::new())
    }
}

fn mock_log() -> Vec<LogEvent> {
    vec![
        LogEvent {
            timestamp: "2024-12-01 10:00".into(),
            kind: LogEventKind::Upgraded,
            package: "linux".into(),
            detail: "→ 6.12.1-1".into(),
            raw: String::new(),
        },
        LogEvent {
            timestamp: "2024-12-01 10:00".into(),
            kind: LogEventKind::Upgraded,
            package: "pacman".into(),
            detail: "→ 7.0.0-4".into(),
            raw: String::new(),
        },
        LogEvent {
            timestamp: "2024-11-20 09:15".into(),
            kind: LogEventKind::Installed,
            package: "neovim".into(),
            detail: "0.10.2-1".into(),
            raw: String::new(),
        },
        LogEvent {
            timestamp: "2024-11-15 14:30".into(),
            kind: LogEventKind::Removed,
            package: "vim".into(),
            detail: "9.1.0-1".into(),
            raw: String::new(),
        },
        LogEvent {
            timestamp: "2024-11-10 08:00".into(),
            kind: LogEventKind::Upgraded,
            package: "glibc".into(),
            detail: "→ 2.40-1".into(),
            raw: String::new(),
        },
        LogEvent {
            timestamp: "2024-11-10 08:00".into(),
            kind: LogEventKind::Upgraded,
            package: "openssl".into(),
            detail: "→ 3.4.0-1".into(),
            raw: String::new(),
        },
        LogEvent {
            timestamp: "2024-10-05 16:45".into(),
            kind: LogEventKind::Installed,
            package: "python".into(),
            detail: "3.13.0-1".into(),
            raw: String::new(),
        },
        LogEvent {
            timestamp: "2024-09-01 12:00".into(),
            kind: LogEventKind::Warning,
            package: String::new(),
            detail: "database is out of date".into(),
            raw: String::new(),
        },
    ]
}
