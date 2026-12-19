# Testing Nox OS on Windows 10 / 11

This folder (`windows-test/`) is self-contained so you can test **Nox OS 0.1.0 (Umbra)** straight on Windows after cloning or downloading the repo ZIP from GitHub.

## Contents

- `Run-Nox-OS.bat` — **One-click launcher** (assembles `nox-os.iso` automatically on first run, checks SHA-256, and opens the Nox VM Manager GUI)
- `Run-Nox-OS.ps1` — Interactive PowerShell test menu (Desktop GUI, Headless serial shell, Native WHPX microVM, QEMU installer)
- `nox-vm.exe` — Standalone 2.9 MB Windows x86_64 VM app (native Win32 GUI + Windows WHPX hypervisor + QEMU desktop engine; zero external DLL dependencies)
- `iso-parts/` — Split 48 MB chunks of `nox-os.iso` (313 MB hybrid BIOS/UEFI Live ISO, split to stay under GitHub's per-file limit) + SHA-256 checksum
- `vmlinuz-nox` & `initrd-nox.img` — Ubuntu 24.04 Server virtual kernel + Nox live initramfs (for direct kernel / native WHPX microVM testing)

---

## Quick Start (3 Steps)

1. **Download / clone this repo** and open the `windows-test` folder on Windows 10/11.
2. **Double-click `Run-Nox-OS.bat`**.
   - On first run, it automatically reassembles `nox-os.iso` (takes ~2 seconds) and verifies the SHA-256 checksum.
   - Then it opens the **Nox VM Manager** window.
3. If QEMU isn't installed on your Windows PC yet, click **Install QEMU** inside the Nox VM Manager window (or run `winget install --id SoftwareFreedomConservancy.QEMU -e`), then click **▶ Launch Nox OS**.

---

## Optional: Enable Fast Hardware Acceleration on Windows (WHPX)

Nox VM works on every Windows PC (falling back to multi-threaded TCG automatically), and runs near bare-metal speed when **Windows Hypervisor Platform** is enabled:

1. Open Start → search **"Turn Windows features on or off"**.
2. Check **Windows Hypervisor Platform**.
3. Click OK and reboot Windows.
4. Run `.\nox-vm.exe doctor` to confirm `Windows WHPX — AVAILABLE`.

---

## Inside Nox OS

- **Desktop user:** `nox` / password `nox` (auto-login enabled, passwordless `sudo-rs`)
- **Root user:** `root` / password `nox`
- **Desktop shortcuts:** Bottom **Nox** Start Menu, `Nox Control Center`, `File Manager`, `Nox Terminal` (`nox-sh`), `Super+Enter` (Terminal), `Super+E` (Files), `Alt+Tab` (Switch windows)
- **Useful commands inside Nox Terminal:**
  - `sysinfo` — Nox OS hardware & Rust userland info
  - `noxctl status` / `noxctl service list` — Inspect Rust PID 1 (`nox-init`) services
  - `nox-dash` — Full-screen live TUI resource monitor
  - `nox-pkg bundle list` / `nox-pkg bundle browser` — Install lightweight Ubuntu apps
