# ❖ Nox OS (v0.1.0 "Umbra")

**Nox OS** is a lightweight (*livian*) Linux desktop operating system built on an **Ubuntu 24.04 LTS minimal base** and powered by a custom **Rust platform** — replacing traditional heavy components with memory-safe, fast Rust software (`nox-init`, `uutils-coreutils`, `sudo-rs`, `nox-sh`, Modified Rust **COSMIC Wayland Desktop**, and `nox-install`) while keeping full access to Ubuntu's `apt` repositories, kernel hardware drivers, and Linux ecosystem.

It ships as a **single complete, unsplit, hybrid Legacy BIOS + UEFI installable ISO** (`nox-os.iso`) alongside **`nox-vm`** (`nox-vm.exe` for Windows & `nox-vm` for Linux).

---

## Direct Download (Single Complete Installable ISO — No Split Parts)

Download directly from **[GitHub Release `v0.1.0`](https://github.com/VoltexAI/NoxOsSrcCode/releases/tag/v0.1.0)**:

- **`nox-os.iso`** (~1.31 GiB) — Complete unsplit hybrid BIOS + UEFI installable ISO (flash to USB via Rufus/Ventoy/balenaEtcher, or boot in VirtualBox, VMware, QEMU, Hyper-V, or `nox-vm.exe`)
- **`NoxOS-0.1.0-Windows-Ready.zip`** — All-in-one Windows bundle (`nox-os.iso` + `nox-vm.exe` + `Run-Nox-OS.bat` + `Run-Nox-OS.ps1`)
- **`nox-vm.exe`** — Standalone Windows x86_64 Nox VM Manager (with embedded icon, WHPX/TCG auto-fallback, dynamic window resize, and one-click 20 GB virtual disk creation)

---

## Architecture Overview

| Layer | Component | Implementation |
| --- | --- | --- |
| **Base OS & Kernel** | Ubuntu 24.04 LTS (`noble`) + `linux-image-generic` | Full bare-metal Intel/AMD/NVIDIA GPU, Wi-Fi, USB/NVMe, and VM (`virtio-gpu`, `vmwgfx`, `vboxvideo`, `qxl`) drivers + 60,000+ Ubuntu `apt` packages |
| **PID 1 Init & Supervisor** | `nox-init` (`/sbin/nox-init`) | Pure Rust PID 1: early mounts (preserving live initramfs mounts), zombie reaping, TOML service units, `/run/nox-init.sock` IPC |
| **Core Userland** | `rust-coreutils` (`uutils`) + `sudo-rs` | Rust replacements for POSIX coreutils (`ls`, `cp`, `mv`, `cat`, `rm`, …) and `sudo` |
| **Interactive Shell** | `nox-sh` (`/usr/local/bin/nox-sh`) | Custom Rust shell with pipelines, redirections, aliases, history, and crimson 4-tile `sysinfo` |
| **System Tools & Installer** | `nox-install`, `noxctl`, `nox-pkg`, `nox-dash` | Real GPT disk installer (**both Legacy BIOS + UEFI GRUB2**), service/power controller, Ubuntu `apt` bundle manager, and Ratatui live TUI monitor |
| **Modified COSMIC Desktop** | **Nox COSMIC** (`cosmic-comp`, `cosmic-panel`, `cosmic-applets`, `cosmic-bg`, `cosmic-randr`, `cosmic-launcher`, `cosmic-term`, `cosmic-files`, `cosmic-edit`) + `nox-cosmic-session` + `seatd` | 100% Rust Wayland desktop in subtle Obsidian Charcoal & Crimson Dark styling (4px corners, minimize/maximize/close, flush single bottom taskbar), supervised natively by `nox-init` (zero systemd), with **automatic DRM/EDID resolution fitting** for any physical monitor or VM window resize, plus X11 fallback (`nox-panel` + Openbox) |
| **Nox Control Center** | `nox-center` | Pure-Rust Control Center with Overview, **Display & Screen** (Auto-Fit, HD–4K presets, 100%–200% HiDPI scaling), Resources, `nox-init` Services, Software Store, and one-click **Install Nox OS** |
| **Windows & Linux VM** | `nox-vm` / `nox-vm.exe` | Dual-mode Rust VM: Native **Windows WHPX** (`WinHvPlatform.dll`) & **Linux KVM** loader + **QEMU** graphical desktop backend (`virtio-vga,edid=on` dynamic resize + 20 GB virtual disk creator) + native Win32/X11 GUI |

---

## Dynamic Screen Resolution & Display Scaling

Nox OS adapts automatically to any screen size like a standard desktop Linux distribution:
- **Real laptops & monitors:** Ubuntu `linux-image-generic` + `udevd` loads native Intel/AMD/NVIDIA DRM/KMS drivers and matches the monitor's EDID preferred resolution automatically.
- **Virtual machines (QEMU / `nox-vm.exe`, VirtualBox, VMware, SPICE):** Drag the VM window border, maximize it, or press `Ctrl+Alt+F` for fullscreen — `nox-cosmic-session` detects DRM/EDID updates and applies the new resolution via `cosmic-randr` automatically (and refreshes the wallpaper & bottom taskbar edge-to-edge).
- **Manual control:** Open **Nox Control Center -> Display & Screen** (or run `cosmic-randr list` / `cosmic-randr mode <output> <W> <H>`) to pick any resolution or 100%–200% HiDPI scaling.

---

## Installing Nox OS to a Real or Virtual Disk

1. Boot `nox-os.iso` (on a real PC via USB, inside VirtualBox/VMware, or inside `nox-vm.exe` after clicking **`+ Create 20G Disk`**).
2. Click the **Install Nox OS** icon on the bottom taskbar (or inside **Nox Control Center**, or run `nox-install` in terminal).
3. Choose the target disk, hostname, username, password, and timezone.
4. `nox-install` automatically creates a GPT layout (`bios_grub` + 256 MiB FAT32 UEFI ESP + ext4 Root), copies the clean OS rootfs, configures `/etc/fstab` & user accounts, removes live-only installer shortcuts, and installs **GRUB2 for both Legacy BIOS and UEFI (`\EFI\BOOT\BOOTX64.EFI`)**.
5. Reboot to start your permanent Nox OS installation directly from disk!

---

## Default Live ISO Credentials & Quick Commands

- **Live user:** `nox` / password `nox` (auto-login enabled, passwordless `sudo-rs`)
- **Root user:** `root` / password `nox`
- **Quick commands in `cosmic-term` (`nox-sh`):**
  - `nox-install` — Install Nox OS permanently onto a disk (BIOS + UEFI)
  - `cosmic-randr list` — Inspect connected displays & available resolutions
  - `noxctl status` / `noxctl service list` — Inspect Rust PID 1 (`nox-init`) & services
  - `nox-dash` — Interactive full-screen TUI resource monitor
  - `nox-pkg bundle list` / `nox-pkg install <pkg>` — Install Ubuntu 24.04 packages & bundles
  - `nox-center` — Open Nox Control Center (Display, Services, Software Store)

---

## Building from Source (Linux)

```bash
make test             # Run Rust workspace unit tests
make linux windows    # Build Linux Rust platform binaries + Windows nox-vm.exe
make os               # Build dist/nox-os.iso (complete hybrid BIOS+UEFI ISO) & dist/nox-os.img
make smoke            # Run automated QEMU boot verification
```
