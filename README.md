# ☽ Nox OS (v0.1.0 "Umbra")

**Nox OS** is an ultra-lightweight (*livian*) Linux desktop operating system built on an **Ubuntu 24.04 LTS Server minimal base** and powered by a custom **Rust platform** — replacing traditional C/heavyweight components with memory-safe, fast Rust software while retaining 100% access to Ubuntu's `apt` repositories, kernel drivers, and Linux ecosystem.

It ships with **`nox-vm`** (`nox-vm.exe` for Windows & `nox-vm` for Linux), a custom dual-mode Rust VM app featuring both a native Rust microVM engine (**Windows WHPX** + **Linux KVM**) and an automatic **QEMU Full-Desktop** engine with a native dark GUI launcher.

---

## Architecture Overview

| Layer | Component | Implementation |
| --- | --- | --- |
| **Base OS & Kernel** | Ubuntu 24.04 LTS (`noble`) Server Minimal + `linux-image-virtual` | Full hardware/VirtIO drivers, 60,000+ Ubuntu `apt` packages |
| **PID 1 Init & Supervisor** | `nox-init` (`/sbin/nox-init`) | Pure Rust PID 1: early mounts, zombie reaping, TOML service units, `/run/nox-init.sock` IPC |
| **Core Userland** | `rust-coreutils` (`uutils`) + `sudo-rs` | Rust replacements for POSIX coreutils (`ls`, `cp`, `mv`, `cat`, `rm`, …) and `sudo` |
| **Interactive Shell** | `nox-sh` (`/usr/local/bin/nox-sh`) | Custom Rust shell with pipelines, redirections, aliases, history, and `sysinfo` |
| **System Admin & TUI** | `noxctl`, `nox-pkg`, `nox-dash` | Rust service/power controller, Ubuntu `apt` bundle manager, and Ratatui live TUI dashboard |
| **Modified COSMIC Desktop** | **Nox COSMIC** (`cosmic-comp`, `cosmic-panel`, `cosmic-applets`, `cosmic-bg`, `cosmic-launcher`, `cosmic-term`, `cosmic-files`, `cosmic-edit`) + `nox-cosmic-session` + `seatd` | 100% Rust Wayland desktop modified with Mint/Ubuntu single bottom taskbar, Midnight Mint theme & Nox wallpaper, supervised natively by `nox-init` (zero systemd), plus X11 fallback (`nox-panel` + Openbox) |
| **Nox Desktop Apps** | `nox-center`, `nox-wallpaper`, `nox-panel` | Pure-Rust Control Center (Overview, Resources, `nox-init` Services, Software Store) running seamlessly inside COSMIC via XWayland |
| **Windows & Linux VM** | `nox-vm` / `nox-vm.exe` | Dual-mode Rust VM: Native **Windows WHPX** (`WinHvPlatform.dll`) & **Linux KVM** x86_64 `bzImage` loader + automatic **QEMU** graphical desktop backend + native Win32/X11 GUI |

---

## Repository Layout

```text
├── crates/
│   ├── nox-core/        # Shared OS config, TOML service specs, IPC protocol, /proc & Win32 telemetry
│   ├── nox-ui/          # Pure-Rust 2D GUI toolkit (tiny-skia + fontdue -> Linux X11 & Windows Win32)
│   ├── nox-init/        # Custom Rust PID 1 init system & declarative service supervisor
│   ├── nox-sh/          # Custom Rust interactive & scripting shell
│   ├── nox-tools/       # noxctl, nox-pkg (Ubuntu apt + Nox bundles), nox-dash (Ratatui TUI)
│   ├── nox-desktop/     # Pure-Rust graphical taskbar + Start Menu (nox-panel), Control Center (nox-center), wallpaper
│   └── nox-vm/          # Dual-mode Windows (.exe) & Linux VM hypervisor + native GUI/CLI manager
├── os-builder/
│   ├── Dockerfile.rootfs    # Ubuntu 24.04 Server minimal -> Nox OS rootfs builder
│   ├── build-nox-os.sh      # Master builder producing vmlinuz-nox, initrd-nox.img, nox-os.img, nox-os.iso
│   ├── rootfs-overlay/      # /etc/nox/services/*.toml, Midnight Mint Openbox theme, live initramfs hook
│   └── tests/boot-smoke-test.sh  # Automated QEMU boot test verifying PID 1, nox-sh, noxctl & desktop binaries
└── .github/workflows/build-nox-os.yml
```

---

## Running Nox OS on Windows (`nox-vm.exe`)

1. Copy `dist/nox-vm.exe` and `dist/nox-os.iso` (or `dist/nox-os.img`) into the same folder on Windows 10/11.
2. Double-click **`nox-vm.exe`** to open the native **Nox VM Manager GUI**:
   - Hardware acceleration uses **Windows Hypervisor Platform (WHPX)** automatically when enabled, and falls back smoothly to multi-threaded QEMU TCG otherwise.
   - If QEMU isn't installed yet, click **Install QEMU** inside the GUI (or run `winget install SoftwareFreedomConservancy.QEMU`).
   - Click **▶ Launch Nox OS** to boot straight into the lightweight Nox Desktop!
3. Or use the CLI in PowerShell:
   ```powershell
   .\nox-vm.exe doctor
   .\nox-vm.exe run --iso .\nox-os.iso --ram 2048 --cpus 2
   # Ultra-fast native WHPX microVM headless boot (direct kernel):
   .\nox-vm.exe run --kernel .\vmlinuz-nox --initrd .\initrd-nox.img --engine native --headless
   ```

**Default credentials inside Nox OS:**
- Desktop user: `nox` / password: `nox` (auto-login enabled, passwordless `sudo-rs`)
- Root user: `root` / password: `nox`

---

## Building from Source (Linux)

```bash
# 1. Run unit tests
make test

# 2. Build all Linux Nox OS binaries + cross-compile Windows nox-vm.exe
make linux windows

# 3. Build bootable Nox OS ext4 disk image (dist/nox-os.img) & hybrid BIOS/UEFI ISO (dist/nox-os.iso)
make os

# 4. Run automated QEMU boot verification
make smoke
```

## Inside Nox OS: Quick Commands

- `noxctl status` — Hardware, kernel, Rust coreutils, and `nox-init` status
- `noxctl service list` — View all `nox-init` supervised services
- `nox-dash` — Interactive full-screen TUI CPU/RAM/process/service monitor
- `nox-pkg bundle list` — Browse curated lightweight Ubuntu software bundles (`browser`, `dev`, `rust-cli`, `office`, `media`, `containers`)
- `nox-pkg install <ubuntu-package>` — Install any package from Ubuntu 24.04 repositories
- `nox-center` — Open the graphical Nox Control Center & Software Store
