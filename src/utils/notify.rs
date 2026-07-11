use std::process::Command;

pub enum Urgency {
    Low,
    Normal,
    Critical,
}

impl Urgency {
    fn as_str(&self) -> &'static str {
        match self {
            Urgency::Low => "low",
            Urgency::Normal => "normal",
            Urgency::Critical => "critical",
        }
    }
}

/// Send a desktop notification via notify-send (no-op if not available)
pub fn send(summary: &str, body: &str, urgency: Urgency) {
    let _ = Command::new("notify-send")
        .args([
            "--app-name=pac-manager",
            &format!("--urgency={}", urgency.as_str()),
            "--icon=dialog-warning",
            "--expire-time=8000",
            summary,
            body,
        ])
        .spawn();
}

/// Send a critical anomaly notification (fire-and-forget)
pub fn anomaly_alert(message: &str) {
    send("pac-manager: Critical Anomaly", message, Urgency::Critical);
}

/// Send a disk full warning
pub fn disk_warning(mount: &str, pct: f32) {
    send(
        "pac-manager: Disk Nearly Full",
        &format!("{} is {:.0}% full", mount, pct),
        Urgency::Critical,
    );
}
