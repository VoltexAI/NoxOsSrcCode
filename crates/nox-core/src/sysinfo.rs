use serde::{Deserialize, Serialize};
#[cfg(target_os = "linux")]
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::fs;

use crate::{NOX_BASE, NOX_NAME, NOX_VERSION};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryInfo {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
}

impl MemoryInfo {
    pub fn used_percent(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / self.total_bytes as f64 * 100.0) as f32
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiskInfo {
    pub mount_point: String,
    pub fs_type: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NetInterfaceInfo {
    pub name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub state: String,
    pub rss_kb: u64,
    pub cmdline: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CpuRawSample {
    pub total: u64,
    pub idle: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemSnapshot {
    pub os_name: String,
    pub os_version: String,
    pub base_distro: String,
    pub kernel: String,
    pub hostname: String,
    pub arch: String,
    pub cpu_model: String,
    pub cpu_cores: usize,
    pub cpu_usage_percent: f32,
    pub load_avg: (f32, f32, f32),
    pub uptime_secs: u64,
    pub memory: MemoryInfo,
    pub disks: Vec<DiskInfo>,
    pub network: Vec<NetInterfaceInfo>,
    pub processes: Vec<ProcessInfo>,
    pub rust_coreutils_active: bool,
    pub init_system: String,
}

#[derive(Default)]
pub struct CpuTracker {
    prev: Option<CpuRawSample>,
}

impl CpuTracker {
    pub fn new() -> Self {
        Self {
            prev: read_cpu_raw(),
        }
    }

    pub fn sample_percent(&mut self) -> f32 {
        let Some(curr) = read_cpu_raw() else {
            return 0.0;
        };
        let pct = if let Some(prev) = &self.prev {
            let d_total = curr.total.saturating_sub(prev.total);
            let d_idle = curr.idle.saturating_sub(prev.idle);
            if d_total == 0 {
                0.0
            } else {
                ((d_total - d_idle) as f64 / d_total as f64 * 100.0) as f32
            }
        } else {
            0.0
        };
        self.prev = Some(curr);
        pct.clamp(0.0, 100.0)
    }
}

impl SystemSnapshot {
    pub fn collect(cpu_percent: f32) -> Self {
        let (os_name, os_version) = read_os_release();
        Self {
            os_name,
            os_version,
            base_distro: NOX_BASE.to_string(),
            kernel: read_kernel_version(),
            hostname: read_hostname(),
            arch: std::env::consts::ARCH.to_string(),
            cpu_model: read_cpu_model(),
            cpu_cores: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1),
            cpu_usage_percent: cpu_percent,
            load_avg: read_loadavg(),
            uptime_secs: read_uptime_secs(),
            memory: read_memory_info(),
            disks: read_disks(),
            network: read_network(),
            processes: read_processes(32),
            rust_coreutils_active: detect_rust_coreutils(),
            init_system: detect_init_system(),
        }
    }
}

fn read_os_release() -> (String, String) {
    #[cfg(target_os = "linux")]
    {
        if let Ok(content) = fs::read_to_string("/etc/os-release") {
            let mut map = HashMap::new();
            for line in content.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    map.insert(k.trim(), v.trim().trim_matches('"'));
                }
            }
            let name = map
                .get("PRETTY_NAME")
                .or_else(|| map.get("NAME"))
                .copied()
                .unwrap_or(NOX_NAME)
                .to_string();
            let ver = map
                .get("VERSION_ID")
                .copied()
                .unwrap_or(NOX_VERSION)
                .to_string();
            return (name, ver);
        }
    }
    (format!("{NOX_NAME} {NOX_VERSION}"), NOX_VERSION.to_string())
}

fn read_kernel_version() -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(s) = fs::read_to_string("/proc/sys/kernel/osrelease") {
            return s.trim().to_string();
        }
        return "linux".to_string();
    }
    #[cfg(target_os = "windows")]
    {
        return "Windows Host (x86_64)".to_string();
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        "unknown".to_string()
    }
}

fn read_hostname() -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(s) = fs::read_to_string("/proc/sys/kernel/hostname") {
            let t = s.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "nox-os".to_string())
}

fn read_cpu_model() -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(content) = fs::read_to_string("/proc/cpuinfo") {
            for line in content.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    if k.trim() == "model name" {
                        return v.trim().to_string();
                    }
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(id) = std::env::var("PROCESSOR_IDENTIFIER") {
            return id;
        }
    }
    "x86_64 Processor".to_string()
}

pub fn read_cpu_raw() -> Option<CpuRawSample> {
    #[cfg(target_os = "linux")]
    {
        let content = fs::read_to_string("/proc/stat").ok()?;
        let line = content.lines().next()?;
        let mut nums = line
            .split_whitespace()
            .skip(1)
            .filter_map(|v| v.parse::<u64>().ok());
        let user = nums.next().unwrap_or(0);
        let nice = nums.next().unwrap_or(0);
        let system = nums.next().unwrap_or(0);
        let idle = nums.next().unwrap_or(0);
        let iowait = nums.next().unwrap_or(0);
        let irq = nums.next().unwrap_or(0);
        let softirq = nums.next().unwrap_or(0);
        let steal = nums.next().unwrap_or(0);
        let total = user + nice + system + idle + iowait + irq + softirq + steal;
        Some(CpuRawSample {
            total,
            idle: idle + iowait,
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

fn read_loadavg() -> (f32, f32, f32) {
    #[cfg(target_os = "linux")]
    {
        if let Ok(s) = fs::read_to_string("/proc/loadavg") {
            let mut parts = s.split_whitespace();
            let a = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let b = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let c = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            return (a, b, c);
        }
    }
    (0.0, 0.0, 0.0)
}

pub fn read_uptime_secs() -> u64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(s) = fs::read_to_string("/proc/uptime") {
            if let Some(first) = s.split_whitespace().next() {
                if let Ok(val) = first.parse::<f64>() {
                    return val as u64;
                }
            }
        }
    }
    0
}

pub fn read_memory_info() -> MemoryInfo {
    #[cfg(target_os = "linux")]
    {
        let Ok(content) = fs::read_to_string("/proc/meminfo") else {
            return MemoryInfo::default();
        };
        let mut kb: HashMap<&str, u64> = HashMap::new();
        for line in content.lines() {
            if let Some((k, rest)) = line.split_once(':') {
                if let Some(num) = rest.split_whitespace().next().and_then(|n| n.parse().ok()) {
                    kb.insert(k.trim(), num);
                }
            }
        }
        let total = kb.get("MemTotal").copied().unwrap_or(0) * 1024;
        let avail = kb
            .get("MemAvailable")
            .or_else(|| kb.get("MemFree"))
            .copied()
            .unwrap_or(0)
            * 1024;
        let swap_total = kb.get("SwapTotal").copied().unwrap_or(0) * 1024;
        let swap_free = kb.get("SwapFree").copied().unwrap_or(0) * 1024;
        return MemoryInfo {
            total_bytes: total,
            available_bytes: avail,
            used_bytes: total.saturating_sub(avail),
            swap_total_bytes: swap_total,
            swap_used_bytes: swap_total.saturating_sub(swap_free),
        };
    }

    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::SystemInformation::{
            GlobalMemoryStatusEx, MEMORYSTATUSEX,
        };
        let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
            let total = mem.ullTotalPhys;
            let avail = mem.ullAvailPhys;
            return MemoryInfo {
                total_bytes: total,
                available_bytes: avail,
                used_bytes: total.saturating_sub(avail),
                swap_total_bytes: 0,
                swap_used_bytes: 0,
            };
        }
        return MemoryInfo::default();
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        MemoryInfo::default()
    }
}

fn read_disks() -> Vec<DiskInfo> {
    #[cfg(target_os = "linux")]
    {
        use std::ffi::CString;
        let Ok(mounts) = fs::read_to_string("/proc/mounts") else {
            return Vec::new();
        };
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for line in mounts.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 3 {
                continue;
            }
            let mount = parts[1];
            let fs_type = parts[2];
            if !matches!(
                fs_type,
                "ext4" | "ext3" | "xfs" | "btrfs" | "overlay" | "vfat" | "squashfs" | "tmpfs"
            ) {
                continue;
            }
            if mount.starts_with("/sys")
                || mount.starts_with("/proc")
                || mount.starts_with("/dev")
                || (fs_type == "tmpfs" && mount != "/tmp" && mount != "/run")
            {
                continue;
            }
            if !seen.insert(mount.to_string()) {
                continue;
            }
            let Ok(cpath) = CString::new(mount) else {
                continue;
            };
            let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
            if unsafe { libc::statvfs(cpath.as_ptr(), &mut st) } == 0 && st.f_blocks > 0 {
                let bsize = st.f_frsize as u64;
                let total = (st.f_blocks as u64).saturating_mul(bsize);
                let avail = (st.f_bavail as u64).saturating_mul(bsize);
                out.push(DiskInfo {
                    mount_point: mount.to_string(),
                    fs_type: fs_type.to_string(),
                    total_bytes: total,
                    available_bytes: avail,
                    used_bytes: total.saturating_sub(avail),
                });
            }
        }
        out
    }
    #[cfg(not(target_os = "linux"))]
    {
        Vec::new()
    }
}

fn read_network() -> Vec<NetInterfaceInfo> {
    #[cfg(target_os = "linux")]
    {
        let Ok(content) = fs::read_to_string("/proc/net/dev") else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for line in content.lines().skip(2) {
            let Some((iface, rest)) = line.split_once(':') else {
                continue;
            };
            let nums: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
            if nums.len() >= 9 {
                out.push(NetInterfaceInfo {
                    name: iface.trim().to_string(),
                    rx_bytes: nums[0],
                    tx_bytes: nums[8],
                });
            }
        }
        out
    }
    #[cfg(not(target_os = "linux"))]
    {
        Vec::new()
    }
}

fn read_processes(limit: usize) -> Vec<ProcessInfo> {
    #[cfg(target_os = "linux")]
    {
        let Ok(entries) = fs::read_dir("/proc") else {
            return Vec::new();
        };
        let mut procs = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(pid_str) = name.to_str() else {
                continue;
            };
            let Ok(pid) = pid_str.parse::<u32>() else {
                continue;
            };
            let status_path = entry.path().join("status");
            let Ok(status) = fs::read_to_string(&status_path) else {
                continue;
            };
            let mut proc_name = String::new();
            let mut state = String::new();
            let mut rss_kb = 0u64;
            for line in status.lines() {
                if let Some(v) = line.strip_prefix("Name:") {
                    proc_name = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("State:") {
                    state = v.trim().split_whitespace().next().unwrap_or("?").to_string();
                } else if let Some(v) = line.strip_prefix("VmRSS:") {
                    rss_kb = v
                        .trim()
                        .split_whitespace()
                        .next()
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(0);
                }
            }
            let cmdline = fs::read_to_string(entry.path().join("cmdline"))
                .unwrap_or_default()
                .replace('\0', " ")
                .trim()
                .to_string();
            procs.push(ProcessInfo {
                pid,
                name: proc_name,
                state,
                rss_kb,
                cmdline,
            });
        }
        procs.sort_by(|a, b| b.rss_kb.cmp(&a.rss_kb).then(a.pid.cmp(&b.pid)));
        procs.truncate(limit);
        procs
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = limit;
        Vec::new()
    }
}

fn detect_rust_coreutils() -> bool {
    #[cfg(target_os = "linux")]
    {
        if std::path::Path::new("/usr/bin/uutils").exists()
            || std::path::Path::new("/usr/lib/cargo/bin/coreutils").exists()
        {
            return true;
        }
        if let Ok(link) = fs::read_link("/usr/bin/ls") {
            let s = link.to_string_lossy();
            if s.contains("coreutils") || s.contains("uutils") {
                return true;
            }
        }
    }
    false
}

fn detect_init_system() -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(comm) = fs::read_to_string("/proc/1/comm") {
            let c = comm.trim();
            if !c.is_empty() {
                return c.to_string();
            }
        }
    }
    "nox-init".to_string()
}
