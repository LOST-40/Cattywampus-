use anyhow::Result;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub name: String,
    pub timestamp: String,
    pub path: PathBuf,
    pub package_count: usize,
}

#[derive(Debug, Clone)]
pub struct SnapshotDiff {
    pub added: Vec<String>,   // in B but not A
    pub removed: Vec<String>, // in A but not B
    pub unchanged: usize,
}

impl SnapshotDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty()
    }
}

pub struct SnapshotManager {
    snapshot_dir: PathBuf,
}

impl Default for SnapshotManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SnapshotManager {
    pub fn new() -> Self {
        Self {
            snapshot_dir: default_dir(),
        }
    }

    pub fn create_snapshot(&self, label: &str) -> Result<Snapshot> {
        fs::create_dir_all(&self.snapshot_dir)?;

        let timestamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
        let name = if label.is_empty() {
            timestamp.clone()
        } else {
            format!("{}_{}", label, timestamp)
        };

        let path = self.snapshot_dir.join(format!("{}.txt", name));

        let content = match std::process::Command::new("pacman").args(["-Qqe"]).output() {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).to_string(),
            _ => "# mock\nbase\nlinux\npacman\nbash\n".to_string(),
        };

        let pkg_count = content
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .count();
        fs::write(&path, &content)?;

        Ok(Snapshot {
            name,
            timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            path,
            package_count: pkg_count,
        })
    }

    pub fn list_snapshots(&self) -> Vec<Snapshot> {
        if !self.snapshot_dir.exists() {
            return vec![];
        }
        let mut snaps = vec![];
        if let Ok(entries) = fs::read_dir(&self.snapshot_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("txt") {
                    let name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("unknown")
                        .to_string();
                    let content = fs::read_to_string(&path).unwrap_or_default();
                    let pkg_count = content
                        .lines()
                        .filter(|l| !l.is_empty() && !l.starts_with('#'))
                        .count();
                    snaps.push(Snapshot {
                        name: name.clone(),
                        timestamp: name.clone(),
                        path,
                        package_count: pkg_count,
                    });
                }
            }
        }
        snaps.sort_by(|a, b| b.name.cmp(&a.name));
        snaps
    }

    /// Compare two snapshots: what was added/removed going from `a` to `b`
    pub fn diff(a: &Snapshot, b: &Snapshot) -> SnapshotDiff {
        let read_pkgs = |snap: &Snapshot| -> HashSet<String> {
            fs::read_to_string(&snap.path)
                .unwrap_or_default()
                .lines()
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(|l| l.trim().to_string())
                .collect()
        };

        let pkgs_a = read_pkgs(a);
        let pkgs_b = read_pkgs(b);

        let mut added: Vec<String> = pkgs_b.difference(&pkgs_a).cloned().collect();
        let mut removed: Vec<String> = pkgs_a.difference(&pkgs_b).cloned().collect();
        added.sort();
        removed.sort();
        let unchanged = pkgs_a.intersection(&pkgs_b).count();

        SnapshotDiff {
            added,
            removed,
            unchanged,
        }
    }

    pub fn delete_snapshot(&self, name: &str) -> Result<()> {
        let path = self.snapshot_dir.join(format!("{}.txt", name));
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

fn default_dir() -> PathBuf {
    directories::ProjectDirs::from("", "", "pac-manager")
        .map(|d| d.data_dir().join("snapshots"))
        .unwrap_or_else(|| PathBuf::from("/tmp/pac-manager/snapshots"))
}
