use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigFile {
    pub path: PathBuf,
    pub size: u64,
    pub modified: String,
    pub checksum: String,
}

pub struct ConfigTracker {
    watch_paths: Vec<PathBuf>,
    known: HashMap<PathBuf, String>,
}

impl Default for ConfigTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl ConfigTracker {
    pub fn new() -> Self {
        Self {
            watch_paths: default_config_paths(),
            known: HashMap::new(),
        }
    }

    /// Scan all watched config files and return their current state
    pub fn scan(&self) -> Vec<ConfigFile> {
        let mut files = vec![];
        for base in &self.watch_paths {
            if base.is_file() {
                if let Some(cf) = Self::stat_file(base) {
                    files.push(cf);
                }
            } else if base.is_dir() {
                if let Ok(entries) = fs::read_dir(base) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if p.is_file() {
                            if let Some(cf) = Self::stat_file(&p) {
                                files.push(cf);
                            }
                        }
                    }
                }
            }
        }
        files
    }

    fn stat_file(path: &Path) -> Option<ConfigFile> {
        let meta = fs::metadata(path).ok()?;
        let content = fs::read(path).unwrap_or_default();
        let checksum = simple_checksum(&content);
        let modified = meta
            .modified()
            .ok()
            .map(|t| {
                let dt: chrono::DateTime<Local> = t.into();
                dt.format("%Y-%m-%d %H:%M").to_string()
            })
            .unwrap_or_else(|| "unknown".into());
        Some(ConfigFile {
            path: path.to_path_buf(),
            size: meta.len(),
            modified,
            checksum,
        })
    }

    /// Detect changed config files since last scan
    pub fn detect_changes(&mut self) -> Vec<PathBuf> {
        let current = self.scan();
        let mut changed = vec![];
        for cf in &current {
            match self.known.get(&cf.path) {
                Some(old_sum) if old_sum != &cf.checksum => changed.push(cf.path.clone()),
                None => changed.push(cf.path.clone()),
                _ => {}
            }
        }
        self.known = current.into_iter().map(|c| (c.path, c.checksum)).collect();
        changed
    }
}

fn simple_checksum(data: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:x}", h)
}

fn default_config_paths() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/etc/pacman.conf"),
        PathBuf::from("/etc/pacman.d"),
        PathBuf::from("/etc/fstab"),
        PathBuf::from("/etc/hosts"),
        PathBuf::from("/etc/locale.conf"),
        PathBuf::from("/etc/mkinitcpio.conf"),
    ]
}
