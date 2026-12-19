use std::path::Path;
use std::process::{Child, Command};

use crate::config::{DisplayMode, VmProfile};
use crate::doctor::HostDiagnostics;

pub struct QemuLaunchSpec {
    pub binary: String,
    pub args: Vec<String>,
    pub accel_label: String,
}

/// Builds a cross-platform QEMU command tailored for Windows (WHPX/TCG) or Linux (KVM/TCG).
pub fn build_qemu_command(profile: &VmProfile, diag: &HostDiagnostics) -> Result<QemuLaunchSpec, String> {
    let qemu_bin = diag.qemu_binary.as_ref().ok_or_else(|| {
        #[cfg(target_os = "windows")]
        {
            "QEMU not found. Install it in PowerShell with: winget install SoftwareFreedomConservancy.QEMU"
                .to_string()
        }
        #[cfg(not(target_os = "windows"))]
        {
            "qemu-system-x86_64 not found. Install it with: sudo apt install qemu-system-x86"
                .to_string()
        }
    })?;

    let mut args: Vec<String> = vec![
        "-name".into(),
        format!("Nox OS — {}", profile.name),
        "-machine".into(),
        "q35".into(),
        "-m".into(),
        format!("{}M", profile.memory_mb.max(512)),
        "-smp".into(),
        profile.vcpus.max(1).to_string(),
    ];

    let accel_label = if cfg!(target_os = "windows") {
        if diag.native_hypervisor_available {
            args.extend(["-accel".into(), "whpx,kernel-irqchip=off".into(), "-cpu".into(), "qemu64".into()]);
            "Windows WHPX (Hardware Accelerated)".to_string()
        } else {
            args.extend(["-accel".into(), "tcg,thread=multi".into(), "-cpu".into(), "max".into()]);
            "QEMU TCG Multi-Thread (Software)".to_string()
        }
    } else if diag.native_hypervisor_available {
        args.extend(["-accel".into(), "kvm".into(), "-cpu".into(), "host".into()]);
        "Linux KVM (Hardware Accelerated)".to_string()
    } else {
        args.extend(["-accel".into(), "tcg,thread=multi".into(), "-cpu".into(), "max".into()]);
        "QEMU TCG Multi-Thread (Software)".to_string()
    };

    // Networking: VirtIO user-mode NAT with SSH forwarding
    args.extend([
        "-netdev".into(),
        format!("user,id=net0,hostfwd=tcp::{}-:22", profile.ssh_port),
        "-device".into(),
        "virtio-net-pci,netdev=net0".into(),
    ]);

    // Attach disk image if available
    let has_disk = profile
        .disk_path
        .as_deref()
        .map(Path::new)
        .is_some_and(Path::exists);
    if has_disk {
        let dp = profile.disk_path.as_deref().unwrap();
        let fmt = if dp.ends_with(".qcow2") { "qcow2" } else { "raw" };
        args.extend([
            "-drive".into(),
            format!("file={dp},format={fmt},if=virtio,cache=writeback"),
        ]);
    }

    // Attach ISO if available
    let has_iso = profile
        .iso_path
        .as_deref()
        .map(Path::new)
        .is_some_and(Path::exists);
    if has_iso {
        let ip = profile.iso_path.as_deref().unwrap();
        args.extend(["-cdrom".into(), ip.to_string()]);
    }

    // Direct kernel + initrd boot when configured (and no ISO override)
    let has_kernel = profile
        .kernel_path
        .as_deref()
        .map(Path::new)
        .is_some_and(Path::exists);
    if has_kernel && !has_iso {
        args.extend(["-kernel".into(), profile.kernel_path.clone().unwrap()]);
        if let Some(initrd) = &profile.initrd_path {
            if Path::new(initrd).exists() {
                args.extend(["-initrd".into(), initrd.clone()]);
            }
        }
        let mut cmdline = profile.cmdline.clone();
        if profile.display == DisplayMode::Headless && !cmdline.contains("nox.headless=1") {
            cmdline.push_str(" nox.headless=1");
        }
        args.extend(["-append".into(), cmdline]);
    } else if has_iso && !has_disk {
        args.extend(["-boot".into(), "d".into()]);
    }

    // Display & input configuration
    match profile.display {
        DisplayMode::Desktop => {
            args.extend([
                "-vga".into(),
                "std".into(),
                "-device".into(),
                "usb-ehci".into(),
                "-device".into(),
                "usb-tablet".into(),
            ]);
            if cfg!(target_os = "windows") {
                args.extend(["-display".into(), "sdl".into()]);
            }
        }
        DisplayMode::Headless => {
            args.extend(["-nographic".into(), "-serial".into(), "mon:stdio".into()]);
        }
    }

    Ok(QemuLaunchSpec {
        binary: qemu_bin.display().to_string(),
        args,
        accel_label,
    })
}

pub fn spawn_qemu(profile: &VmProfile, diag: &HostDiagnostics) -> Result<(Child, QemuLaunchSpec), String> {
    if !profile.has_boot_media() {
        return Err(
            "No Nox OS boot image found (nox-os.iso, nox-os.img, or vmlinuz-nox). Build one with `./os-builder/build-nox-os.sh` or pass --iso / --disk."
                .into(),
        );
    }
    let spec = build_qemu_command(profile, diag)?;
    let child = Command::new(&spec.binary)
        .args(&spec.args)
        .spawn()
        .map_err(|e| format!("failed to launch {}: {e}", spec.binary))?;
    Ok((child, spec))
}
