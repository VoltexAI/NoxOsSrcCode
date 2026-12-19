# Testing Nox OS (Modified COSMIC Rust Desktop) on Windows 10 / 11

This folder (`windows-test/`) is self-contained so you can test **Nox OS 0.1.0 (Umbra)** with the **Modified COSMIC Rust Desktop** straight on Windows after cloning or downloading the repo from GitHub.

## Contents

- `Run-Nox-OS.bat` — **One-click launcher** (assembles `nox-os.iso` automatically on first run, checks SHA-256, and opens the Nox VM Manager GUI)
- `Run-Nox-OS.ps1` — Interactive PowerShell test menu (Desktop GUI, Direct Desktop, Headless serial shell, Native WHPX microVM, QEMU installer)
- `nox-vm.exe` — Standalone 2.9 MB Windows x86_64 VM app (native Win32 GUI + VirtIO-GPU DRM/KMS for COSMIC Wayland + Windows WHPX hypervisor + automatic TCG fallback; zero external DLL dependencies, and also auto-assembles `iso-parts/` if double-clicked directly)
- `iso-parts/` — Split 48 MB chunks of `nox-os.iso` (500 MB hybrid BIOS/UEFI Live ISO with full Rust COSMIC Wayland Desktop + Rust userland) + SHA-256 checksum
- `vmlinuz-nox` & `initrd-nox.img` — Ubuntu 24.04 Server virtual kernel + Nox live initramfs

---

## Quick Start (3 Steps)

1. **Clone or download the repo** and open the `windows-test` folder on Windows 10/11.
2. **Double-click `Run-Nox-OS.bat`** (or double-click `nox-vm.exe` directly).
   - On first run, it automatically reassembles `nox-os.iso` and verifies the SHA-256 checksum.
   - Then it opens the **Nox VM Manager** window configured for 2048 MiB RAM and `virtio-vga` (for smooth COSMIC Wayland graphics).
3. If QEMU isn't installed on your Windows PC yet, click **Install QEMU** inside the Nox VM Manager window (or run `winget install --id SoftwareFreedomConservancy.QEMU -e`), then click **▶ Launch Nox OS**.

---

## Inside Nox OS (Modified COSMIC Desktop)

- **Desktop user:** `nox` / password `nox` (auto-login enabled, passwordless `sudo-rs`)
- **Root user:** `root` / password `nox`
- **Modified COSMIC Bottom Taskbar (Left to Right):**
  - COSMIC App Library · COSMIC Launcher · **Nox Control Center** · **COSMIC Terminal (`nox-sh`)** · **COSMIC Files** · **COSMIC Edit** · **Nox System Monitor (`nox-dash`)**
  - Right tray: Tiling switcher · Audio · Network · Clock · Power Menu
- **Useful commands inside COSMIC Terminal (`nox-sh`):**
  - `sysinfo` — Nox OS hardware & Rust userland info
  - `noxctl status` / `noxctl service list` — Inspect Rust PID 1 (`nox-init`) & `seatd` services
  - `nox-dash` — Full-screen live TUI resource monitor
  - `nox-pkg bundle list` / `nox-pkg bundle browser` — Install Ubuntu apps & bundles
