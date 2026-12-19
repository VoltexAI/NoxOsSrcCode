pub mod native;
pub mod qemu;

use crate::config::{DisplayMode, VmEngine, VmProfile};
use crate::doctor::HostDiagnostics;

/// Launches the VM synchronously in the foreground (used by CLI `nox-vm run`).
pub fn run_foreground(profile: &VmProfile, diag: &HostDiagnostics) -> Result<(), String> {
    let use_native = match profile.engine {
        VmEngine::Native => true,
        VmEngine::Qemu => false,
        VmEngine::Auto => {
            // Auto uses native WHPX/KVM microVM when headless + direct kernel + HV available,
            // and QEMU for full graphical Nox OS Desktop or when WHPX/KVM is unavailable.
            profile.display == DisplayMode::Headless
                && diag.native_hypervisor_available
                && profile.kernel_path.is_some()
                && profile.iso_path.is_none()
        }
    };

    if use_native {
        match native::run_native_microvm(profile) {
            Ok(()) => return Ok(()),
            Err(e) if profile.engine == VmEngine::Auto => {
                eprintln!("[nox-vm] Native microVM fallback to QEMU ({e})");
            }
            Err(e) => return Err(e),
        }
    }

    let (mut child, spec) = qemu::spawn_qemu(profile, diag)?;
    println!(
        "\x1b[1;32m☽ Launching Nox OS VM '{}'\x1b[0m [{}]",
        profile.name, spec.accel_label
    );
    println!("  RAM: {} MiB | vCPUs: {} | SSH forward: localhost:{}", profile.memory_mb, profile.vcpus, profile.ssh_port);
    let status = child.wait().map_err(|e| format!("wait vm: {e}"))?;
    if !status.success() {
        return Err(format!("VM exited with status {status}"));
    }
    Ok(())
}
