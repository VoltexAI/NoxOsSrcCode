//! Nox OS Disk Installer (`nox-install`)
//! Partitions a target disk (GPT with BIOS Boot + UEFI ESP + ext4 Root),
//! copies the clean Nox OS rootfs, configures user/hostname/fstab/timezone,
//! and installs GRUB2 for BOTH Legacy BIOS and UEFI boot.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use clap::Parser;
use nox_core::{format_bytes, NOX_CODENAME, NOX_NAME, NOX_VERSION};

const MOUNT_ROOT: &str = "/mnt/nox-install";

#[derive(Parser, Debug)]
#[command(
    name = "nox-install",
    version = NOX_VERSION,
    about = "Install Nox OS permanently onto a disk (GPT + Legacy BIOS & UEFI GRUB2)"
)]
struct Args {
    /// Target disk device (e.g. /dev/sda, /dev/vda, /dev/nvme0n1)
    #[arg(long)]
    disk: Option<String>,

    /// System hostname
    #[arg(long)]
    hostname: Option<String>,

    /// Primary username
    #[arg(long)]
    user: Option<String>,

    /// Password for the primary user and root
    #[arg(long)]
    password: Option<String>,

    /// System timezone (e.g. UTC, Europe/Madrid, America/Mexico_City)
    #[arg(long, default_value = "UTC")]
    timezone: String,

    /// Skip interactive confirmation prompt (WARNING: erases target disk)
    #[arg(long)]
    yes: bool,

    /// List detected installable disks and exit
    #[arg(long)]
    list_disks: bool,
}

#[derive(Debug, Clone)]
struct DiskInfo {
    device: String,
    name: String,
    size_bytes: u64,
    model: String,
}

fn main() {
    let args = Args::parse();

    #[cfg(not(target_os = "linux"))]
    {
        let _ = args;
        eprintln!("nox-install can only run inside Nox OS (Linux).");
        std::process::exit(1);
    }

    #[cfg(target_os = "linux")]
    {
        if args.list_disks {
            let disks = discover_disks();
            if disks.is_empty() {
                println!("No installable disks detected.");
            } else {
                for d in disks {
                    println!("{}  {}  {}", d.device, format_bytes(d.size_bytes), d.model);
                }
            }
            return;
        }

        // Auto-elevate via sudo when launched from the desktop taskbar as user `nox`
        if !is_root() {
            let exe = std::env::current_exe()
                .unwrap_or_else(|_| PathBuf::from("/usr/local/bin/nox-install"));
            let raw_args: Vec<String> = std::env::args().skip(1).collect();
            let status = Command::new("sudo").arg(&exe).args(&raw_args).status();
            match status {
                Ok(st) => std::process::exit(st.code().unwrap_or(1)),
                Err(e) => {
                    eprintln!("nox-install requires root privileges (sudo failed: {e})");
                    std::process::exit(1);
                }
            }
        }

        if let Err(e) = run_installer(args) {
            eprintln!("\n\x1b[1;31m[ERROR]\x1b[0m Installation failed: {e}");
            cleanup_mounts();
            pause_if_interactive();
            std::process::exit(1);
        }
    }
}

#[cfg(target_os = "linux")]
fn run_installer(args: Args) -> Result<(), String> {
    let interactive = !args.yes;

    println!();
    println!("\x1b[1;31m━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\x1b[0m");
    println!(
        "\x1b[1;37m  ❖  {NOX_NAME} {NOX_VERSION} \"{NOX_CODENAME}\" — Disk Installer (BIOS + UEFI)\x1b[0m"
    );
    println!("\x1b[1;31m━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\x1b[0m");
    println!();

    let disks = discover_disks();
    let disk = match args.disk {
        Some(d) => d,
        None => {
            if disks.is_empty() {
                return Err(
                    "No writable hard disks/SSDs detected. Attach a virtual disk (e.g. 8–20 GB) or connect a drive."
                        .into(),
                );
            }
            println!("\x1b[1;37mAvailable target disks:\x1b[0m");
            for (idx, d) in disks.iter().enumerate() {
                println!(
                    "  \x1b[1;31m[{}]\x1b[0m {:<16} {:>10}   {}",
                    idx + 1,
                    d.device,
                    format_bytes(d.size_bytes),
                    d.model
                );
            }
            println!();
            let choice = prompt_line("Select disk number (or full /dev/... path)", "1")?;
            if let Ok(num) = choice.parse::<usize>() {
                if num >= 1 && num <= disks.len() {
                    disks[num - 1].device.clone()
                } else {
                    return Err(format!("Invalid disk selection: {choice}"));
                }
            } else {
                choice
            }
        }
    };

    if !Path::new(&disk).exists() {
        return Err(format!("Target block device '{disk}' does not exist."));
    }
    if let Some(live_base) = live_media_base_disk() {
        if disk == live_base {
            return Err(format!(
                "Refusing to overwrite '{disk}' because it is the active Nox OS Live boot medium!"
            ));
        }
    }

    let hostname = match args.hostname {
        Some(h) if !h.trim().is_empty() => sanitize_hostname(&h)?,
        _ => {
            let h = prompt_line("Hostname", "nox-os")?;
            sanitize_hostname(&h)?
        }
    };

    let username = match args.user {
        Some(u) if !u.trim().is_empty() => sanitize_username(&u)?,
        _ => {
            let u = prompt_line("Username", "nox")?;
            sanitize_username(&u)?
        }
    };

    let password = match args.password {
        Some(p) if !p.is_empty() => p,
        _ => prompt_line("Password (for user & root)", "nox")?,
    };

    let timezone = if interactive && args.timezone == "UTC" {
        prompt_line("Timezone (e.g. UTC, Europe/Madrid, America/New_York)", "UTC")?
    } else {
        args.timezone.clone()
    };

    let p1 = partition_path(&disk, 1);
    let p2 = partition_path(&disk, 2);
    let p3 = partition_path(&disk, 3);

    println!();
    println!("\x1b[1;33mInstallation Summary:\x1b[0m");
    println!("  Target Disk : \x1b[1;31m{disk}\x1b[0m (ALL DATA WILL BE ERASED)");
    println!("  Layout      : GPT -> {p1} (2 MiB BIOS Boot) + {p2} (256 MiB UEFI ESP) + {p3} (ext4 Root)");
    println!("  Hostname    : {hostname}");
    println!("  User        : {username} (sudo enabled)");
    println!("  Timezone    : {timezone}");
    println!("  Bootloader  : GRUB2 (Dual Legacy BIOS + UEFI x86_64)");
    println!();

    if !args.yes {
        let confirm = prompt_line("Type YES to erase the disk and install Nox OS", "no")?;
        if confirm != "YES" {
            println!("Installation cancelled. No changes were made.");
            pause_if_interactive();
            return Ok(());
        }
    }

    // 1. Clean any pre-existing mounts on target disk
    step(1, 7, &format!("Preparing disk {disk} (unmounting old partitions)..."));
    cleanup_mounts();
    unmount_disk_partitions(&disk);
    let _ = run_cmd_optional("wipefs", &["-a", &disk]);

    // 2. Partition disk with GPT (BIOS boot + UEFI ESP + ext4 root)
    step(2, 7, &format!("Creating GPT partition table on {disk}..."));
    run_cmd(
        "parted",
        &[
            "-s",
            &disk,
            "mklabel",
            "gpt",
            "mkpart",
            "bios_grub",
            "1MiB",
            "3MiB",
            "set",
            "1",
            "bios_grub",
            "on",
            "mkpart",
            "NOX_EFI",
            "fat32",
            "3MiB",
            "259MiB",
            "set",
            "2",
            "esp",
            "on",
            "mkpart",
            "NOX_ROOT",
            "ext4",
            "259MiB",
            "100%",
        ],
    )?;

    let _ = run_cmd_optional("partprobe", &[&disk]);
    let _ = run_cmd_optional("udevadm", &["settle", "--timeout=5"]);
    wait_for_block(&p2)?;
    wait_for_block(&p3)?;

    // 3. Format EFI System Partition & ext4 Root
    step(3, 7, &format!("Formatting {p2} (FAT32 EFI) and {p3} (ext4 Root)..."));
    run_cmd("mkfs.vfat", &["-F", "32", "-n", "NOX_EFI", &p2])?;
    run_cmd("mkfs.ext4", &["-F", "-q", "-L", "NOX_ROOT", &p3])?;

    // 4. Mount target root & EFI partition and copy OS rootfs
    step(4, 7, "Installing Nox OS system files onto disk (this takes ~15–45 seconds)...");
    fs::create_dir_all(MOUNT_ROOT).map_err(|e| format!("mkdir {MOUNT_ROOT}: {e}"))?;
    run_cmd("mount", &[&p3, MOUNT_ROOT])?;
    let efi_mnt = format!("{MOUNT_ROOT}/boot/efi");
    fs::create_dir_all(&efi_mnt).map_err(|e| format!("mkdir {efi_mnt}: {e}"))?;
    run_cmd("mount", &[&p2, &efi_mnt])?;

    copy_rootfs(MOUNT_ROOT)?;
    install_kernel_and_initrd(MOUNT_ROOT)?;

    // 5. Configure fstab, hostname, user account, timezone, and remove Live installer shortcuts
    step(5, 7, &format!("Configuring system ('{hostname}', user '{username}', fstab)..."));
    let root_uuid = blkid_uuid(&p3)?;
    let efi_uuid = blkid_uuid(&p2)?;
    configure_target_system(
        MOUNT_ROOT,
        &root_uuid,
        &efi_uuid,
        &hostname,
        &username,
        &password,
        &timezone,
    )?;

    // 6. Install dual Legacy BIOS + UEFI GRUB2 bootloader
    step(6, 7, "Installing GRUB2 bootloader (Legacy BIOS + UEFI x86_64)...");
    install_grub(MOUNT_ROOT, &disk, &root_uuid)?;

    // 7. Unmount cleanly & flush buffers
    step(7, 7, "Syncing disk buffers and unmounting...");
    cleanup_mounts();
    let _ = run_cmd_optional("sync", &[]);

    println!();
    println!("\x1b[1;32m━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\x1b[0m");
    println!("\x1b[1;32m  ✓  Nox OS {NOX_VERSION} installed successfully on {disk}!\x1b[0m");
    println!("\x1b[1;32m━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\x1b[0m");
    println!("  Hostname : {hostname}");
    println!("  User     : {username}");
    println!("  Root UUID: {root_uuid}");
    println!("  Remove the installation ISO/USB and reboot to start Nox OS from disk.");
    println!();

    if interactive {
        let rb = prompt_line("Reboot now? (y/N)", "n")?;
        if rb.eq_ignore_ascii_case("y") || rb.eq_ignore_ascii_case("yes") {
            let _ = run_cmd_optional("/usr/local/bin/noxctl", &["reboot"]);
        }
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn copy_rootfs(target: &str) -> Result<(), String> {
    // Prefer pristine SquashFS read-only tree when running from Live ISO
    let live_ro = Path::new("/run/nox-live/ro");
    if live_ro.join("usr").is_dir() && live_ro.join("sbin/nox-init").exists() {
        println!("    Source: Clean Live SquashFS image (/run/nox-live/ro)");
        run_cmd(
            "rsync",
            &[
                "-aAXH",
                "--info=progress2",
                "--exclude=/proc/*",
                "--exclude=/sys/*",
                "--exclude=/dev/*",
                "--exclude=/run/*",
                "--exclude=/tmp/*",
                "--exclude=/mnt/*",
                "--exclude=/media/*",
                "--exclude=/lost+found",
                "/run/nox-live/ro/",
                &format!("{target}/"),
            ],
        )?;
    } else {
        println!("    Source: Running root filesystem (/)");
        run_cmd(
            "rsync",
            &[
                "-aAXH",
                "--info=progress2",
                "--exclude=/proc/*",
                "--exclude=/sys/*",
                "--exclude=/dev/*",
                "--exclude=/run/*",
                "--exclude=/tmp/*",
                "--exclude=/mnt/*",
                "--exclude=/media/*",
                "--exclude=/lost+found",
                "/",
                &format!("{target}/"),
            ],
        )?;
    }

    for dir in [
        "proc",
        "sys",
        "dev",
        "dev/pts",
        "run",
        "tmp",
        "mnt",
        "media",
        "boot/efi",
        "boot/grub",
        "var/log/nox",
    ] {
        let _ = fs::create_dir_all(Path::new(target).join(dir));
    }
    let _ = run_cmd_optional("chmod", &["1777", &format!("{target}/tmp")]);
    Ok(())
}

#[cfg(target_os = "linux")]
fn install_kernel_and_initrd(target: &str) -> Result<(), String> {
    let dst_kernel = Path::new(target).join("boot/vmlinuz-nox");
    let dst_initrd = Path::new(target).join("boot/initrd-nox.img");

    let live_kernel = Path::new("/run/nox-live/iso/live/vmlinuz");
    let live_initrd = Path::new("/run/nox-live/iso/live/initrd.img");

    let src_kernel = if live_kernel.exists() {
        Some(live_kernel.to_path_buf())
    } else {
        find_latest_boot_file("vmlinuz-")
    };

    let src_initrd = if live_initrd.exists() {
        Some(live_initrd.to_path_buf())
    } else {
        find_latest_boot_file("initrd.img-")
    };

    let k = src_kernel.ok_or_else(|| {
        "Could not locate Linux kernel (/run/nox-live/iso/live/vmlinuz or /boot/vmlinuz-*).".to_string()
    })?;
    let i = src_initrd.ok_or_else(|| {
        "Could not locate initramfs (/run/nox-live/iso/live/initrd.img or /boot/initrd.img-*).".to_string()
    })?;

    fs::copy(&k, &dst_kernel)
        .map_err(|e| format!("copy kernel {} -> {}: {e}", k.display(), dst_kernel.display()))?;
    fs::copy(&i, &dst_initrd)
        .map_err(|e| format!("copy initrd {} -> {}: {e}", i.display(), dst_initrd.display()))?;
    let _ = run_cmd_optional("chmod", &["0644", &dst_kernel.to_string_lossy(), &dst_initrd.to_string_lossy()]);
    Ok(())
}

#[cfg(target_os = "linux")]
fn find_latest_boot_file(prefix: &str) -> Option<PathBuf> {
    let mut matches: Vec<PathBuf> = fs::read_dir("/boot")
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix))
        })
        .collect();
    matches.sort();
    matches.pop()
}

#[cfg(target_os = "linux")]
fn configure_target_system(
    target: &str,
    root_uuid: &str,
    efi_uuid: &str,
    hostname: &str,
    username: &str,
    password: &str,
    timezone: &str,
) -> Result<(), String> {
    // /etc/fstab
    let fstab = format!(
        "# /etc/fstab: Nox OS static filesystem table (generated by nox-install)\n\
         UUID={root_uuid}\t/\text4\terrors=remount-ro\t0\t1\n\
         UUID={efi_uuid}\t/boot/efi\tvfat\tumask=0077\t0\t2\n\
         proc\t/proc\tproc\tdefaults\t0\t0\n\
         sysfs\t/sys\tsysfs\tdefaults\t0\t0\n"
    );
    fs::write(Path::new(target).join("etc/fstab"), fstab)
        .map_err(|e| format!("write fstab: {e}"))?;

    // /etc/hostname & /etc/hosts
    fs::write(Path::new(target).join("etc/hostname"), format!("{hostname}\n"))
        .map_err(|e| format!("write hostname: {e}"))?;
    let hosts = format!(
        "127.0.0.1\tlocalhost\n\
         127.0.1.1\t{hostname}\n\
         ::1\tlocalhost ip6-localhost ip6-loopback\n"
    );
    fs::write(Path::new(target).join("etc/hosts"), hosts)
        .map_err(|e| format!("write hosts: {e}"))?;

    // /etc/nox/nox.toml
    let nox_toml = format!(
        "hostname = \"{hostname}\"\n\
         default_user = \"{username}\"\n\
         graphical_desktop = true\n\
         autologin = true\n\
         theme = \"nox-crimson\"\n\
         shell = \"/usr/local/bin/nox-sh\"\n"
    );
    let _ = fs::create_dir_all(Path::new(target).join("etc/nox"));
    fs::write(Path::new(target).join("etc/nox/nox.toml"), nox_toml)
        .map_err(|e| format!("write nox.toml: {e}"))?;

    // Timezone
    let tz_path = Path::new(target).join("usr/share/zoneinfo").join(timezone);
    if tz_path.exists() {
        let localtime = Path::new(target).join("etc/localtime");
        let _ = fs::remove_file(&localtime);
        let _ = std::os::unix::fs::symlink(format!("/usr/share/zoneinfo/{timezone}"), &localtime);
        let _ = fs::write(Path::new(target).join("etc/timezone"), format!("{timezone}\n"));
    }

    // Remove Live-only "Install Nox OS" launcher from installed system
    let _ = fs::remove_file(Path::new(target).join("usr/share/applications/nox-install.desktop"));
    strip_installer_from_favorites(&Path::new(target).join("etc/skel/.config/cosmic/com.system76.CosmicAppList/v1/favorites"));

    // Configure user account inside chroot
    if username != "nox" {
        let create_script = format!(
            "useradd -m -s /usr/local/bin/nox-sh -G sudo,video,input,render,audio,netdev '{username}' 2>/dev/null || \
             useradd -m -s /usr/local/bin/nox-sh -G sudo,video,input,audio '{username}'; \
             mkdir -p '/home/{username}/Desktop' '/home/{username}/.config'; \
             cp -a /etc/skel/.config/. '/home/{username}/.config/' 2>/dev/null || true; \
             cp -a /home/nox/Desktop/. '/home/{username}/Desktop/' 2>/dev/null || true; \
             rm -f '/home/{username}/Desktop/nox-install.desktop'; \
             chown -R '{username}:{username}' '/home/{username}'; \
             echo '{username} ALL=(ALL:ALL) NOPASSWD: ALL' > '/etc/sudoers.d/{username}'; \
             chmod 0440 '/etc/sudoers.d/{username}'; \
             rm -f /etc/sudoers.d/nox; \
             userdel -r nox 2>/dev/null || true"
        );
        run_cmd("chroot", &[target, "/bin/sh", "-c", &create_script])?;
    } else {
        let _ = fs::remove_file(Path::new(target).join("home/nox/Desktop/nox-install.desktop"));
        let _ = fs::remove_file(Path::new(target).join("home/nox/.nox-welcomed"));
        strip_installer_from_favorites(
            &Path::new(target).join("home/nox/.config/cosmic/com.system76.CosmicAppList/v1/favorites"),
        );
    }

    // Set passwords for user and root via chpasswd
    let chpasswd_input = format!("root:{password}\n{username}:{password}\n");
    let mut child = Command::new("chroot")
        .args([target, "/usr/sbin/chpasswd"])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn chroot chpasswd: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(chpasswd_input.as_bytes())
            .map_err(|e| format!("write chpasswd: {e}"))?;
    }
    let st = child.wait().map_err(|e| format!("wait chpasswd: {e}"))?;
    if !st.success() {
        return Err(format!("chpasswd failed with status {st}"));
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn strip_installer_from_favorites(path: &Path) {
    if let Ok(raw) = fs::read_to_string(path) {
        let filtered: Vec<&str> = raw
            .lines()
            .filter(|line| !line.contains("nox-install"))
            .collect();
        let _ = fs::write(path, format!("{}\n", filtered.join("\n")));
    }
}

#[cfg(target_os = "linux")]
fn install_grub(target: &str, disk: &str, root_uuid: &str) -> Result<(), String> {
    // Bind mount virtual filesystems for chroot grub-install
    for sub in ["dev", "dev/pts", "proc", "sys", "run"] {
        let src = format!("/{sub}");
        let dst = format!("{target}/{sub}");
        let _ = fs::create_dir_all(&dst);
        run_cmd("mount", &["--bind", &src, &dst])?;
    }

    // 1. Install Legacy BIOS GRUB2 into MBR + bios_grub partition
    run_cmd(
        "chroot",
        &[
            target,
            "grub-install",
            "--target=i386-pc",
            "--boot-directory=/boot",
            "--recheck",
            disk,
        ],
    )?;

    // 2. Install UEFI x86_64 GRUB2 into /boot/efi/EFI/BOOT/BOOTX64.EFI
    // (--removable --no-nvram works reliably even when booted from Legacy BIOS Live ISO!)
    if Path::new(target).join("usr/lib/grub/x86_64-efi").is_dir() {
        let efi_res = run_cmd(
            "chroot",
            &[
                target,
                "grub-install",
                "--target=x86_64-efi",
                "--efi-directory=/boot/efi",
                "--boot-directory=/boot",
                "--bootloader-id=NoxOS",
                "--removable",
                "--no-nvram",
                "--recheck",
            ],
        );
        if let Err(e) = efi_res {
            eprintln!("    [warn] UEFI GRUB install warning (Legacy BIOS GRUB succeeded): {e}");
        }
    }

    // 3. Generate clean GRUB2 boot menu
    let grub_cfg = format!(
        "set default=0\n\
         set timeout=3\n\
         \n\
         insmod gzio\n\
         insmod part_gpt\n\
         insmod ext2\n\
         insmod all_video\n\
         \n\
         menuentry \"Nox OS {NOX_VERSION} ({NOX_CODENAME}) — Modified COSMIC Desktop\" {{\n\
             search --no-floppy --fs-uuid --set=root {root_uuid}\n\
             linux /boot/vmlinuz-nox root=UUID={root_uuid} rw init=/sbin/nox-init console=tty0 console=ttyS0,115200 quiet\n\
             initrd /boot/initrd-nox.img\n\
         }}\n\
         \n\
         menuentry \"Nox OS {NOX_VERSION} ({NOX_CODENAME}) — Recovery / Headless Console (nox-sh)\" {{\n\
             search --no-floppy --fs-uuid --set=root {root_uuid}\n\
             linux /boot/vmlinuz-nox root=UUID={root_uuid} rw init=/sbin/nox-init nox.headless=1 console=ttyS0,115200 console=tty0\n\
             initrd /boot/initrd-nox.img\n\
         }}\n"
    );
    let _ = fs::create_dir_all(Path::new(target).join("boot/grub"));
    fs::write(Path::new(target).join("boot/grub/grub.cfg"), grub_cfg)
        .map_err(|e| format!("write grub.cfg: {e}"))?;

    Ok(())
}

#[cfg(target_os = "linux")]
fn discover_disks() -> Vec<DiskInfo> {
    let live_base = live_media_base_disk();
    let mut disks = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/block") else {
        return disks;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("loop")
            || name.starts_with("ram")
            || name.starts_with("sr")
            || name.starts_with("zram")
            || name.starts_with("dm-")
            || name.starts_with("md")
        {
            continue;
        }
        let sys_path = entry.path();
        if fs::read_to_string(sys_path.join("ro"))
            .unwrap_or_default()
            .trim()
            == "1"
        {
            continue;
        }
        let sectors: u64 = fs::read_to_string(sys_path.join("size"))
            .unwrap_or_default()
            .trim()
            .parse()
            .unwrap_or(0);
        if sectors == 0 {
            continue;
        }
        let device = format!("/dev/{name}");
        if live_base.as_deref() == Some(device.as_str()) {
            continue;
        }
        let model = fs::read_to_string(sys_path.join("device/model"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if name.starts_with("vd") {
                    "VirtIO Virtual Disk".into()
                } else if name.starts_with("nvme") {
                    "NVMe SSD".into()
                } else {
                    "Disk Drive".into()
                }
            });

        disks.push(DiskInfo {
            device,
            name,
            size_bytes: sectors * 512,
            model,
        });
    }
    disks.sort_by(|a, b| a.name.cmp(&b.name));
    disks
}

#[cfg(target_os = "linux")]
fn live_media_base_disk() -> Option<String> {
    let mounts = fs::read_to_string("/proc/mounts").ok()?;
    for line in mounts.lines() {
        let mut parts = line.split_whitespace();
        let src = parts.next()?;
        let dst = parts.next()?;
        if dst == "/run/nox-live/iso" && src.starts_with("/dev/") {
            // Strip partition suffix: /dev/sdb1 -> /dev/sdb, /dev/nvme0n1p1 -> /dev/nvme0n1
            if let Some(idx) = src.rfind('p') {
                if src[..idx].chars().last().is_some_and(|c| c.is_ascii_digit())
                    && src[idx + 1..].chars().all(|c| c.is_ascii_digit())
                {
                    return Some(src[..idx].to_string());
                }
            }
            return Some(src.trim_end_matches(|c: char| c.is_ascii_digit()).to_string());
        }
    }
    None
}

fn partition_path(disk: &str, part_num: u8) -> String {
    if disk.chars().last().is_some_and(|c| c.is_ascii_digit()) {
        format!("{disk}p{part_num}")
    } else {
        format!("{disk}{part_num}")
    }
}

#[cfg(target_os = "linux")]
fn wait_for_block(path: &str) -> Result<(), String> {
    for _ in 0..30 {
        if Path::new(path).exists() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(200));
    }
    Err(format!("Partition device {path} did not appear after partitioning."))
}

#[cfg(target_os = "linux")]
fn blkid_uuid(dev: &str) -> Result<String, String> {
    let out = Command::new("blkid")
        .args(["-s", "UUID", "-o", "value", dev])
        .output()
        .map_err(|e| format!("run blkid on {dev}: {e}"))?;
    let uuid = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if uuid.is_empty() {
        return Err(format!("Failed to read UUID of {dev}"));
    }
    Ok(uuid)
}

#[cfg(target_os = "linux")]
fn unmount_disk_partitions(disk: &str) {
    let _ = run_cmd_optional("swapoff", &["-a"]);
    if let Ok(mounts) = fs::read_to_string("/proc/mounts") {
        let mut to_umount: Vec<String> = mounts
            .lines()
            .filter_map(|line| {
                let mut parts = line.split_whitespace();
                let src = parts.next()?;
                let dst = parts.next()?;
                if src.starts_with(disk) {
                    Some(dst.to_string())
                } else {
                    None
                }
            })
            .collect();
        to_umount.sort_by_key(|s| std::cmp::Reverse(s.len()));
        for m in to_umount {
            let _ = run_cmd_optional("umount", &["-l", &m]);
        }
    }
}

#[cfg(target_os = "linux")]
fn cleanup_mounts() {
    for sub in ["run", "sys", "proc", "dev/pts", "dev", "boot/efi", ""] {
        let path = if sub.is_empty() {
            MOUNT_ROOT.to_string()
        } else {
            format!("{MOUNT_ROOT}/{sub}")
        };
        let _ = run_cmd_optional("umount", &[&path]);
    }
}

#[cfg(target_os = "linux")]
fn is_root() -> bool {
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                if let Some(euid) = rest.split_whitespace().nth(1) {
                    return euid == "0";
                }
            }
        }
    }
    false
}

fn sanitize_hostname(raw: &str) -> Result<String, String> {
    let h = raw.trim().to_string();
    if h.is_empty()
        || h.len() > 63
        || !h
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
        || h.starts_with('-')
        || h.ends_with('-')
    {
        return Err(format!("Invalid hostname '{h}' (use letters, numbers, and hyphens)."));
    }
    Ok(h)
}

fn sanitize_username(raw: &str) -> Result<String, String> {
    let u = raw.trim().to_string();
    let valid_start = u
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_');
    if u.is_empty()
        || u.len() > 32
        || !valid_start
        || u == "root"
        || !u
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err(format!(
            "Invalid username '{u}' (use lowercase letters, digits, '_' or '-'; cannot be root)."
        ));
    }
    Ok(u)
}

fn prompt_line(label: &str, default: &str) -> Result<String, String> {
    print!("\x1b[1;37m{label}\x1b[0m [\x1b[36m{default}\x1b[0m]: ");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut buf = String::new();
    io::stdin()
        .read_line(&mut buf)
        .map_err(|e| format!("read input: {e}"))?;
    let trimmed = buf.trim();
    if trimmed.is_empty() {
        Ok(default.to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

#[cfg(target_os = "linux")]
fn pause_if_interactive() {
    print!("Press Enter to close...");
    let _ = io::stdout().flush();
    let mut buf = String::new();
    let _ = io::stdin().read_line(&mut buf);
}

#[cfg(target_os = "linux")]
fn step(n: u8, total: u8, msg: &str) {
    println!("\x1b[1;31m[{n}/{total}]\x1b[0m {msg}");
}

#[cfg(target_os = "linux")]
fn run_cmd(prog: &str, args: &[&str]) -> Result<(), String> {
    let st = Command::new(prog)
        .args(args)
        .status()
        .map_err(|e| format!("failed to run `{prog}`: {e}"))?;
    if !st.success() {
        return Err(format!("`{prog} {}` exited with {st}", args.join(" ")));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn run_cmd_optional(prog: &str, args: &[&str]) -> bool {
    Command::new(prog)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partition_paths_handle_sata_virtio_and_nvme() {
        assert_eq!(partition_path("/dev/vda", 1), "/dev/vda1");
        assert_eq!(partition_path("/dev/sda", 3), "/dev/sda3");
        assert_eq!(partition_path("/dev/nvme0n1", 2), "/dev/nvme0n1p2");
        assert_eq!(partition_path("/dev/mmcblk0", 3), "/dev/mmcblk0p3");
    }

    #[test]
    fn validates_hostname_and_username() {
        assert!(sanitize_hostname("nox-os").is_ok());
        assert!(sanitize_hostname("-bad").is_err());
        assert!(sanitize_username("alex_1").is_ok());
        assert!(sanitize_username("root").is_err());
        assert!(sanitize_username("BadUser").is_err());
    }
}
