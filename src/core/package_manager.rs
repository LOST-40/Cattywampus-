use anyhow::Result;
use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

// ── Data types ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub description: String,
    pub size: u64,
    pub install_date: String,
    pub is_explicit: bool,
    pub depends: Vec<String>,
    pub source: PackageSource,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PackageSource {
    Official, // from pacman repos
    Aur,      // detected via AUR helper
}

impl PackageSource {
    pub fn badge(&self) -> &'static str {
        match self {
            PackageSource::Official => "   ",
            PackageSource::Aur => "AUR",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PackageFile {
    pub path: String,
    pub is_dir: bool,
}

/// Result from `yay -Ss` / `paru -Ss` for an uninstalled AUR package.
#[derive(Debug, Clone)]
pub struct AurSearchResult {
    pub name: String,
    pub version: String,
    pub description: String,
    pub installed: bool,
}

/// Pacman package cache statistics.
#[derive(Debug, Clone, Default)]
pub struct PaccacheInfo {
    pub size_bytes: u64,
    pub file_count: u64,
    pub dir: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AurHelper {
    Yay,
    Paru,
    None,
}

impl AurHelper {
    pub fn detect() -> Self {
        if which("yay") {
            AurHelper::Yay
        } else if which("paru") {
            AurHelper::Paru
        } else {
            AurHelper::None
        }
    }

    pub fn bin(&self) -> Option<&'static str> {
        match self {
            AurHelper::Yay => Some("yay"),
            AurHelper::Paru => Some("paru"),
            AurHelper::None => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            AurHelper::Yay => "yay",
            AurHelper::Paru => "paru",
            AurHelper::None => "none",
        }
    }
}

fn which(cmd: &str) -> bool {
    Command::new("which")
        .arg(cmd)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

// ── PackageOps trait ──────────────────────────────────────────────────────────

/// Trait for package operations, enabling mock implementations for testing.
pub trait PackageOps {
    fn get_installed_packages(&self) -> Result<Vec<Package>>;
    fn get_orphans(&self) -> Result<Vec<String>>;
    fn get_update_count(&self) -> usize;
    fn install_cmd(&self, pkg_name: &str) -> Vec<String>;
    fn remove_cmd(&self, pkg_name: &str) -> Vec<String>;
    fn upgrade_cmd(&self) -> Vec<String>;
    fn remove_orphans_cmd(&self) -> Vec<String>;
    fn search(&self, query: &str, packages: &[Package]) -> Vec<Package>;
    fn get_package_files(&self, pkg_name: &str) -> Vec<PackageFile>;
    fn paccache_clean_cmd(keep: u32) -> Vec<String> where Self: Sized;
    fn get_paccache_info() -> PaccacheInfo where Self: Sized;
}

// ── PackageManager ────────────────────────────────────────────────────────────

/// Cache TTL: re-run pacman -Qi only if the cache is older than this.
const CACHE_TTL: Duration = Duration::from_secs(5 * 60); // 5 minutes

pub struct PackageManager {
    pub aur_helper: AurHelper,
}

impl Default for PackageManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PackageManager {
    pub fn new() -> Self {
        Self {
            aur_helper: AurHelper::detect(),
        }
    }

    /// Get installed packages, using a JSON cache at
    /// `~/.cache/pac-manager/packages.json`.
    /// Cache is invalidated after `CACHE_TTL` or when `force` is true.
    pub fn get_installed_packages_cached(&self, force: bool) -> Result<Vec<Package>> {
        if !force {
            if let Some(packages) = read_cache() {
                return Ok(packages);
            }
        }
        let packages = self.get_installed_packages()?;
        let _ = write_cache(&packages); // best-effort
        Ok(packages)
    }

    /// Get all installed packages via `pacman -Qi`, sorted by name.
    /// AUR packages are detected by cross-referencing with `pacman -Qm`.
    pub fn get_installed_packages(&self) -> Result<Vec<Package>> {
        let output = Command::new("pacman").args(["-Qi"]).output();
        let mut packages = match output {
            Ok(out) if out.status.success() || !out.stdout.is_empty() => {
                let text = String::from_utf8_lossy(&out.stdout).to_string();
                let mut pkgs = parse_pacman_qi(&text);
                // Mark AUR packages
                let aur_names = self.get_aur_package_names();
                for pkg in &mut pkgs {
                    if aur_names.contains(&pkg.name) {
                        pkg.source = PackageSource::Aur;
                    }
                }
                pkgs
            }
            _ => mock_packages(),
        };
        packages.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(packages)
    }

    /// Returns names of packages not in any official repo (AUR/foreign)
    fn get_aur_package_names(&self) -> Vec<String> {
        let out = Command::new("pacman").args(["-Qmq"]).output();
        match out {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect(),
            _ => vec![],
        }
    }

    pub fn get_orphans(&self) -> Result<Vec<String>> {
        let out = Command::new("pacman").args(["-Qdtq"]).output();
        match out {
            Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()),
            _ => Ok(vec![]),
        }
    }

    pub fn get_update_count(&self) -> usize {
        Command::new("checkupdates")
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter(|l| !l.is_empty())
                    .count()
            })
            .unwrap_or(0)
    }

    /// List files owned by a package via `pacman -Ql`
    pub fn get_package_files(&self, pkg_name: &str) -> Vec<PackageFile> {
        let out = Command::new("pacman").args(["-Ql", pkg_name]).output();
        match out {
            Ok(o) if o.status.success() => {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter_map(|line| {
                        // Format: "pkgname /path/to/file"
                        let path = line.split_once(' ')?.1.trim().to_string();
                        if path.is_empty() {
                            return None;
                        }
                        let is_dir = path.ends_with('/');
                        Some(PackageFile { path, is_dir })
                    })
                    .collect()
            }
            _ => vec![],
        }
    }

    /// Fuzzy search packages by name and description (skim-style, ranked)
    pub fn search(&self, query: &str, packages: &[Package]) -> Vec<Package> {
        if query.is_empty() {
            return packages.to_vec();
        }
        let matcher = SkimMatcherV2::default();
        let q = query.to_lowercase();
        let mut scored: Vec<(i64, Package)> = packages
            .iter()
            .filter_map(|p| {
                let name_score = matcher.fuzzy_match(&p.name, &q).unwrap_or(0);
                let desc_score = matcher
                    .fuzzy_match(&p.description.to_lowercase(), &q)
                    .unwrap_or(0)
                    / 2;
                let total = name_score + desc_score;
                if total > 0 {
                    Some((total, p.clone()))
                } else {
                    None
                }
            })
            .collect();
        scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        scored.into_iter().map(|(_, p)| p).collect()
    }

    // ── Actions ───────────────────────────────────────────────────────────────

    /// Install a package — returns command string for confirmation display.
    /// Caller must spawn the process after confirmation.
    pub fn install_cmd(&self, pkg_name: &str) -> Vec<String> {
        if let Some(helper) = self.aur_helper.bin() {
            vec![
                helper.to_string(),
                "-S".to_string(),
                "--noconfirm".to_string(),
                pkg_name.to_string(),
            ]
        } else {
            vec![
                "sudo".to_string(),
                "pacman".to_string(),
                "-S".to_string(),
                "--noconfirm".to_string(),
                pkg_name.to_string(),
            ]
        }
    }

    /// Remove a package with its unneeded deps
    pub fn remove_cmd(&self, pkg_name: &str) -> Vec<String> {
        vec![
            "sudo".to_string(),
            "pacman".to_string(),
            "-Rns".to_string(),
            "--noconfirm".to_string(),
            pkg_name.to_string(),
        ]
    }

    /// Full system upgrade
    pub fn upgrade_cmd(&self) -> Vec<String> {
        if let Some(helper) = self.aur_helper.bin() {
            vec![
                helper.to_string(),
                "-Syu".to_string(),
                "--noconfirm".to_string(),
            ]
        } else {
            vec![
                "sudo".to_string(),
                "pacman".to_string(),
                "-Syu".to_string(),
                "--noconfirm".to_string(),
            ]
        }
    }

    /// Remove all orphans
    pub fn remove_orphans_cmd(&self) -> Vec<String> {
        vec![
            "bash".to_string(),
            "-c".to_string(),
            "sudo pacman -Rns --noconfirm $(pacman -Qdtq)".to_string(),
        ]
    }

    /// Run a command, collecting stdout+stderr into a Vec<String> of lines.
    /// This is intentionally synchronous — the TUI pauses while it runs.
    pub fn run_action(cmd: &[String]) -> (bool, Vec<String>) {
        if cmd.is_empty() {
            return (false, vec!["No command".into()]);
        }
        let result = Command::new(&cmd[0]).args(&cmd[1..]).output();
        match result {
            Ok(out) => {
                let success = out.status.success();
                let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                let lines: Vec<String> = stdout
                    .lines()
                    .chain(stderr.lines())
                    .map(|l| l.to_string())
                    .collect();
                (success, lines)
            }
            Err(e) => (false, vec![format!("Failed to run: {}", e)]),
        }
    }

    /// Search AUR for uninstalled packages using yay/paru -Ss.
    /// Returns a Vec of (name, version, description) tuples.
    /// Returns empty vec if no AUR helper is available.
    pub fn search_aur_uninstalled(&self, query: &str) -> Vec<AurSearchResult> {
        let helper = match self.aur_helper.bin() {
            Some(h) => h,
            None => return vec![],
        };
        if query.trim().is_empty() {
            return vec![];
        }

        let out = Command::new(helper)
            .args(["-Ss", "--noconfirm", query])
            .output();

        match out {
            Ok(o) if !o.stdout.is_empty() => {
                parse_aur_search_output(&String::from_utf8_lossy(&o.stdout))
            }
            _ => vec![],
        }
    }

    /// Get pacman cache directory size and entry count.
    pub fn get_paccache_info() -> PaccacheInfo {
        // pacman cache is typically /var/cache/pacman/pkg/
        let cache_dir = std::path::Path::new("/var/cache/pacman/pkg");
        if !cache_dir.exists() {
            return PaccacheInfo {
                size_bytes: 0,
                file_count: 0,
                dir: cache_dir.to_string_lossy().to_string(),
            };
        }
        let mut size_bytes: u64 = 0;
        let mut file_count: u64 = 0;
        if let Ok(entries) = std::fs::read_dir(cache_dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_file() {
                        size_bytes += meta.len();
                        file_count += 1;
                    }
                }
            }
        }
        PaccacheInfo {
            size_bytes,
            file_count,
            dir: cache_dir.to_string_lossy().to_string(),
        }
    }

    /// Returns command to clean the pacman cache, keeping the last N versions.
    /// Requires paccache (from pacman-contrib).
    pub fn paccache_clean_cmd(keep: u32) -> Vec<String> {
        vec![
            "sudo".into(),
            "paccache".into(),
            "-r".into(),
            format!("-k{}", keep),
        ]
    }

    pub fn total_installed_size(packages: &[Package]) -> u64 {
        packages.iter().map(|p| p.size).sum()
    }

    pub fn largest_packages(packages: &[Package], n: usize) -> Vec<&Package> {
        let mut sorted: Vec<&Package> = packages.iter().collect();
        sorted.sort_by_key(|p| std::cmp::Reverse(p.size));
        sorted.into_iter().take(n).collect()
    }

    pub fn aur_packages(packages: &[Package]) -> Vec<&Package> {
        packages
            .iter()
            .filter(|p| p.source == PackageSource::Aur)
            .collect()
    }
}

impl PackageOps for PackageManager {
    fn get_installed_packages(&self) -> Result<Vec<Package>> {
        PackageManager::get_installed_packages(self)
    }

    fn get_orphans(&self) -> Result<Vec<String>> {
        PackageManager::get_orphans(self)
    }

    fn get_update_count(&self) -> usize {
        PackageManager::get_update_count(self)
    }

    fn install_cmd(&self, pkg_name: &str) -> Vec<String> {
        PackageManager::install_cmd(self, pkg_name)
    }

    fn remove_cmd(&self, pkg_name: &str) -> Vec<String> {
        PackageManager::remove_cmd(self, pkg_name)
    }

    fn upgrade_cmd(&self) -> Vec<String> {
        PackageManager::upgrade_cmd(self)
    }

    fn remove_orphans_cmd(&self) -> Vec<String> {
        PackageManager::remove_orphans_cmd(self)
    }

    fn search(&self, query: &str, packages: &[Package]) -> Vec<Package> {
        PackageManager::search(self, query, packages)
    }

    fn get_package_files(&self, pkg_name: &str) -> Vec<PackageFile> {
        PackageManager::get_package_files(self, pkg_name)
    }

    fn paccache_clean_cmd(keep: u32) -> Vec<String> {
        PackageManager::paccache_clean_cmd(keep)
    }

    fn get_paccache_info() -> PaccacheInfo {
        PackageManager::get_paccache_info()
    }
}

// ── Parsing ───────────────────────────────────────────────────────────────────

fn parse_pacman_qi(text: &str) -> Vec<Package> {
    let mut packages = Vec::new();
    let mut current: Option<Package> = None;

    for line in text.lines() {
        if line.starts_with("Name") && line.contains(':') {
            if let Some(pkg) = current.take() {
                packages.push(pkg);
            }
            current = Some(Package {
                name: extract_value(line),
                version: String::new(),
                description: String::new(),
                size: 0,
                install_date: String::new(),
                is_explicit: false,
                depends: vec![],
                source: PackageSource::Official,
            });
        } else if let Some(ref mut pkg) = current {
            if line.starts_with("Version") {
                pkg.version = extract_value(line);
            } else if line.starts_with("Description") {
                pkg.description = extract_value(line);
            } else if line.starts_with("Installed Size") {
                pkg.size = parse_size(&extract_value(line));
            } else if line.starts_with("Install Date") {
                pkg.install_date = shorten_date(&extract_value(line));
            } else if line.starts_with("Install Reason") {
                pkg.is_explicit = extract_value(line).contains("Explicitly");
            } else if line.starts_with("Depends On") {
                let deps = extract_value(line);
                if deps != "None" {
                    pkg.depends = deps
                        .split_whitespace()
                        .map(|s| {
                            s.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
                                .to_string()
                        })
                        .filter(|s| !s.is_empty())
                        .collect();
                }
            }
        }
    }
    if let Some(pkg) = current {
        packages.push(pkg);
    }
    packages
}

fn extract_value(line: &str) -> String {
    line.split_once(':')
        .map(|x| x.1)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn parse_size(s: &str) -> u64 {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() < 2 {
        return 0;
    }
    let num: f64 = parts[0].replace(',', ".").parse().unwrap_or(0.0);
    match parts[1] {
        "B" => num as u64,
        "KiB" => (num * 1_024.0) as u64,
        "MiB" => (num * 1_048_576.0) as u64,
        "GiB" => (num * 1_073_741_824.0) as u64,
        _ => num as u64,
    }
}

fn shorten_date(s: &str) -> String {
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() >= 4 {
        let day = parts[1];
        if let Some(m) = months.iter().position(|&mo| mo == parts[2]) {
            return format!(
                "{}-{:02}-{:02}",
                parts[3],
                m + 1,
                day.parse::<u32>().unwrap_or(0)
            );
        }
    }
    s.to_string()
}

// ── Package cache ─────────────────────────────────────────────────────────────

fn cache_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "pac-manager")
        .map(|d| d.cache_dir().join("packages.json"))
}

/// Read the on-disk package cache. Returns None if missing, expired, or corrupt.
fn read_cache() -> Option<Vec<Package>> {
    let path = cache_path()?;
    let meta = std::fs::metadata(&path).ok()?;
    let modified = meta.modified().ok()?;
    let age = SystemTime::now().duration_since(modified).ok()?;
    if age > CACHE_TTL {
        return None; // stale
    }
    let text = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Write packages to the on-disk cache, creating the cache dir if needed.
fn write_cache(packages: &[Package]) -> Result<()> {
    let path = cache_path().ok_or_else(|| anyhow::anyhow!("no cache path"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string(packages)?;
    std::fs::write(&path, json)?;
    Ok(())
}

/// Parse `yay -Ss` / `paru -Ss` output into AurSearchResult vec.
/// Output format (two lines per result):
///   aur/pkgname version (votes) [installed]
///       Description text
fn parse_aur_search_output(text: &str) -> Vec<AurSearchResult> {
    let mut results = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        // Header line starts with "aur/" or "extra/" etc.
        if line.contains('/') && !line.starts_with(' ') {
            let parts: Vec<&str> = line.splitn(2, '/').collect();
            if parts.len() < 2 {
                i += 1;
                continue;
            }
            let rest = parts[1];
            // Split: "name version (votes) [installed]"
            let tokens: Vec<&str> = rest.split_whitespace().collect();
            if tokens.is_empty() {
                i += 1;
                continue;
            }
            let name = tokens[0].to_string();
            let version = tokens
                .get(1)
                .map(|s| {
                    s.trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != '-')
                        .to_string()
                })
                .unwrap_or_default();
            let installed = line.contains("[installed]");
            // Description is the next indented line
            let desc = if i + 1 < lines.len() && lines[i + 1].starts_with(' ') {
                lines[i + 1].trim().to_string()
            } else {
                String::new()
            };
            results.push(AurSearchResult {
                name,
                version,
                description: desc,
                installed,
            });
            i += 2;
        } else {
            i += 1;
        }
    }
    results
}

fn mock_packages() -> Vec<Package> {
    vec![
        mk(
            "base",
            "3-2",
            "Minimal package set to define a basic Arch Linux installation",
            1_024,
            true,
            vec![],
        ),
        mk(
            "bash",
            "5.2.037-1",
            "The GNU Bourne Again shell",
            2_097_152,
            true,
            vec!["glibc", "readline"],
        ),
        mk(
            "curl",
            "8.11.0-1",
            "URL retrieval utility and library",
            3_145_728,
            false,
            vec!["openssl", "zlib"],
        ),
        mk(
            "git",
            "2.47.0-1",
            "Fast distributed version control system",
            20_971_520,
            true,
            vec!["curl", "openssl", "perl"],
        ),
        mk(
            "glibc",
            "2.40-1",
            "GNU C Library",
            41_943_040,
            false,
            vec![],
        ),
        mk(
            "linux",
            "6.12.1-1",
            "The Linux kernel and modules",
            136_314_880,
            true,
            vec!["linux-firmware", "kmod"],
        ),
        mk(
            "linux-firmware",
            "20241110-1",
            "Firmware files for Linux",
            734_003_200,
            false,
            vec![],
        ),
        mk(
            "neovim",
            "0.10.2-1",
            "Fork of Vim aiming to improve user experience, plugins, and GUIs",
            10_485_760,
            true,
            vec!["libtermkey", "libuv"],
        ),
        mk(
            "openssl",
            "3.4.0-1",
            "Open source implementation of the SSL and TLS protocols",
            5_242_880,
            false,
            vec!["glibc"],
        ),
        mk(
            "pacman",
            "7.0.0-4",
            "A library-based package manager with dependency support",
            4_194_304,
            true,
            vec!["glibc", "curl", "gpgme"],
        ),
        mk(
            "python",
            "3.13.0-1",
            "Next generation of the python high-level scripting language",
            53_477_376,
            true,
            vec!["glibc", "openssl"],
        ),
        mk(
            "systemd",
            "257-1",
            "System and service manager",
            31_457_280,
            true,
            vec!["glibc", "libcap", "util-linux"],
        ),
        mk(
            "util-linux",
            "2.40.4-1",
            "Miscellaneous system utilities for Linux",
            8_388_608,
            false,
            vec!["glibc", "pam"],
        ),
        mk(
            "zlib",
            "1.3.1-2",
            "Compression library implementing the deflate compression method",
            262_144,
            false,
            vec![],
        ),
    ]
}

fn mk(name: &str, ver: &str, desc: &str, size: u64, explicit: bool, deps: Vec<&str>) -> Package {
    Package {
        name: name.into(),
        version: ver.into(),
        description: desc.into(),
        size,
        install_date: "2024-01-01".into(),
        is_explicit: explicit,
        depends: deps.into_iter().map(String::from).collect(),
        source: PackageSource::Official,
    }
}
