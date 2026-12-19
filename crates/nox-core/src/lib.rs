//! Shared core types, IPC protocol, service specs, and lightweight telemetry for Nox OS.

pub mod config;
pub mod ipc;
pub mod service;
pub mod sysinfo;

pub const NOX_NAME: &str = "Nox OS";
pub const NOX_VERSION: &str = "0.1.0";
pub const NOX_CODENAME: &str = "Umbra";
pub const NOX_BASE: &str = "Ubuntu 24.04 LTS (Server Minimal)";
pub const NOX_SOCKET_PATH: &str = "/run/nox-init.sock";
pub const NOX_SERVICES_DIR: &str = "/etc/nox/services";
pub const NOX_CONFIG_PATH: &str = "/etc/nox/nox.toml";
pub const NOX_LOG_DIR: &str = "/var/log/nox";

/// Formats a byte count into a concise human-readable string (e.g. `128.4 MiB`).
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}

/// Formats seconds into `Xd Xh Xm Xs`.
pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    let rem = secs % 60;
    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m {rem}s")
    } else if mins > 0 {
        format!("{mins}m {rem}s")
    } else {
        format!("{rem}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KiB");
        assert_eq!(format_bytes(1024 * 1024 * 256), "256.0 MiB");
    }

    #[test]
    fn test_format_uptime() {
        assert_eq!(format_uptime(45), "45s");
        assert_eq!(format_uptime(3661), "1h 1m 1s");
        assert_eq!(format_uptime(90061), "1d 1h 1m");
    }
}
