use serde::{Deserialize, Serialize};

/// Persisted health sample — one record per tick (every second)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthRecord {
    pub timestamp: String,
    pub score: f32,
    pub cpu_usage: f32,
    pub memory_pct: f32,
}
