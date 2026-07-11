use crate::core::system_monitor::SystemStats;
use std::collections::VecDeque;

/// Configurable thresholds for anomaly detection.
///
/// These values are loaded from `[thresholds]` in `pac-manager.toml`
/// via `AppConfig::to_thresholds()`. The defaults here match the
/// `ThresholdsConfig::default()` impl in `utils/config.rs`.
#[derive(Debug, Clone)]
pub struct Thresholds {
    pub cpu_warn: f32,
    pub cpu_crit: f32,
    pub mem_warn: f32,
    pub mem_crit: f32,
    pub disk_warn: f32,
    pub disk_crit: f32,
    pub swap_warn: f32,
    pub load_warn: f32,
    pub load_crit: f32,
    pub proc_cpu_crit: f32,
    pub proc_mem_crit: f32,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            cpu_warn: 70.0,
            cpu_crit: 90.0,
            mem_warn: 75.0,
            mem_crit: 90.0,
            disk_warn: 80.0,
            disk_crit: 95.0,
            swap_warn: 50.0,
            load_warn: 5.0,
            load_crit: 10.0,
            proc_cpu_crit: 80.0,
            proc_mem_crit: 50.0,
        }
    }
}

/// How severe an anomaly is considered.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Severity {
    Warning,
    Critical,
}

impl std::fmt::Display for Severity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Severity::Warning => write!(f, "WARN"),
            Severity::Critical => write!(f, "CRIT"),
        }
    }
}

/// The category of anomaly that was detected.
#[derive(Debug, Clone, PartialEq)]
pub enum AnomalyKind {
    CpuSustained,
    MemorySustained,
    SwapUsage,
    DiskUsage { mount: String, pct: f32 },
    LoadAverage,
}

/// A single detected anomaly.
#[derive(Debug, Clone)]
pub struct Anomaly {
    pub kind: AnomalyKind,
    pub severity: Severity,
    pub message: String,
}

/// Detects anomalies by feeding system stats samples and comparing
/// against configurable thresholds.
///
/// The detector maintains a small sliding window of recent samples to
/// distinguish transient spikes from sustained issues. A value must
/// exceed its threshold for at least `sustain_ticks` consecutive ticks
/// before an anomaly is raised — this prevents flapping.
pub struct AnomalyDetector {
    thresholds: Thresholds,
    /// Sliding window of recent CPU samples (length = sustain_ticks)
    cpu_window: VecDeque<f32>,
    /// Sliding window of recent memory samples
    mem_window: VecDeque<f32>,
    /// Number of consecutive ticks a value must exceed the threshold
    sustain_ticks: usize,
    /// Set of critical messages that were emitted on the *last* call to
    /// `detect()`, used by `new_critical_messages()` to return only
    /// freshly-appeared alerts.
    last_critical_messages: Vec<String>,
}

impl AnomalyDetector {
    /// Create with default thresholds.
    pub fn new() -> Self {
        Self::with_thresholds(Thresholds::default())
    }

    /// Create with custom thresholds (typically from config).
    pub fn with_thresholds(thresholds: Thresholds) -> Self {
        let sustain_ticks = 5; // 5 consecutive seconds at 1 tick/sec
        Self {
            thresholds,
            cpu_window: VecDeque::with_capacity(sustain_ticks),
            mem_window: VecDeque::with_capacity(sustain_ticks),
            sustain_ticks,
            last_critical_messages: Vec::new(),
        }
    }

    /// Feed a new system stats sample. Called once per tick.
    pub fn feed(&mut self, stats: &SystemStats) {
        self.cpu_window.push_back(stats.cpu_usage);
        if self.cpu_window.len() > self.sustain_ticks {
            self.cpu_window.pop_front();
        }
        self.mem_window.push_back(stats.memory_usage_pct());
        if self.mem_window.len() > self.sustain_ticks {
            self.mem_window.pop_front();
        }
    }

    /// Run anomaly detection against the latest stats and the
    /// accumulated sliding window. Returns all currently-active anomalies.
    pub fn detect(&self, stats: &SystemStats) -> Vec<Anomaly> {
        let mut anomalies = Vec::new();
        let t = &self.thresholds;

        // CPU sustained check
        if self.sustained_above(&self.cpu_window, t.cpu_warn) {
            let severity = if self.sustained_above(&self.cpu_window, t.cpu_crit) {
                Severity::Critical
            } else {
                Severity::Warning
            };
            anomalies.push(Anomaly {
                kind: AnomalyKind::CpuSustained,
                severity,
                message: format!(
                    "CPU sustained at {:.0}% (threshold: {:.0}%)",
                    stats.cpu_usage,
                    if severity == Severity::Critical {
                        t.cpu_crit
                    } else {
                        t.cpu_warn
                    }
                ),
            });
        }

        // Memory sustained check
        if self.sustained_above(&self.mem_window, t.mem_warn) {
            let severity = if self.sustained_above(&self.mem_window, t.mem_crit) {
                Severity::Critical
            } else {
                Severity::Warning
            };
            anomalies.push(Anomaly {
                kind: AnomalyKind::MemorySustained,
                severity,
                message: format!(
                    "Memory sustained at {:.0}% (threshold: {:.0}%)",
                    stats.memory_usage_pct(),
                    if severity == Severity::Critical {
                        t.mem_crit
                    } else {
                        t.mem_warn
                    }
                ),
            });
        }

        // Swap check (instantaneous, no sustain window needed)
        if stats.swap_usage_pct() > t.swap_warn {
            anomalies.push(Anomaly {
                kind: AnomalyKind::SwapUsage,
                severity: Severity::Warning,
                message: format!(
                    "Swap usage at {:.0}% (threshold: {:.0}%)",
                    stats.swap_usage_pct(),
                    t.swap_warn
                ),
            });
        }

        // Disk usage check
        for d in &stats.disks {
            if d.usage_pct > t.disk_crit {
                anomalies.push(Anomaly {
                    kind: AnomalyKind::DiskUsage {
                        mount: d.mount.clone(),
                        pct: d.usage_pct,
                    },
                    severity: Severity::Critical,
                    message: format!(
                        "Disk {} at {:.0}% (critical threshold: {:.0}%)",
                        d.mount, d.usage_pct, t.disk_crit
                    ),
                });
            } else if d.usage_pct > t.disk_warn {
                anomalies.push(Anomaly {
                    kind: AnomalyKind::DiskUsage {
                        mount: d.mount.clone(),
                        pct: d.usage_pct,
                    },
                    severity: Severity::Warning,
                    message: format!(
                        "Disk {} at {:.0}% (warning threshold: {:.0}%)",
                        d.mount, d.usage_pct, t.disk_warn
                    ),
                });
            }
        }

        // Load average check
        if stats.load_avg.0 as f32 > t.load_crit {
            anomalies.push(Anomaly {
                kind: AnomalyKind::LoadAverage,
                severity: Severity::Critical,
                message: format!(
                    "Load average {:.2} exceeds critical threshold {:.1}",
                    stats.load_avg.0, t.load_crit
                ),
            });
        } else if stats.load_avg.0 as f32 > t.load_warn {
            anomalies.push(Anomaly {
                kind: AnomalyKind::LoadAverage,
                severity: Severity::Warning,
                message: format!(
                    "Load average {:.2} exceeds warning threshold {:.1}",
                    stats.load_avg.0, t.load_warn
                ),
            });
        }

        anomalies
    }

    /// Return only the critical-severity anomaly messages that are *new*
    /// (i.e. not present in the previous `detect()` call). This is used
    /// to drive desktop notifications — we only notify once per
    /// anomaly onset, not every tick while it persists.
    pub fn new_critical_messages(&mut self, anomalies: &[Anomaly]) -> Vec<String> {
        let current: Vec<String> = anomalies
            .iter()
            .filter(|a| a.severity == Severity::Critical)
            .map(|a| a.message.clone())
            .collect();

        let new_msgs: Vec<String> = current
            .iter()
            .filter(|m| !self.last_critical_messages.contains(m))
            .cloned()
            .collect();

        self.last_critical_messages = current;
        new_msgs
    }

    /// Detect per-process anomalies by comparing each process's CPU and
    /// memory usage against the configured thresholds. Returns a list of
    /// anomalies, one per offending process.
    pub fn detect_process_anomalies(
        &self,
        processes: &[crate::core::process_monitor::ProcessInfo],
    ) -> Vec<Anomaly> {
        let mut anomalies = Vec::new();
        let t = &self.thresholds;

        for p in processes {
            if p.cpu_pct > t.proc_cpu_crit {
                anomalies.push(Anomaly {
                    kind: AnomalyKind::CpuSustained, // reuse kind; message is specific
                    severity: if p.cpu_pct > t.proc_cpu_crit * 1.5 {
                        Severity::Critical
                    } else {
                        Severity::Warning
                    },
                    message: format!(
                        "Process {} (PID {}) CPU at {:.0}% (threshold: {:.0}%)",
                        p.name, p.pid, p.cpu_pct, t.proc_cpu_crit
                    ),
                });
            }
            if p.mem_pct > t.proc_mem_crit {
                anomalies.push(Anomaly {
                    kind: AnomalyKind::MemorySustained,
                    severity: Severity::Warning,
                    message: format!(
                        "Process {} (PID {}) memory at {:.0}% (threshold: {:.0}%)",
                        p.name, p.pid, p.mem_pct, t.proc_mem_crit
                    ),
                });
            }
        }

        anomalies
    }

    /// Check whether all samples in the window are above `threshold`.
    fn sustained_above(&self, window: &VecDeque<f32>, threshold: f32) -> bool {
        if window.len() < self.sustain_ticks {
            return false;
        }
        window.iter().all(|&v| v > threshold)
    }
}

impl Default for AnomalyDetector {
    fn default() -> Self {
        Self::new()
    }
}
