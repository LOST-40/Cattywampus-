use crate::core::system_monitor::DiskInfo;
use std::collections::VecDeque;

/// Predicted trend direction for a disk's usage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Trend {
    /// Usage is growing consistently
    Growing,
    /// Usage is stable (no significant change)
    Stable,
    /// Usage is declining
    Declining,
    /// Legacy alias used by the draw layer
    Shrinking = 3,
}

impl Trend {
    pub fn label(&self) -> &'static str {
        match self {
            Trend::Growing => "Growing",
            Trend::Stable => "Stable",
            Trend::Declining | Trend::Shrinking => "Shrinking",
        }
    }
}

impl std::fmt::Display for Trend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}

/// A prediction for a single disk: how long until it fills up
/// at the current rate of change.
#[derive(Debug, Clone)]
pub struct DiskPrediction {
    pub mount: String,
    pub current_pct: f32,
    pub trend: Trend,
    /// Estimated days until 100% usage. `None` if the trend is not
    /// growing or the rate is too small to extrapolate reliably.
    pub days_until_full: Option<f64>,
    /// Rate of change in percentage points per hour.
    pub rate_pct_per_hour: f64,
}

/// Predicts future disk usage based on a sliding window of recent
/// samples. Uses ordinary least squares (OLS) regression on the
/// usage percentage over time to estimate the rate of change, then
/// extrapolates to 100%.
///
/// This is a lightweight predictor — not a full time-series model.
/// It trades precision for simplicity and interpretability.
pub struct Predictor {
    /// Per-disk sliding windows: mount -> (usage_pct samples, in chronological order)
    disk_windows: std::collections::HashMap<String, VecDeque<f32>>,
    /// Number of samples to keep per disk for regression
    window_size: usize,
}

impl Predictor {
    pub fn new() -> Self {
        Self {
            disk_windows: std::collections::HashMap::new(),
            window_size: 60, // 60 seconds at 1 tick/sec
        }
    }

    /// Feed current disk samples. Called once per tick.
    pub fn feed_disks(&mut self, disks: &[DiskInfo]) {
        for d in disks {
            let window = self
                .disk_windows
                .entry(d.mount.clone())
                .or_insert_with(|| VecDeque::with_capacity(self.window_size));
            window.push_back(d.usage_pct);
            if window.len() > self.window_size {
                window.pop_front();
            }
        }
    }

    /// Generate predictions for all disks that have enough data.
    /// Requires at least 10 samples to produce a prediction.
    pub fn predict(&self, disks: &[DiskInfo]) -> Vec<DiskPrediction> {
        disks
            .iter()
            .map(|d| {
                let window = self.disk_windows.get(&d.mount);
                let (trend, days_until_full, rate_pct_per_hour) = match window {
                    Some(w) if w.len() >= 10 => {
                        let (slope, _) = ols(w);
                        // slope is %/tick (1 tick = 1 second)
                        let rate_per_hour = slope * 3600.0;
                        let trend = if slope > 0.05 {
                            Trend::Growing
                        } else if slope < -0.05 {
                            Trend::Shrinking
                        } else {
                            Trend::Stable
                        };
                        let days_until_full = if slope > 0.0 && d.usage_pct < 100.0 {
                            let remaining_pct = 100.0_f64 - d.usage_pct as f64;
                            let secs = remaining_pct / slope;
                            Some(secs / 86400.0)
                        } else {
                            None
                        };
                        (trend, days_until_full, rate_per_hour)
                    }
                    _ => (Trend::Stable, None, 0.0),
                };
                DiskPrediction {
                    mount: d.mount.clone(),
                    current_pct: d.usage_pct,
                    trend,
                    days_until_full,
                    rate_pct_per_hour,
                }
            })
            .collect()
    }

    /// Alias used by the draw layer (`predict_disk` → `predict`).
    pub fn predict_disk(&self, disks: &[DiskInfo]) -> Vec<DiskPrediction> {
        self.predict(disks)
    }
}

impl Default for Predictor {
    fn default() -> Self {
        Self::new()
    }
}

/// Ordinary least squares regression on a time series.
/// Returns (slope, intercept) where x = 0, 1, 2, ... (sample index)
/// and y = the usage percentage.
///
/// slope is in units of %/sample (i.e. %/second at 1 tick/sec).
fn ols(samples: &VecDeque<f32>) -> (f64, f64) {
    let n = samples.len() as u64;
    if n < 2 {
        return (0.0, 0.0);
    }
    let n_f = n as f64;

    let sum_x: f64 = (0..n).map(|x| x as f64).sum();
    let sum_x2: f64 = (0..n).map(|x| (x as f64) * (x as f64)).sum();
    let sum_y: f64 = samples.iter().map(|&v| v as f64).sum();
    let sum_xy: f64 = samples
        .iter()
        .enumerate()
        .map(|(i, &v)| i as f64 * v as f64)
        .sum();

    let denom = n_f * sum_x2 - sum_x * sum_x;
    if denom.abs() < 1e-10 {
        return (0.0, sum_y / n_f);
    }

    let slope = (n_f * sum_xy - sum_x * sum_y) / denom;
    let intercept = (sum_y - slope * sum_x) / n_f;
    (slope, intercept)
}
