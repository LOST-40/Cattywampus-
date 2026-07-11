use std::cmp::Ordering;
use sysinfo::{Pid, ProcessStatus, System};

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f32,
    pub mem_bytes: u64,
    pub mem_pct: f32,
    pub status: String,
    pub user: String,
    pub cmd: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SortBy {
    Cpu,
    Memory,
    Pid,
    Name,
}

pub struct ProcessMonitor {
    sys: System,
}

impl Default for ProcessMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessMonitor {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        Self { sys }
    }

    pub fn refresh(&mut self) {
        self.sys
            .refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    }

    pub fn get_processes(&self, sort: SortBy, limit: usize) -> Vec<ProcessInfo> {
        let total_mem = self.sys.total_memory().max(1);
        let mut procs: Vec<ProcessInfo> = self
            .sys
            .processes()
            .iter()
            .map(|(pid, p)| {
                let mem_pct = (p.memory() as f32 / total_mem as f32) * 100.0;
                let status = match p.status() {
                    ProcessStatus::Run => "R",
                    ProcessStatus::Sleep => "S",
                    ProcessStatus::Idle => "I",
                    ProcessStatus::Stop => "T",
                    ProcessStatus::Zombie => "Z",
                    _ => "?",
                };
                // sysinfo 0.32: cmd() returns &[OsString], must convert each element first
                let cmd_raw = p
                    .cmd()
                    .iter()
                    .map(|s| s.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join(" ");
                let cmd = if cmd_raw.is_empty() {
                    format!("[{}]", p.name().to_string_lossy())
                } else {
                    cmd_raw.chars().take(80).collect()
                };
                ProcessInfo {
                    pid: pid.as_u32(),
                    name: p.name().to_string_lossy().to_string(),
                    cpu_pct: p.cpu_usage(),
                    mem_bytes: p.memory(),
                    mem_pct,
                    status: status.to_string(),
                    user: p
                        .user_id()
                        .map(|u| u.to_string())
                        .unwrap_or_else(|| "?".into()),
                    cmd,
                }
            })
            .collect();

        match sort {
            // NaN-safe: `unwrap_or(Ordering::Equal)` prevents a panic when
            // virtualized hardware reports NaN CPU usage.
            SortBy::Cpu => {
                procs.sort_by(|a, b| b.cpu_pct.partial_cmp(&a.cpu_pct).unwrap_or(Ordering::Equal))
            }
            SortBy::Memory => procs.sort_by_key(|p| std::cmp::Reverse(p.mem_bytes)),
            SortBy::Pid => procs.sort_by_key(|p| p.pid),
            SortBy::Name => procs.sort_by(|a, b| a.name.cmp(&b.name)),
        }

        procs.into_iter().take(limit).collect()
    }

    /// Send SIGTERM (15) to a process by PID
    pub fn kill(&self, pid: u32) -> bool {
        if let Some(p) = self.sys.process(Pid::from_u32(pid)) {
            p.kill()
        } else {
            false
        }
    }

    /// Send SIGKILL (9) to a process by PID — use when SIGTERM is ignored
    pub fn kill_force(&self, pid: u32) -> bool {
        use sysinfo::Signal;
        if let Some(p) = self.sys.process(Pid::from_u32(pid)) {
            p.kill_with(Signal::Kill).unwrap_or(false)
        } else {
            false
        }
    }

    /// Top CPU consumer name + %
    pub fn top_cpu_process(&self) -> Option<(String, f32)> {
        self.sys
            .processes()
            .values()
            .max_by(|a, b| {
                a.cpu_usage()
                    .partial_cmp(&b.cpu_usage())
                    .unwrap_or(Ordering::Equal)
            })
            .map(|p| (p.name().to_string_lossy().to_string(), p.cpu_usage()))
    }
}
