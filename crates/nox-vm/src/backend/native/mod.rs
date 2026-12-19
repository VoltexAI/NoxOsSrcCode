pub mod boot;
pub mod memory;
pub mod serial;

#[cfg(target_os = "linux")]
pub mod kvm;
#[cfg(target_os = "windows")]
pub mod whpx;

use std::path::Path;

use crate::config::VmProfile;
use boot::load_linux_bzimage;
use memory::GuestMemory;

/// Runs a Nox OS kernel directly using the native Rust hypervisor (Windows WHPX or Linux KVM).
pub fn run_native_microvm(profile: &VmProfile) -> Result<(), String> {
    let kernel_str = profile.kernel_path.as_deref().ok_or_else(|| {
        "Native WHPX/KVM microVM mode requires a direct Linux bzImage (--kernel vmlinuz-nox). Use QEMU mode for full ISO/Desktop boot."
            .to_string()
    })?;
    let kernel_path = Path::new(kernel_str);
    let initrd_path = profile.initrd_path.as_deref().map(Path::new);

    let ram_bytes = (profile.memory_mb as usize).max(128) * 1024 * 1024;
    let mut mem = GuestMemory::allocate(ram_bytes)?;
    let cmdline = format!("{} nox.headless=1", profile.cmdline);
    let loaded = load_linux_bzimage(&mut mem, kernel_path, initrd_path, &cmdline)?;

    println!(
        "[nox-vm/native] Loaded bzImage ({} KiB) + initrd ({} KiB)",
        loaded.kernel_bytes / 1024,
        loaded.initrd_bytes / 1024
    );

    #[cfg(target_os = "linux")]
    {
        kvm::run_kvm(&mem, &loaded)
    }

    #[cfg(target_os = "windows")]
    {
        whpx::run_whpx(&mem, &loaded)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Native hypervisor backend is only implemented for Windows (WHPX) and Linux (KVM)".into())
    }
}
