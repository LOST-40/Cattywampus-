use crate::core::system_monitor::SystemStats;
use std::cmp::Ordering;

/// A scored health report for the overall system.
///
/// The health scorer combines CPU, memory, disk, and package health
/// into a single 0–100 score with a qualitative summary, a list of
/// active issues, and actionable suggestions.
#[derive(Debug, Clone)]
pub struct HealthReport {
    pub score: f32,
    pub cpu_score: f32,
    pub memory_score: f32,
    pub disk_score: f32,
    pub package_score: f32,
    pub issues: Vec<String>,
    pub suggestions: Vec<String>,
}

impl HealthReport {
    /// Qualitative summary label based on the overall score.
    pub fn summary(&self) -> &'static str {
        if self.score >= 90.0 {
            "Excellent"
        } else if self.score >= 75.0 {
            "Good"
        } else if self.score >= 50.0 {
            "Fair"
        } else if self.score >= 25.0 {
            "Poor"
        } else {
            "Critical"
        }
    }
}

/// Calculates a composite health score from system stats and
/// package metadata (orphan count, update count).
///
/// Each subsystem (CPU, memory, disk, packages) is scored 0–100
/// independently, then combined with configurable weights:
///   - CPU: 30%
///   - Memory: 30%
///   - Disk: 25%
///   - Packages: 15%
///
/// The scoring model is intentionally simple: percentage-based
/// penalty proportional to usage. A CPU at 50% usage gets a
/// cpu_score of 50 (i.e. 100 - 50). This keeps the model
/// transparent and easy to reason about.
pub struct HealthScorer {
    /// Per-disk history for tracking trends (mount -> recent usage %)
    disk_history: std::collections::HashMap<String, std::collections::VecDeque<f32>>,
}

impl HealthScorer {
    pub fn new() -> Self {
        Self {
            disk_history: std::collections::HashMap::new(),
        }
    }

    /// Calculate a full health report from the current stats.
    ///
    /// `orphan_count` and `update_count` come from PackageManager;
    /// they feed the package health sub-score.
    pub fn calculate(
        &mut self,
        stats: &SystemStats,
        orphan_count: usize,
        update_count: usize,
    ) -> HealthReport {
        let mut issues: Vec<String> = Vec::new();
        let mut suggestions: Vec<String> = Vec::new();

        // ── CPU score ────────────────────────────────────────────────
        let cpu_score = 100.0 - stats.cpu_usage;
        if stats.cpu_usage > 90.0 {
            issues.push(format!("CPU usage is critically high ({:.0}%)", stats.cpu_usage));
            suggestions.push("Check runaway processes on the Processes tab".into());
        } else if stats.cpu_usage > 70.0 {
            issues.push(format!("CPU usage is elevated ({:.0}%)", stats.cpu_usage));
        }

        // ── Memory score ─────────────────────────────────────────────
        let mem_pct = stats.memory_usage_pct();
        let memory_score = 100.0 - mem_pct;
        if mem_pct > 90.0 {
            issues.push(format!(
                "Memory usage is critically high ({:.0}%)",
                mem_pct
            ));
            suggestions.push("Consider closing applications or adding swap".into());
        } else if mem_pct > 75.0 {
            issues.push(format!("Memory usage is elevated ({:.0}%)", mem_pct));
        }

        // ── Swap penalty ─────────────────────────────────────────────
        let swap_pct = stats.swap_usage_pct();
        let swap_penalty = if swap_pct > 50.0 { 10.0 } else { 0.0 };
        if swap_pct > 50.0 {
            issues.push(format!("Swap usage is high ({:.0}%)", swap_pct));
            suggestions.push("High swap indicates memory pressure — reduce workload or add RAM".into());
        }

        // ── Disk score ───────────────────────────────────────────────
        // The disk score is the average of all disk scores, where each
        // disk scores 100 - usage_pct. Disks above 95% generate issues.
        let disk_score = if stats.disks.is_empty() {
            100.0
        } else {
            let total: f32 = stats
                .disks
                .iter()
                .map(|d| {
                    // Update per-disk history for trend tracking
                    let history = self
                        .disk_history
                        .entry(d.mount.clone())
                        .or_insert_with(|| std::collections::VecDeque::with_capacity(30));
                    history.push_back(d.usage_pct);
                    if history.len() > 30 {
                        history.pop_front();
                    }

                    if d.usage_pct > 95.0 {
                        issues.push(format!(
                            "Disk {} is nearly full ({:.0}%)",
                            d.mount, d.usage_pct
                        ));
                        suggestions.push(format!(
                            "Clean up {} or move data to another volume",
                            d.mount
                        ));
                    } else if d.usage_pct > 80.0 {
                        issues.push(format!(
                            "Disk {} usage is high ({:.0}%)",
                            d.mount, d.usage_pct
                        ));
                    }
                    100.0 - d.usage_pct
                })
                .sum();
            total / stats.disks.len() as f32
        };

        // ── Package score ────────────────────────────────────────────
        // Orphans and pending updates each reduce the package score.
        // The penalty saturates so a very large number of orphans
        // doesn't push the score below 0.
        let orphan_penalty = (orphan_count as f32 * 2.0).min(30.0);
        let update_penalty = (update_count as f32 * 3.0).min(40.0);
        let package_score = (100.0 - orphan_penalty - update_penalty).max(0.0);

        if orphan_count > 10 {
            issues.push(format!("{} orphaned packages installed", orphan_count));
            suggestions.push("Remove orphans with the Orphan cleanup action (Packages tab)".into());
        } else if orphan_count > 0 {
            suggestions.push(format!(
                "{} orphaned package(s) can be removed",
                orphan_count
            ));
        }

        if update_count > 0 {
            issues.push(format!("{} package update(s) pending", update_count));
            suggestions.push("Run a system upgrade to stay current and secure".into());
        }

        // ── Composite score ──────────────────────────────────────────
        let score = (cpu_score * 0.30 + memory_score * 0.30 + disk_score * 0.25
            + package_score * 0.15)
            .clamp(0.0, 100.0)
            - swap_penalty;
        let score = score.clamp(0.0, 100.0);

        // NaN safety: if any sub-score went NaN (unlikely but possible
        // on virtualized hardware), fall back to 0.
        let score = if score.is_nan() {
            0.0
        } else {
            score
        };

        HealthReport {
            score,
            cpu_score: if cpu_score.is_nan() {
                0.0
            } else {
                cpu_score.clamp(0.0, 100.0)
            },
            memory_score: if memory_score.is_nan() {
                0.0
            } else {
                memory_score.clamp(0.0, 100.0)
            },
            disk_score: if disk_score.is_nan() {
                0.0
            } else {
                disk_score.clamp(0.0, 100.0)
            },
            package_score,
            issues,
            suggestions,
        }
    }

    /// Compare two f32 values safely, returning `Ordering::Equal` if
    /// either value is NaN. This replaces `partial_cmp().unwrap()`
    /// which would panic on NaN.
    pub fn safe_cmp(a: f32, b: f32) -> Ordering {
        a.partial_cmp(&b).unwrap_or(Ordering::Equal)
    }
}

impl Default for HealthScorer {
    fn default() -> Self {
        Self::new()
    }
}
