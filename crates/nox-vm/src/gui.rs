use std::process::{Child, Command};
use std::time::Duration;

use nox_core::{format_bytes, NOX_NAME, NOX_VERSION};
use nox_ui::widgets::{badge, button, draw_card, nav_item};
use nox_ui::{Canvas, Color, NativeWindow, Rect, Theme, UiInput, WindowConfig, WindowEvent};

use crate::backend::qemu;
use crate::config::{load_all_profiles, save_profile, DisplayMode, VmEngine, VmProfile};
use crate::doctor::HostDiagnostics;

pub fn launch_gui() -> Result<(), String> {
    let theme = Theme::nox_crimson();
    let mut diag = HostDiagnostics::probe();
    let mut profiles = load_all_profiles();
    let mut selected = 0usize;

    let mut win = NativeWindow::create(WindowConfig::normal(
        &format!("Nox VM Manager v{NOX_VERSION} — Windows & Linux"),
        960,
        620,
    ))?;
    let (w, h) = win.size();
    let mut canvas = Canvas::new(w, h);
    let mut input = UiInput::default();

    let mut running_child: Option<Child> = None;
    let mut logs: Vec<String> = vec![
        format!("Nox VM Manager v{NOX_VERSION} ready on {} ({})", diag.os_name, diag.arch),
        format!(
            "Native Hypervisor ({}): {}",
            diag.native_hypervisor_name, diag.native_hypervisor_detail
        ),
        match &diag.qemu_binary {
            Some(p) => format!("QEMU Desktop Engine detected: {}", p.display()),
            None => "QEMU not detected yet (click 'Install QEMU' on Windows or install qemu-system-x86 on Linux).".into(),
        },
    ];
    let mut dirty = true;

    loop {
        // Check if running child exited
        if let Some(child) = running_child.as_mut() {
            if let Ok(Some(status)) = child.try_wait() {
                if !status.success() {
                    if let Some(mut err_pipe) = child.stderr.take() {
                        use std::io::Read;
                        let mut err_txt = String::new();
                        let _ = err_pipe.read_to_string(&mut err_txt);
                        for line in err_txt.lines().take(3) {
                            logs.push(format!("QEMU: {line}"));
                        }
                    }
                }
                logs.push(format!("VM stopped (exit status: {status})."));
                running_child = None;
                dirty = true;
            }
        }

        input.begin_frame();
        for ev in win.poll_events() {
            match ev {
                WindowEvent::MouseMove(x, y) => {
                    input.mouse_x = x as f32;
                    input.mouse_y = y as f32;
                    dirty = true;
                }
                WindowEvent::MouseDown(x, y, btn) => {
                    input.mouse_x = x as f32;
                    input.mouse_y = y as f32;
                    if btn == 1 {
                        input.clicked = true;
                    }
                    dirty = true;
                }
                WindowEvent::Resize(nw, nh) => {
                    canvas.resize(nw, nh);
                    dirty = true;
                }
                WindowEvent::Redraw => dirty = true,
                WindowEvent::CloseRequested => {
                    if let Some(mut ch) = running_child.take() {
                        let _ = ch.kill();
                    }
                    return Ok(());
                }
                _ => {}
            }
        }

        if dirty {
            render_vm_gui(
                &mut canvas,
                &input,
                &theme,
                &mut diag,
                &mut profiles,
                &mut selected,
                &mut running_child,
                &mut logs,
            );
            win.present(&mut canvas)?;
            dirty = false;
        }

        std::thread::sleep(Duration::from_millis(24));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_vm_gui(
    canvas: &mut Canvas,
    input: &UiInput,
    theme: &Theme,
    diag: &mut HostDiagnostics,
    profiles: &mut Vec<VmProfile>,
    selected: &mut usize,
    running_child: &mut Option<Child>,
    logs: &mut Vec<String>,
) {
    let w = canvas.width() as f32;
    let h = canvas.height() as f32;
    canvas.clear(theme.bg_deep);

    // Sidebar
    let side_w = 230.0;
    canvas.fill_rect(Rect::new(0.0, 0.0, side_w, h), theme.bg_panel);
    canvas.draw_line(side_w, 0.0, side_w, h, 1.0, theme.border);

    canvas.draw_nox_logo(34.0, 36.0, 15.0, theme.accent, theme.bg_panel);
    canvas.draw_text_bold(58.0, 19.0, "Nox VM", 18.0, theme.text_primary);
    canvas.draw_text(58.0, 40.0, "Windows & Linux Runner", 11.0, theme.text_muted);

    canvas.draw_text_bold(16.0, 74.0, "VIRTUAL MACHINES", 10.5, theme.text_muted);
    let mut py = 96.0;
    for (idx, prof) in profiles.iter().enumerate() {
        let r = Rect::new(12.0, py, side_w - 24.0, 38.0);
        if nav_item(canvas, input, r, &prof.name, idx == *selected, theme) {
            *selected = idx;
        }
        py += 44.0;
    }

    if button(
        canvas,
        input,
        Rect::new(12.0, py + 8.0, side_w - 24.0, 34.0),
        "+ New Nox OS Profile",
        false,
        theme,
    ) {
        let n = profiles.len() + 1;
        let mut p = VmProfile::default_nox();
        p.name = format!("nox-os-{n}");
        let _ = save_profile(&p);
        profiles.push(p);
        *selected = profiles.len() - 1;
        logs.push(format!("Created VM profile nox-os-{n}"));
    }

    // Host status box at bottom of sidebar
    let hbox = Rect::new(12.0, h - 102.0, side_w - 24.0, 88.0);
    draw_card(canvas, hbox, theme);
    canvas.draw_text_bold(hbox.x + 12.0, hbox.y + 10.0, "Host Acceleration", 11.5, theme.text_secondary);
    canvas.draw_text(
        hbox.x + 12.0,
        hbox.y + 30.0,
        &format!(
            "{}: {}",
            diag.native_hypervisor_name,
            if diag.native_hypervisor_available { "ON" } else { "OFF" }
        ),
        11.5,
        if diag.native_hypervisor_available {
            theme.success
        } else {
            theme.warning
        },
    );
    canvas.draw_text(
        hbox.x + 12.0,
        hbox.y + 48.0,
        &format!(
            "QEMU: {}",
            if diag.qemu_binary.is_some() { "Ready" } else { "Missing" }
        ),
        11.5,
        if diag.qemu_binary.is_some() {
            theme.success
        } else {
            theme.danger
        },
    );
    canvas.draw_text(
        hbox.x + 12.0,
        hbox.y + 66.0,
        &format!("{} cores • {}", diag.cpu_cores, format_bytes(diag.total_ram_bytes)),
        10.5,
        theme.text_muted,
    );

    // Main panel
    let cx = side_w + 24.0;
    let cw = (w - side_w - 48.0).max(260.0);
    let is_running = running_child.is_some();
    let prof = &mut profiles[*selected];

    canvas.draw_text_bold(cx, 22.0, &prof.name, 22.0, theme.text_primary);
    let (sb_text, sb_bg, sb_fg) = if is_running {
        ("RUNNING", Color::rgba(34, 197, 94, 55), theme.success)
    } else {
        ("STOPPED", theme.bg_card, theme.text_muted)
    };
    badge(canvas, cx + cw - 92.0, 24.0, sb_text, sb_bg, sb_fg);
    canvas.draw_text(
        cx,
        50.0,
        &format!("{NOX_NAME} Virtual Machine • Dual-Mode WHPX/KVM + QEMU Engine"),
        12.5,
        theme.text_secondary,
    );

    // Action bar
    let launch_rect = Rect::new(cx, 82.0, 190.0, 42.0);
    if !is_running {
        if button(canvas, input, launch_rect, "▶  Launch Nox OS", true, theme) {
            *diag = HostDiagnostics::probe();
            prof.auto_discover_images();
            let _ = save_profile(prof);
            match qemu::spawn_qemu(prof, diag) {
                Ok((child, spec)) => {
                    logs.push(format!(
                        "Started '{}' via {} (pid {})",
                        prof.name,
                        spec.accel_label,
                        child.id()
                    ));
                    *running_child = Some(child);
                }
                Err(e) => logs.push(format!("Launch error: {e}")),
            }
        }
    } else if button(canvas, input, launch_rect, "■  Stop VM", true, theme) {
        if let Some(mut ch) = running_child.take() {
            let _ = ch.kill();
            let _ = ch.wait();
            logs.push(format!("Stopped VM '{}'.", prof.name));
        }
    }

    if button(
        canvas,
        input,
        Rect::new(cx + 202.0, 82.0, 150.0, 42.0),
        "Save Profile",
        false,
        theme,
    ) {
        match save_profile(prof) {
            Ok(p) => logs.push(format!("Saved profile to {}", p.display())),
            Err(e) => logs.push(format!("Save error: {e}")),
        }
    }

    if button(
        canvas,
        input,
        Rect::new(cx + 364.0, 82.0, 160.0, 42.0),
        "Scan Images & QEMU",
        false,
        theme,
    ) {
        *diag = HostDiagnostics::probe();
        prof.auto_discover_images();
        logs.push(format!(
            "Scan: ISO={:?}, QEMU={}",
            prof.iso_path,
            diag.qemu_binary.is_some()
        ));
    }

    #[cfg(target_os = "windows")]
    if diag.qemu_binary.is_none()
        && button(
            canvas,
            input,
            Rect::new(cx + 536.0, 82.0, 148.0, 42.0),
            "Install QEMU",
            false,
            theme,
        )
    {
        let _ = Command::new("powershell")
            .args([
                "-NoExit",
                "-Command",
                "winget install --id SoftwareFreedomConservancy.QEMU -e",
            ])
            .spawn();
        logs.push("Opened PowerShell to install QEMU via winget.".into());
    }

    // Hardware resource cards
    let half = (cw - 16.0) * 0.5;
    let ram_card = Rect::new(cx, 142.0, half, 112.0);
    draw_card(canvas, ram_card, theme);
    canvas.draw_text_bold(ram_card.x + 16.0, ram_card.y + 14.0, "VM Memory (RAM)", 13.5, theme.text_secondary);
    canvas.draw_text_bold(
        ram_card.x + 16.0,
        ram_card.y + 40.0,
        &format!("{} MiB", prof.memory_mb),
        20.0,
        theme.accent,
    );
    if button(
        canvas,
        input,
        Rect::new(ram_card.x + ram_card.w - 110.0, ram_card.y + 38.0, 42.0, 34.0),
        "-",
        false,
        theme,
    ) {
        prof.memory_mb = prof.memory_mb.saturating_sub(256).max(512);
    }
    if button(
        canvas,
        input,
        Rect::new(ram_card.x + ram_card.w - 58.0, ram_card.y + 38.0, 42.0, 34.0),
        "+",
        false,
        theme,
    ) {
        prof.memory_mb = (prof.memory_mb + 256).min(16384);
    }
    canvas.draw_text(
        ram_card.x + 16.0,
        ram_card.y + 84.0,
        "Recommended for Nox Desktop: 1024 - 2048 MiB",
        11.0,
        theme.text_muted,
    );

    let cpu_card = Rect::new(cx + half + 16.0, 142.0, half, 112.0);
    draw_card(canvas, cpu_card, theme);
    canvas.draw_text_bold(cpu_card.x + 16.0, cpu_card.y + 14.0, "Virtual CPUs", 13.5, theme.text_secondary);
    canvas.draw_text_bold(
        cpu_card.x + 16.0,
        cpu_card.y + 40.0,
        &format!("{} vCPUs", prof.vcpus),
        20.0,
        theme.accent_secondary,
    );
    if button(
        canvas,
        input,
        Rect::new(cpu_card.x + cpu_card.w - 110.0, cpu_card.y + 38.0, 42.0, 34.0),
        "-",
        false,
        theme,
    ) {
        prof.vcpus = prof.vcpus.saturating_sub(1).max(1);
    }
    if button(
        canvas,
        input,
        Rect::new(cpu_card.x + cpu_card.w - 58.0, cpu_card.y + 38.0, 42.0, 34.0),
        "+",
        false,
        theme,
    ) {
        prof.vcpus = (prof.vcpus + 1).min(diag.cpu_cores.max(1) as u32);
    }
    canvas.draw_text(
        cpu_card.x + 16.0,
        cpu_card.y + 84.0,
        &format!("Host has {} logical cores available", diag.cpu_cores),
        11.0,
        theme.text_muted,
    );

    // Engine & Boot media card
    let cfg_card = Rect::new(cx, 270.0, cw, 152.0);
    draw_card(canvas, cfg_card, theme);
    canvas.draw_text_bold(cfg_card.x + 16.0, cfg_card.y + 14.0, "Engine & Boot Media", 14.0, theme.text_primary);

    let eng_label = match prof.engine {
        VmEngine::Auto => "Engine: Auto (WHPX/KVM + QEMU)",
        VmEngine::Qemu => "Engine: QEMU Desktop",
        VmEngine::Native => "Engine: Native MicroVM",
    };
    if button(
        canvas,
        input,
        Rect::new(cfg_card.x + 16.0, cfg_card.y + 44.0, 270.0, 34.0),
        eng_label,
        false,
        theme,
    ) {
        prof.engine = match prof.engine {
            VmEngine::Auto => VmEngine::Qemu,
            VmEngine::Qemu => VmEngine::Native,
            VmEngine::Native => VmEngine::Auto,
        };
    }

    let disp_label = match prof.display {
        DisplayMode::Desktop => "Mode: Graphical Desktop",
        DisplayMode::Headless => "Mode: Headless Serial",
    };
    if button(
        canvas,
        input,
        Rect::new(cfg_card.x + 298.0, cfg_card.y + 44.0, 220.0, 34.0),
        disp_label,
        false,
        theme,
    ) {
        prof.display = match prof.display {
            DisplayMode::Desktop => DisplayMode::Headless,
            DisplayMode::Headless => DisplayMode::Desktop,
        };
    }

    if prof.disk_path.is_none()
        && button(
            canvas,
            input,
            Rect::new(cfg_card.x + 530.0, cfg_card.y + 44.0, 152.0, 34.0),
            "+ Create 20G Disk",
            false,
            theme,
        )
    {
        match create_virtual_disk(diag) {
            Ok(path) => {
                prof.disk_path = Some(path.clone());
                let _ = save_profile(prof);
                logs.push(format!(
                    "Created 20 GB virtual disk at {path}. Launch VM and click 'Install Nox OS'!"
                ));
            }
            Err(e) => logs.push(format!("Disk creation failed: {e}")),
        }
    }

    let media_text = match (&prof.iso_path, &prof.disk_path) {
        (Some(iso), Some(disk)) => format!("ISO: {iso}   |   Disk: {disk}"),
        (Some(iso), None) => format!("ISO Image: {iso} (Live Mode — click '+ Create 20G Disk' to install)"),
        (None, Some(disk)) => format!("Disk Image: {disk}"),
        (None, None) => {
            if let Some(k) = &prof.kernel_path {
                format!("Kernel Image: {k}")
            } else {
                "No boot image detected — place nox-os.iso next to nox-vm".to_string()
            }
        }
    };
    canvas.draw_text_clipped(
        cfg_card.x + 16.0,
        cfg_card.y + 94.0,
        cfg_card.w - 32.0,
        &media_text,
        12.0,
        if prof.has_boot_media() {
            theme.accent
        } else {
            theme.warning
        },
        false,
    );
    canvas.draw_text(
        cfg_card.x + 16.0,
        cfg_card.y + 118.0,
        &format!(
            "Dynamic Resolution: Auto-fits QEMU window/fullscreen   |   SSH: localhost:{} -> :22",
            prof.ssh_port
        ),
        11.5,
        theme.text_muted,
    );

    // Live activity console
    let log_card = Rect::new(cx, 438.0, cw, (h - 456.0).max(110.0));
    draw_card(canvas, log_card, theme);
    canvas.draw_text_bold(log_card.x + 16.0, log_card.y + 12.0, "VM Activity Log", 13.0, theme.text_secondary);
    let max_lines = ((log_card.h - 42.0) / 18.0).max(2.0) as usize;
    let start = logs.len().saturating_sub(max_lines);
    let mut ly = log_card.y + 36.0;
    for line in &logs[start..] {
        canvas.draw_text_clipped(
            log_card.x + 16.0,
            ly,
            log_card.w - 32.0,
            line,
            11.5,
            theme.text_primary,
            false,
        );
        ly += 18.0;
    }
}

fn create_virtual_disk(diag: &HostDiagnostics) -> Result<String, String> {
    let base_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::path::PathBuf::from("."));

    // Try `qemu-img create -f qcow2` first (tiny ~196 KB thin-provisioned file growing up to 20 GB)
    let qemu_img = diag
        .qemu_binary
        .as_ref()
        .and_then(|q| q.parent().map(|d| {
            let name = if cfg!(target_os = "windows") {
                "qemu-img.exe"
            } else {
                "qemu-img"
            };
            d.join(name)
        }))
        .filter(|p| p.exists())
        .unwrap_or_else(|| {
            std::path::PathBuf::from(if cfg!(target_os = "windows") {
                "qemu-img.exe"
            } else {
                "qemu-img"
            })
        });

    let qcow_path = base_dir.join("nox-disk.qcow2");
    if let Ok(st) = Command::new(&qemu_img)
        .args(["create", "-f", "qcow2", &qcow_path.to_string_lossy(), "20G"])
        .status()
    {
        if st.success() && qcow_path.exists() {
            return Ok(qcow_path.display().to_string());
        }
    }

    // Fallback: create sparse 8 GB raw disk image directly in Rust
    let raw_path = base_dir.join("nox-disk.img");
    let f = std::fs::File::create(&raw_path).map_err(|e| format!("create {}: {e}", raw_path.display()))?;
    f.set_len(8 * 1024 * 1024 * 1024)
        .map_err(|e| format!("resize {}: {e}", raw_path.display()))?;
    Ok(raw_path.display().to_string())
}
