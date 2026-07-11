use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub enum ServiceState {
    Active,
    Inactive,
    Failed,
    Unknown,
}

impl ServiceState {
    fn from_str(s: &str) -> Self {
        match s.trim() {
            "active" => ServiceState::Active,
            "inactive" => ServiceState::Inactive,
            "failed" => ServiceState::Failed,
            _ => ServiceState::Unknown,
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            ServiceState::Active => "active  ",
            ServiceState::Inactive => "inactive",
            ServiceState::Failed => "failed  ",
            ServiceState::Unknown => "unknown ",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServiceEnabled {
    Enabled,
    Disabled,
    Static,
    Unknown,
}

impl ServiceEnabled {
    fn from_str(s: &str) -> Self {
        match s.trim() {
            "enabled" => ServiceEnabled::Enabled,
            "disabled" => ServiceEnabled::Disabled,
            "static" => ServiceEnabled::Static,
            _ => ServiceEnabled::Unknown,
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            ServiceEnabled::Enabled => "enabled ",
            ServiceEnabled::Disabled => "disabled",
            ServiceEnabled::Static => "static  ",
            ServiceEnabled::Unknown => "unknown ",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ServiceInfo {
    pub name: String,
    pub description: String,
    pub state: ServiceState,
    pub enabled: ServiceEnabled,
    pub pid: Option<u32>,
}

pub struct SystemdManager;

// ── ServiceOps trait ──────────────────────────────────────────────────────────

/// Trait for service operations, enabling mock implementations for testing.
pub trait ServiceOps {
    fn list_services(&self) -> Vec<ServiceInfo>;
    fn journal(&self, service: &str, lines: usize) -> Vec<String>;
    fn start(&self, service: &str) -> (bool, String);
    fn stop(&self, service: &str) -> (bool, String);
    fn restart(&self, service: &str) -> (bool, String);
    fn enable(&self, service: &str) -> (bool, String);
    fn disable(&self, service: &str) -> (bool, String);
    fn action_cmd(action: ServiceAction, service: &str) -> Vec<String> where Self: Sized;
}

impl ServiceOps for SystemdManager {
    fn list_services(&self) -> Vec<ServiceInfo> {
        SystemdManager::list_services(self)
    }

    fn journal(&self, service: &str, lines: usize) -> Vec<String> {
        SystemdManager::journal(self, service, lines)
    }

    fn start(&self, service: &str) -> (bool, String) {
        SystemdManager::start(self, service)
    }

    fn stop(&self, service: &str) -> (bool, String) {
        SystemdManager::stop(self, service)
    }

    fn restart(&self, service: &str) -> (bool, String) {
        SystemdManager::restart(self, service)
    }

    fn enable(&self, service: &str) -> (bool, String) {
        SystemdManager::enable(self, service)
    }

    fn disable(&self, service: &str) -> (bool, String) {
        SystemdManager::disable(self, service)
    }

    fn action_cmd(action: ServiceAction, service: &str) -> Vec<String> {
        SystemdManager::action_cmd(action, service)
    }
}

impl Default for SystemdManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemdManager {
    pub fn new() -> Self {
        Self
    }

    /// List all .service units (active + inactive + failed)
    pub fn list_services(&self) -> Vec<ServiceInfo> {
        let out = Command::new("systemctl")
            .args([
                "list-units",
                "--type=service",
                "--all",
                "--no-pager",
                "--no-legend",
                "--output=short-precise",
            ])
            .output();

        match out {
            Ok(o) if !o.stdout.is_empty() => {
                let text = String::from_utf8_lossy(&o.stdout).to_string();
                let mut services = parse_list_units(&text);
                // Enrich with enabled/disabled status
                enrich_enabled(&mut services);
                services.sort_by(|a, b| a.name.cmp(&b.name));
                services
            }
            _ => mock_services(),
        }
    }

    /// Get the last N lines of journal for a service
    pub fn journal(&self, service: &str, lines: usize) -> Vec<String> {
        let out = Command::new("journalctl")
            .args([
                "-u",
                service,
                "-n",
                &lines.to_string(),
                "--no-pager",
                "--output=short",
            ])
            .output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|l| l.to_string())
                .collect(),
            Err(_) => vec![format!("Could not read journal for {}", service)],
        }
    }

    /// Start a service. Returns (success, output lines).
    pub fn start(&self, service: &str) -> (bool, String) {
        run_systemctl(&["start", service])
    }

    /// Stop a service.
    pub fn stop(&self, service: &str) -> (bool, String) {
        run_systemctl(&["stop", service])
    }

    /// Restart a service.
    pub fn restart(&self, service: &str) -> (bool, String) {
        run_systemctl(&["restart", service])
    }

    /// Enable a service (start at boot).
    pub fn enable(&self, service: &str) -> (bool, String) {
        run_systemctl(&["enable", service])
    }

    /// Disable a service.
    pub fn disable(&self, service: &str) -> (bool, String) {
        run_systemctl(&["disable", service])
    }

    /// Get action command string for confirmation modal display
    pub fn action_cmd(action: ServiceAction, service: &str) -> Vec<String> {
        let verb = match action {
            ServiceAction::Start => "start",
            ServiceAction::Stop => "stop",
            ServiceAction::Restart => "restart",
            ServiceAction::Enable => "enable",
            ServiceAction::Disable => "disable",
        };
        vec![
            "sudo".into(),
            "systemctl".into(),
            verb.into(),
            service.into(),
        ]
    }

    pub fn run_action(&self, action: ServiceAction, service: &str) -> (bool, String) {
        match action {
            ServiceAction::Start => self.start(service),
            ServiceAction::Stop => self.stop(service),
            ServiceAction::Restart => self.restart(service),
            ServiceAction::Enable => self.enable(service),
            ServiceAction::Disable => self.disable(service),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ServiceAction {
    Start,
    Stop,
    Restart,
    Enable,
    Disable,
}

impl ServiceAction {
    pub fn label(&self) -> &'static str {
        match self {
            ServiceAction::Start => "Start",
            ServiceAction::Stop => "Stop",
            ServiceAction::Restart => "Restart",
            ServiceAction::Enable => "Enable",
            ServiceAction::Disable => "Disable",
        }
    }
}

fn run_systemctl(args: &[&str]) -> (bool, String) {
    let mut full_args = vec!["sudo", "systemctl"];
    full_args.extend_from_slice(args);
    let result = Command::new(full_args[0]).args(&full_args[1..]).output();
    match result {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stderr).to_string()
                + &String::from_utf8_lossy(&out.stdout);
            (out.status.success(), text.trim().to_string())
        }
        Err(e) => (false, format!("Error: {}", e)),
    }
}

/// Parse `systemctl list-units --all --no-legend` output
fn parse_list_units(text: &str) -> Vec<ServiceInfo> {
    let mut services = vec![];
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("UNIT") {
            continue;
        }
        let parts: Vec<&str> = line
            .splitn(5, char::is_whitespace)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.len() < 4 {
            continue;
        }
        let name = parts[0].trim_start_matches('●').trim().to_string();
        if !name.ends_with(".service") {
            continue;
        }
        // Columns: UNIT LOAD ACTIVE SUB DESCRIPTION
        let state_str = parts[2]; // ACTIVE column
        let description = parts.get(4).unwrap_or(&"").to_string();
        services.push(ServiceInfo {
            name: name.trim_end_matches(".service").to_string(),
            description,
            state: ServiceState::from_str(state_str),
            enabled: ServiceEnabled::Unknown,
            pid: None,
        });
    }
    services
}

/// Enrich service list with enabled/disabled via `systemctl is-enabled`
fn enrich_enabled(services: &mut [ServiceInfo]) {
    if services.is_empty() {
        return;
    }
    let names: Vec<String> = services
        .iter()
        .map(|s| format!("{}.service", s.name))
        .collect();
    let out = Command::new("systemctl")
        .arg("is-enabled")
        .args(&names)
        .output();
    if let Ok(o) = out {
        // Must own the String before borrowing &str slices from it.
        // String::from_utf8_lossy returns a Cow which is dropped at the
        // end of its expression, so we call .into_owned() first.
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        let lines: Vec<&str> = text.lines().map(|l| l.trim()).collect();
        for (svc, status_line) in services.iter_mut().zip(lines.iter()) {
            svc.enabled = ServiceEnabled::from_str(status_line);
        }
    }
}

fn mock_services() -> Vec<ServiceInfo> {
    vec![
        ServiceInfo {
            name: "NetworkManager".into(),
            description: "Network Manager".into(),
            state: ServiceState::Active,
            enabled: ServiceEnabled::Enabled,
            pid: Some(892),
        },
        ServiceInfo {
            name: "bluetooth".into(),
            description: "Bluetooth service".into(),
            state: ServiceState::Active,
            enabled: ServiceEnabled::Enabled,
            pid: Some(934),
        },
        ServiceInfo {
            name: "cronie".into(),
            description: "Periodic Command Scheduler".into(),
            state: ServiceState::Active,
            enabled: ServiceEnabled::Enabled,
            pid: Some(956),
        },
        ServiceInfo {
            name: "docker".into(),
            description: "Docker Application Container".into(),
            state: ServiceState::Inactive,
            enabled: ServiceEnabled::Disabled,
            pid: None,
        },
        ServiceInfo {
            name: "sshd".into(),
            description: "OpenSSH Daemon".into(),
            state: ServiceState::Inactive,
            enabled: ServiceEnabled::Disabled,
            pid: None,
        },
        ServiceInfo {
            name: "systemd-logind".into(),
            description: "Login Service".into(),
            state: ServiceState::Active,
            enabled: ServiceEnabled::Static,
            pid: Some(1012),
        },
        ServiceInfo {
            name: "systemd-networkd".into(),
            description: "Network Configuration".into(),
            state: ServiceState::Inactive,
            enabled: ServiceEnabled::Disabled,
            pid: None,
        },
        ServiceInfo {
            name: "systemd-resolved".into(),
            description: "Network Name Resolution".into(),
            state: ServiceState::Active,
            enabled: ServiceEnabled::Enabled,
            pid: Some(876),
        },
        ServiceInfo {
            name: "upower".into(),
            description: "Daemon for power management".into(),
            state: ServiceState::Active,
            enabled: ServiceEnabled::Enabled,
            pid: Some(1087),
        },
        ServiceInfo {
            name: "cups".into(),
            description: "CUPS Scheduler".into(),
            state: ServiceState::Failed,
            enabled: ServiceEnabled::Disabled,
            pid: None,
        },
    ]
}
