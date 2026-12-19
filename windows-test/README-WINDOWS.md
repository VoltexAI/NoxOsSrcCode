# Running & Installing Nox OS 0.1.0 (Umbra) on Windows, VirtualBox, VMware, or Real PCs

Nox OS is distributed as a **single complete, unsplit, hybrid BIOS + UEFI installable ISO** (`nox-os.iso`) on GitHub Releases — no split parts required:

- **Direct Download (GitHub Release `v0.1.0`):** https://github.com/VoltexAI/NoxOsSrcCode/releases/tag/v0.1.0
  - `nox-os.iso` — Single complete installable ISO (flash to USB with Rufus/BalenaEtcher/Ventoy, or attach to VirtualBox, VMware, QEMU, Hyper-V, or `nox-vm.exe`)
  - `NoxOS-0.1.0-Windows-Ready.zip` — Complete bundle containing `nox-os.iso`, `nox-vm.exe`, `Run-Nox-OS.bat`, and `Run-Nox-OS.ps1`
  - `nox-vm.exe` — Standalone Windows x86_64 Nox VM Manager

---

## Option 1 — Quick Run or Install on Windows via `nox-vm.exe`

1. Extract `NoxOS-0.1.0-Windows-Ready.zip` (or download `nox-os.iso` next to `nox-vm.exe`).
2. Double-click **`Run-Nox-OS.bat`** (or **`nox-vm.exe`** directly).
3. If QEMU is not installed yet, click **Install QEMU** inside Nox VM Manager (or run `winget install --id SoftwareFreedomConservancy.QEMU -e`).
4. *(Optional — to permanently install Nox OS onto a virtual hard drive)* click **`+ Create 20G Disk`** inside Nox VM Manager.
5. Click **`▶ Launch Nox OS`**.
   - **Dynamic Screen Resize:** Drag the QEMU window border, maximize it, or press `Ctrl+Alt+F` for fullscreen — Nox OS automatically adjusts to any screen resolution!
   - **Real Disk Install:** Inside Nox OS, click the **Install Nox OS** icon on the bottom taskbar (or run `nox-install` in terminal) to partition the disk (GPT + Legacy BIOS & UEFI GRUB2) and install permanently.

---

## Option 2 — VirtualBox / VMware / Real PC (USB Install)

- **Real Laptop / Desktop PC:** Flash `nox-os.iso` to a USB stick using **Rufus** (DD or ISO mode), **Ventoy**, or **balenaEtcher**, boot from USB (Legacy BIOS or UEFI), and click **Install Nox OS** on the taskbar. Full Ubuntu 24.04 `linux-image-generic` GPU drivers (Intel, AMD, NVIDIA) automatically match your monitor's native resolution.
- **VirtualBox / VMware:** Create a Linux (Ubuntu 64-bit) VM with 2 GB RAM, 20 GB disk, and attach `nox-os.iso` as the optical drive (VMSVGA graphics recommended). Resizing the VM window automatically resizes Nox OS.

---

## Inside Nox OS (Modified COSMIC Rust Desktop)

- **Live User:** `nox` / password `nox` (auto-login enabled, passwordless `sudo-rs`)
- **Display Settings:** Open **Nox Control Center -> Display & Screen** for Auto-Fit Screen, resolution presets (`1280x720` up to `4K`), and HiDPI scaling (`100%`–`200%`)
- **CLI Tools:** `nox-install`, `noxctl status`, `nox-dash`, `nox-pkg`, `cosmic-randr list`
