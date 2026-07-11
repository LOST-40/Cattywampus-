use crate::utils::helpers::{format_bytes, format_duration_secs};
use sysinfo::{Disks, System};

#[derive(Debug, Clone)]
pub struct SystemStats {
    pub cpu_usage: f32,
    pub memory_used: u64,
    pub memory_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub uptime_secs: u64,
    pub hostname: String,
    pub kernel_version: String,
    pub os_version: String,
    pub disks: Vec<DiskInfo>,
    pub load_avg: (f64, f64, f64),
}

#[derive(Debug, Clone)]
pub struct DiskInfo {
    pub name: String,
    pub mount: String,
    pub used: u64,
    pub total: u64,
    pub usage_pct: f32,
}

impl SystemStats {
    pub fn memory_usage_pct(&self) -> f32 {
        if self.memory_total == 0 {
            return 0.0;
        }
        (self.memory_used as f32 / self.memory_total as f32) * 100.0
    }

    pub fn swap_usage_pct(&self) -> f32 {
        if self.swap_total == 0 {
            return 0.0;
        }
        (self.swap_used as f32 / self.swap_total as f32) * 100.0
    }

    pub fn memory_used_fmt(&self) -> String {
        format_bytes(self.memory_used)
    }
    pub fn memory_total_fmt(&self) -> String {
        format_bytes(self.memory_total)
    }
    pub fn uptime_fmt(&self) -> String {
        format_duration_secs(self.uptime_secs)
    }
}

pub struct SystemMonitor {
    sys: System,
    disks: Disks,
}

impl Default for SystemMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemMonitor {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_all();
        let disks = Disks::new_with_refreshed_list();
        Self { sys, disks }
    }

    pub fn refresh(&mut self) {
        self.sys.refresh_all();
        // sysinfo 0.32 changed `Disks::refresh` to take no arguments, and the
        // bool overload was removed. Re-creating the list with
        // `new_with_refreshed_list` is the documented way to get a fresh disk
        // snapshot in 0.32 and also picks up newly-mounted filesystems.
        self.disks = Disks::new_with_refreshed_list();
    }

    pub fn get_stats(&self) -> SystemStats {
        let disks = self
            .disks
            .iter()
            .map(|d| {
                let total = d.total_space();
                let avail = d.available_space();
                let used = total.saturating_sub(avail);
                let pct = if total > 0 {
                    (used as f32 / total as f32) * 100.0
                } else {
                    0.0
                };
                DiskInfo {
                    name: d.name().to_string_lossy().to_string(),
                    mount: d.mount_point().to_string_lossy().to_string(),
                    used,
                    total,
                    usage_pct: pct,
                }
            })
            .collect();

        let load = System::load_average();

        SystemStats {
            cpu_usage: self.sys.global_cpu_usage(),
            memory_used: self.sys.used_memory(),
            memory_total: self.sys.total_memory(),
            swap_used: self.sys.used_swap(),
            swap_total: self.sys.total_swap(),
            uptime_secs: System::uptime(),
            hostname: System::host_name().unwrap_or_else(|| "unknown".into()),
            kernel_version: System::kernel_version().unwrap_or_else(|| "unknown".into()),
            os_version: System::long_os_version().unwrap_or_else(|| "Arch Linux".into()),
            disks,
            load_avg: (load.one, load.five, load.fifteen),
        }
    }
}
