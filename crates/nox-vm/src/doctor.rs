#[cfg(not(target_os = "windows"))]
use std::path::Path;
use std::path::PathBuf;

use nox_core::format_bytes;
use nox_core::sysinfo::read_memory_info;

#[derive(Debug, Clone)]
pub struct HostDiagnostics {
    pub os_name: String,
    pub arch: String,
    pub cpu_cores: usize,
    pub total_ram_bytes: u64,
    pub native_hypervisor_name: String,
    pub native_hypervisor_available: bool,
    pub native_hypervisor_detail: String,
    pub qemu_binary: Option<PathBuf>,
}

impl HostDiagnostics {
    pub fn probe() -> Self {
        let mem = read_memory_info();
        let cpu_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        let (hv_name, hv_ok, hv_detail) = probe_native_hypervisor();
        let qemu_binary = find_qemu_binary();

        Self {
            os_name: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            cpu_cores,
            total_ram_bytes: mem.total_bytes,
            native_hypervisor_name: hv_name,
            native_hypervisor_available: hv_ok,
            native_hypervisor_detail: hv_detail,
            qemu_binary,
        }
    }

    pub fn print_report(&self) {
        println!("\x1b[1;32m☽ Nox VM Host Diagnostics\x1b[0m");
        println!("  Host OS:            {} ({})", self.os_name, self.arch);
        println!("  Host CPU:           {} logical cores", self.cpu_cores);
        println!("  Host Memory:        {}", format_bytes(self.total_ram_bytes));
        println!(
            "  Native Hypervisor:  {} — {} ({})",
            self.native_hypervisor_name,
            if self.native_hypervisor_available {
                "AVAILABLE"
            } else {
                "unavailable"
            },
            self.native_hypervisor_detail
        );
        match &self.qemu_binary {
            Some(p) => println!("  QEMU Desktop:       AVAILABLE ({})", p.display()),
            None => {
                println!("  QEMU Desktop:       NOT FOUND");
                #[cfg(target_os = "windows")]
                println!(
                    "    -> Install on Windows: winget install SoftwareFreedomConservancy.QEMU"
                );
                #[cfg(target_os = "linux")]
                println!("    -> Install on Linux:   sudo apt install qemu-system-x86");
            }
        }
    }
}

pub fn find_qemu_binary() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let candidates: Vec<PathBuf> = {
        let mut c = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                c.push(dir.join("qemu").join("qemu-system-x86_64.exe"));
                c.push(dir.join("qemu-system-x86_64.exe"));
            }
        }
        c.push(PathBuf::from(r"C:\Program Files\qemu\qemu-system-x86_64.exe"));
        c.push(PathBuf::from(r"C:\Program Files (x86)\qemu\qemu-system-x86_64.exe"));
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            c.push(PathBuf::from(&local).join("Programs").join("qemu").join("qemu-system-x86_64.exe"));
            c.push(PathBuf::from(&local).join("NoxVM").join("qemu").join("qemu-system-x86_64.exe"));
        }
        if let Ok(path_env) = std::env::var("PATH") {
            for entry in path_env.split(';') {
                c.push(PathBuf::from(entry).join("qemu-system-x86_64.exe"));
            }
        }
        c
    };

    #[cfg(not(target_os = "windows"))]
    let candidates: Vec<PathBuf> = {
        let mut c = vec![
            PathBuf::from("/usr/bin/qemu-system-x86_64"),
            PathBuf::from("/usr/local/bin/qemu-system-x86_64"),
        ];
        if let Ok(path_env) = std::env::var("PATH") {
            for entry in path_env.split(':') {
                c.push(PathBuf::from(entry).join("qemu-system-x86_64"));
            }
        }
        c
    };

    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(target_os = "linux")]
fn probe_native_hypervisor() -> (String, bool, String) {
    let kvm = Path::new("/dev/kvm");
    if !kvm.exists() {
        return (
            "Linux KVM".into(),
            false,
            "/dev/kvm not present (will use QEMU TCG fallback)".into(),
        );
    }
    match std::fs::OpenOptions::new().read(true).write(true).open(kvm) {
        Ok(_) => ("Linux KVM".into(), true, "/dev/kvm ready for hardware acceleration".into()),
        Err(e) => (
            "Linux KVM".into(),
            false,
            format!("/dev/kvm exists but inaccessible: {e}"),
        ),
    }
}

#[cfg(target_os = "windows")]
fn probe_native_hypervisor() -> (String, bool, String) {
    match crate::backend::native::whpx::probe_whpx() {
        Ok(true) => (
            "Windows WHPX".into(),
            true,
            "WinHvPlatform.dll active & hypervisor present".into(),
        ),
        Ok(false) => (
            "Windows WHPX".into(),
            false,
            "Enable 'Windows Hypervisor Platform' in Windows Features for hardware accel".into(),
        ),
        Err(e) => ("Windows WHPX".into(), false, e),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn probe_native_hypervisor() -> (String, bool, String) {
    let _ = Path::new("");
    ("Generic".into(), false, "use QEMU backend".into())
}
