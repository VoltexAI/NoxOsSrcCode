use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use nox_core::ipc::{send_request, IpcRequest, IpcResponse};
use nox_core::service::{ServiceState, ServiceStatus};
use nox_core::sysinfo::{CpuTracker, SystemSnapshot};
use nox_core::{format_bytes, format_uptime, NOX_CODENAME, NOX_NAME, NOX_VERSION};
use nox_desktop::apps::launch_detached;
use nox_ui::widgets::{badge, button, draw_card, nav_item};
use nox_ui::{Canvas, Color, NativeWindow, Rect, Theme, UiInput, WindowConfig, WindowEvent};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Overview,
    Display,
    Resources,
    Services,
    Software,
    Settings,
}

#[derive(Clone, Debug)]
struct DisplayState {
    output_name: String,
    current_res: String,
    preferred_res: String,
    scale: String,
    backend: String,
}

impl Default for DisplayState {
    fn default() -> Self {
        Self {
            output_name: "Virtual-1".into(),
            current_res: "Auto".into(),
            preferred_res: "Auto".into(),
            scale: "100%".into(),
            backend: "Wayland / DRM".into(),
        }
    }
}

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("nox-center {NOX_VERSION} ({NOX_NAME} Control Center)");
        return;
    }

    let theme = Theme::nox_crimson();
    let mut win = match NativeWindow::create(WindowConfig::normal("Nox Control Center", 940, 620)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("nox-center: {e}");
            std::process::exit(1);
        }
    };

    let (w, h) = win.size();
    let mut canvas = Canvas::new(w, h);
    let mut input = UiInput::default();

    let mut tab = Tab::Overview;
    let mut cpu = CpuTracker::new();
    let mut cpu_hist: Vec<f32> = vec![0.0; 48];
    let mut snap = SystemSnapshot::collect(0.0);
    let mut services = fetch_services();
    let mut display = probe_display_state();
    let is_live_iso = Path::new("/run/nox-live/iso").exists()
        || Path::new("/usr/share/applications/nox-install.desktop").exists();
    let mut banner_msg = String::from("Nox OS — Obsidian Crimson Rust platform on Ubuntu 24.04 LTS");
    let mut last_refresh = Instant::now();
    let mut dirty = true;

    loop {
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
                WindowEvent::CloseRequested => return,
                _ => {}
            }
        }

        if last_refresh.elapsed() >= Duration::from_secs(1) {
            let pct = cpu.sample_percent();
            cpu_hist.push(pct);
            if cpu_hist.len() > 48 {
                cpu_hist.remove(0);
            }
            snap = SystemSnapshot::collect(pct);
            services = fetch_services();
            if tab == Tab::Display {
                display = probe_display_state();
            }
            last_refresh = Instant::now();
            dirty = true;
        }

        if dirty {
            render_center(
                &mut canvas,
                &input,
                &theme,
                &mut tab,
                &snap,
                &cpu_hist,
                &mut services,
                &mut display,
                is_live_iso,
                &mut banner_msg,
            );
            let _ = win.present(&mut canvas);
            dirty = false;
        }

        std::thread::sleep(Duration::from_millis(24));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_center(
    canvas: &mut Canvas,
    input: &UiInput,
    theme: &Theme,
    tab: &mut Tab,
    snap: &SystemSnapshot,
    cpu_hist: &[f32],
    services: &mut Vec<ServiceStatus>,
    display: &mut DisplayState,
    is_live_iso: bool,
    banner_msg: &mut String,
) {
    let w = canvas.width() as f32;
    let h = canvas.height() as f32;
    canvas.clear(theme.bg_deep);

    // Sidebar
    let side_w = 216.0;
    canvas.fill_rect(Rect::new(0.0, 0.0, side_w, h), theme.bg_panel);
    canvas.draw_line(side_w, 0.0, side_w, h, 1.0, theme.border);

    canvas.draw_nox_logo(34.0, 36.0, 15.0, theme.accent, theme.bg_panel);
    canvas.draw_text_bold(58.0, 20.0, NOX_NAME, 17.0, theme.text_primary);
    canvas.draw_text(
        58.0,
        40.0,
        &format!("v{NOX_VERSION} {NOX_CODENAME}"),
        11.5,
        theme.text_muted,
    );

    let tabs = [
        (Tab::Overview, "Overview"),
        (Tab::Display, "Display & Screen"),
        (Tab::Resources, "Resources"),
        (Tab::Services, "Services (nox-init)"),
        (Tab::Software, "Software Store"),
        (Tab::Settings, "System & Power"),
    ];
    let mut ty = 78.0;
    for (t, label) in tabs {
        if nav_item(canvas, input, Rect::new(12.0, ty, side_w - 24.0, 38.0), label, *tab == t, theme) {
            *tab = t;
            if t == Tab::Display {
                *display = probe_display_state();
            }
        }
        ty += 44.0;
    }

    // Bottom status pill in sidebar
    let pill = Rect::new(12.0, h - 68.0, side_w - 24.0, 54.0);
    draw_card(canvas, pill, theme);
    canvas.draw_text_bold(pill.x + 12.0, pill.y + 10.0, "Memory Footprint", 11.5, theme.text_secondary);
    canvas.draw_text(
        pill.x + 12.0,
        pill.y + 28.0,
        &format!(
            "{} / {}",
            format_bytes(snap.memory.used_bytes),
            format_bytes(snap.memory.total_bytes)
        ),
        12.0,
        theme.accent,
    );

    // Main content area
    let cx = side_w + 24.0;
    let cw = (w - side_w - 48.0).max(200.0);

    match *tab {
        Tab::Overview => {
            canvas.draw_text_bold(cx, 24.0, "Welcome to Nox OS", 22.0, theme.text_primary);
            canvas.draw_text(
                cx,
                52.0,
                "Lightweight Rust desktop platform built on Ubuntu 24.04 LTS Server",
                13.0,
                theme.text_secondary,
            );

            let hero = Rect::new(cx, 84.0, cw, 170.0);
            draw_card(canvas, hero, theme);
            let rows = [
                ("Operating System", snap.os_name.clone()),
                ("Base Distribution", snap.base_distro.clone()),
                ("Linux Kernel", format!("{} ({})", snap.kernel, snap.arch)),
                ("Init System", format!("{} (Custom Rust PID 1)", snap.init_system)),
                (
                    "Core Userland",
                    if snap.rust_coreutils_active {
                        "Rust uutils-coreutils + sudo-rs + nox-sh".into()
                    } else {
                        "Ubuntu + nox-sh Rust Platform".into()
                    },
                ),
                ("Uptime", format_uptime(snap.uptime_secs)),
            ];
            let mut ry = hero.y + 16.0;
            for (k, v) in rows {
                canvas.draw_text_bold(hero.x + 18.0, ry, k, 12.5, theme.text_muted);
                canvas.draw_text_clipped(hero.x + 190.0, ry, hero.w - 208.0, &v, 13.0, theme.text_primary, false);
                ry += 24.0;
            }

            // Quick Actions
            canvas.draw_text_bold(cx, 276.0, "Quick Launch", 15.0, theme.text_primary);
            let cols = if is_live_iso { 4.0 } else { 3.0 };
            let gap = 12.0;
            let btn_w = (cw - gap * (cols - 1.0)) / cols;
            if button(
                canvas,
                input,
                Rect::new(cx, 306.0, btn_w, 42.0),
                if is_live_iso { "Install Nox OS" } else { "Nox Terminal" },
                true,
                theme,
            ) {
                if is_live_iso {
                    launch_detached("if command -v cosmic-term >/dev/null 2>&1; then cosmic-term -e /usr/local/bin/nox-install; else lxterminal -e /usr/local/bin/nox-install; fi");
                    *banner_msg = "Launched Nox OS Disk Installer (BIOS + UEFI)".into();
                } else {
                    launch_detached("if command -v cosmic-term >/dev/null 2>&1; then cosmic-term; else lxterminal -e /usr/local/bin/nox-sh --login; fi");
                }
            }
            if button(
                canvas,
                input,
                Rect::new(cx + (btn_w + gap), 306.0, btn_w, 42.0),
                if is_live_iso { "Nox Terminal" } else { "File Manager" },
                false,
                theme,
            ) {
                if is_live_iso {
                    launch_detached("if command -v cosmic-term >/dev/null 2>&1; then cosmic-term; else lxterminal -e /usr/local/bin/nox-sh --login; fi");
                } else {
                    launch_detached("if command -v cosmic-files >/dev/null 2>&1; then cosmic-files; else pcmanfm; fi");
                }
            }
            if button(
                canvas,
                input,
                Rect::new(cx + (btn_w + gap) * 2.0, 306.0, btn_w, 42.0),
                if is_live_iso { "File Manager" } else { "System Monitor" },
                false,
                theme,
            ) {
                if is_live_iso {
                    launch_detached("if command -v cosmic-files >/dev/null 2>&1; then cosmic-files; else pcmanfm; fi");
                } else {
                    launch_detached("if command -v cosmic-term >/dev/null 2>&1; then cosmic-term -e /usr/local/bin/nox-dash; else lxterminal -e /usr/local/bin/nox-dash; fi");
                }
            }
            if is_live_iso
                && button(
                    canvas,
                    input,
                    Rect::new(cx + (btn_w + gap) * 3.0, 306.0, btn_w, 42.0),
                    "Display Setup",
                    false,
                    theme,
                )
            {
                *tab = Tab::Display;
                *display = probe_display_state();
            }

            // Summary cards
            let half = (cw - 16.0) * 0.5;
            let cpu_card = Rect::new(cx, 372.0, half, 130.0);
            draw_card(canvas, cpu_card, theme);
            canvas.draw_text_bold(cpu_card.x + 16.0, cpu_card.y + 14.0, "CPU Load", 14.0, theme.text_primary);
            canvas.draw_text_bold(
                cpu_card.x + cpu_card.w - 76.0,
                cpu_card.y + 14.0,
                &format!("{:.1}%", snap.cpu_usage_percent),
                15.0,
                theme.accent,
            );
            canvas.draw_sparkline(
                Rect::new(cpu_card.x + 16.0, cpu_card.y + 46.0, cpu_card.w - 32.0, 64.0),
                cpu_hist,
                100.0,
                theme.accent,
            );

            let mem_card = Rect::new(cx + half + 16.0, 372.0, half, 130.0);
            draw_card(canvas, mem_card, theme);
            canvas.draw_text_bold(mem_card.x + 16.0, mem_card.y + 14.0, "Memory Usage", 14.0, theme.text_primary);
            canvas.draw_text_bold(
                mem_card.x + mem_card.w - 76.0,
                mem_card.y + 14.0,
                &format!("{:.0}%", snap.memory.used_percent()),
                15.0,
                theme.accent_secondary,
            );
            canvas.draw_progress_bar(
                Rect::new(mem_card.x + 16.0, mem_card.y + 54.0, mem_card.w - 32.0, 14.0),
                snap.memory.used_percent() / 100.0,
                theme.bg_deep,
                theme.accent_secondary,
                7.0,
            );
            canvas.draw_text(
                mem_card.x + 16.0,
                mem_card.y + 84.0,
                &format!(
                    "{} used of {}",
                    format_bytes(snap.memory.used_bytes),
                    format_bytes(snap.memory.total_bytes)
                ),
                12.5,
                theme.text_secondary,
            );
        }
        Tab::Display => {
            canvas.draw_text_bold(cx, 24.0, "Display & Resolution", 22.0, theme.text_primary);
            canvas.draw_text(
                cx,
                52.0,
                "Automatic screen & VM window resize via DRM/EDID + cosmic-randr",
                12.5,
                theme.text_secondary,
            );

            let info_card = Rect::new(cx, 84.0, cw, 132.0);
            draw_card(canvas, info_card, theme);
            canvas.draw_text_bold(info_card.x + 18.0, info_card.y + 16.0, "Connected Output", 14.0, theme.text_primary);
            canvas.draw_text(
                info_card.x + 18.0,
                info_card.y + 44.0,
                &format!(
                    "Output: {}   |   Active: {}   |   Preferred (EDID): {}   |   Scale: {}",
                    display.output_name, display.current_res, display.preferred_res, display.scale
                ),
                12.5,
                theme.text_secondary,
            );
            canvas.draw_text(
                info_card.x + 18.0,
                info_card.y + 68.0,
                &format!("Graphics Backend: {}  (auto-adjusts on monitor hotplug or VM window resize)", display.backend),
                12.0,
                theme.text_muted,
            );

            if button(
                canvas,
                input,
                Rect::new(info_card.x + 18.0, info_card.y + 92.0, 190.0, 32.0),
                "Auto-Fit Screen Now",
                true,
                theme,
            ) {
                *banner_msg = apply_auto_fit(display);
                *display = probe_display_state();
            }
            if button(
                canvas,
                input,
                Rect::new(info_card.x + 220.0, info_card.y + 92.0, 140.0, 32.0),
                "Refresh Outputs",
                false,
                theme,
            ) {
                *display = probe_display_state();
                *banner_msg = format!("Detected display {} ({})", display.output_name, display.current_res);
            }

            // Resolution presets
            let res_card = Rect::new(cx, 234.0, cw, 152.0);
            draw_card(canvas, res_card, theme);
            canvas.draw_text_bold(res_card.x + 18.0, res_card.y + 16.0, "Resolution Presets", 14.0, theme.text_primary);
            canvas.draw_text(
                res_card.x + 18.0,
                res_card.y + 38.0,
                "Choose a manual mode or drag/maximize your VM window to resize dynamically:",
                12.0,
                theme.text_muted,
            );

            let presets: &[(u32, u32, &str)] = &[
                (1280, 720, "1280 x 720 (HD)"),
                (1366, 768, "1366 x 768 (Laptop)"),
                (1600, 900, "1600 x 900 (HD+)"),
                (1920, 1080, "1920 x 1080 (FHD)"),
                (2560, 1440, "2560 x 1440 (QHD)"),
                (3840, 2160, "3840 x 2160 (4K)"),
            ];
            let p_cols = 3;
            let p_gap = 12.0;
            let p_w = (res_card.w - 36.0 - p_gap * (p_cols as f32 - 1.0)) / p_cols as f32;
            for (idx, &(rw, rh, label)) in presets.iter().enumerate() {
                let col = (idx % p_cols) as f32;
                let row = (idx / p_cols) as f32;
                let rx = res_card.x + 18.0 + col * (p_w + p_gap);
                let ry = res_card.y + 66.0 + row * 40.0;
                let is_cur = display.current_res == format!("{rw}x{rh}");
                if button(canvas, input, Rect::new(rx, ry, p_w, 32.0), label, is_cur, theme) {
                    *banner_msg = apply_resolution(&display.output_name, rw, rh, None);
                    *display = probe_display_state();
                }
            }

            // UI Scaling presets
            let scale_card = Rect::new(cx, 404.0, cw, 112.0);
            draw_card(canvas, scale_card, theme);
            canvas.draw_text_bold(scale_card.x + 18.0, scale_card.y + 16.0, "Display Scaling (HiDPI)", 14.0, theme.text_primary);
            let scales: &[(f32, &str)] = &[
                (1.0, "100% (Native)"),
                (1.25, "125%"),
                (1.5, "150%"),
                (2.0, "200% (HiDPI)"),
            ];
            let s_w = (scale_card.w - 36.0 - 36.0) / 4.0;
            for (idx, &(sf, label)) in scales.iter().enumerate() {
                let sx = scale_card.x + 18.0 + idx as f32 * (s_w + 12.0);
                if button(canvas, input, Rect::new(sx, scale_card.y + 52.0, s_w, 36.0), label, false, theme) {
                    *banner_msg = apply_scale(display, sf);
                    *display = probe_display_state();
                }
            }
        }
        Tab::Resources => {
            canvas.draw_text_bold(cx, 24.0, "System Resources", 22.0, theme.text_primary);
            let graph = Rect::new(cx, 62.0, cw, 135.0);
            draw_card(canvas, graph, theme);
            canvas.draw_text_bold(
                graph.x + 16.0,
                graph.y + 14.0,
                &format!(
                    "CPU: {} ({} cores) — {:.1}%",
                    snap.cpu_model, snap.cpu_cores, snap.cpu_usage_percent
                ),
                13.0,
                theme.text_primary,
            );
            canvas.draw_sparkline(
                Rect::new(graph.x + 16.0, graph.y + 44.0, graph.w - 32.0, 74.0),
                cpu_hist,
                100.0,
                theme.accent,
            );

            let proc_card = Rect::new(cx, 214.0, cw, h - 266.0);
            draw_card(canvas, proc_card, theme);
            canvas.draw_text_bold(proc_card.x + 16.0, proc_card.y + 14.0, "Top Processes by RAM", 14.0, theme.text_primary);
            let mut py = proc_card.y + 44.0;
            for p in snap.processes.iter().take(10) {
                if py + 22.0 > proc_card.y + proc_card.h - 10.0 {
                    break;
                }
                canvas.draw_text(proc_card.x + 16.0, py, &format!("{:>6}", p.pid), 12.0, theme.text_muted);
                canvas.draw_text_clipped(proc_card.x + 84.0, py, 220.0, &p.name, 12.5, theme.text_primary, false);
                canvas.draw_text(proc_card.x + 320.0, py, &p.state, 12.0, theme.text_secondary);
                canvas.draw_text(
                    proc_card.x + proc_card.w - 110.0,
                    py,
                    &format_bytes(p.rss_kb * 1024),
                    12.0,
                    theme.accent,
                );
                py += 24.0;
            }
        }
        Tab::Services => {
            canvas.draw_text_bold(cx, 24.0, "nox-init Services", 22.0, theme.text_primary);
            canvas.draw_text(
                cx,
                52.0,
                "Manage declarative TOML services supervised by Rust PID 1",
                12.5,
                theme.text_secondary,
            );
            let mut sy = 86.0;
            if services.is_empty() {
                let card = Rect::new(cx, sy, cw, 78.0);
                draw_card(canvas, card, theme);
                canvas.draw_text(
                    card.x + 18.0,
                    card.y + 28.0,
                    "nox-init socket (/run/nox-init.sock) is not running on this host.",
                    13.0,
                    theme.warning,
                );
            } else {
                let mut action_to_run: Option<IpcRequest> = None;
                for s in services.iter().take(8) {
                    let row = Rect::new(cx, sy, cw, 50.0);
                    draw_card(canvas, row, theme);
                    canvas.draw_text_bold(row.x + 14.0, row.y + 10.0, &s.name, 13.5, theme.text_primary);
                    canvas.draw_text_clipped(
                        row.x + 14.0,
                        row.y + 28.0,
                        row.w - 280.0,
                        &s.description,
                        11.0,
                        theme.text_muted,
                        false,
                    );
                    let (bg, fg) = match s.state {
                        ServiceState::Running | ServiceState::Completed => {
                            (Color::rgba(34, 197, 94, 48), theme.success)
                        }
                        ServiceState::Failed => (Color::rgba(239, 68, 68, 48), theme.danger),
                        _ => (theme.bg_deep, theme.text_muted),
                    };
                    badge(canvas, row.x + row.w - 255.0, row.y + 14.0, &format!("{:?}", s.state), bg, fg);
                    if button(
                        canvas,
                        input,
                        Rect::new(row.x + row.w - 156.0, row.y + 10.0, 72.0, 30.0),
                        "Restart",
                        false,
                        theme,
                    ) {
                        action_to_run = Some(IpcRequest::RestartService {
                            name: s.name.clone(),
                        });
                    }
                    if button(
                        canvas,
                        input,
                        Rect::new(row.x + row.w - 78.0, row.y + 10.0, 66.0, 30.0),
                        "Stop",
                        false,
                        theme,
                    ) {
                        action_to_run = Some(IpcRequest::StopService {
                            name: s.name.clone(),
                        });
                    }
                    sy += 56.0;
                }
                if let Some(req) = action_to_run {
                    match send_request(&req) {
                        Ok(IpcResponse::Ok { message }) => *banner_msg = message,
                        Ok(IpcResponse::Error { message }) => *banner_msg = format!("Error: {message}"),
                        Err(e) => *banner_msg = e,
                        _ => {}
                    }
                    *services = fetch_services();
                }
            }
        }
        Tab::Software => {
            canvas.draw_text_bold(cx, 24.0, "Nox Software Store", 22.0, theme.text_primary);
            canvas.draw_text(
                cx,
                52.0,
                "One-click lightweight bundles powered by Ubuntu 24.04 apt repositories",
                12.5,
                theme.text_secondary,
            );
            let bundles = [
                ("browser", "Web Browser (Falkon)", "Lightweight fast desktop web browser"),
                ("dev", "Developer Toolkit", "git, gcc, python3, ripgrep, tmux, curl"),
                ("rust-cli", "Rust CLI Suite", "ripgrep, fd-find, bat modern replacements"),
                ("office", "Text & PDF Tools", "mousepad editor & evince document viewer"),
                ("media", "Media Suite", "mpv video/audio player & feh image viewer"),
                ("containers", "Docker Containers", "Full Ubuntu docker.io container runtime"),
            ];
            let mut by = 86.0;
            for (id, title, desc) in bundles {
                let row = Rect::new(cx, by, cw, 62.0);
                draw_card(canvas, row, theme);
                canvas.draw_text_bold(row.x + 16.0, row.y + 12.0, title, 14.0, theme.text_primary);
                canvas.draw_text(row.x + 16.0, row.y + 34.0, desc, 12.0, theme.text_secondary);
                if button(
                    canvas,
                    input,
                    Rect::new(row.x + row.w - 118.0, row.y + 15.0, 102.0, 32.0),
                    "Install",
                    true,
                    theme,
                ) {
                    launch_detached(&format!(
                        "if command -v cosmic-term >/dev/null 2>&1; then cosmic-term -e /usr/local/bin/nox-pkg bundle {id}; else lxterminal -e /usr/local/bin/nox-pkg bundle {id}; fi"
                    ));
                    *banner_msg = format!("Launched installer for bundle '{id}'");
                }
                by += 70.0;
            }
        }
        Tab::Settings => {
            canvas.draw_text_bold(cx, 24.0, "System & Power", 22.0, theme.text_primary);
            let card = Rect::new(cx, 66.0, cw, 162.0);
            draw_card(canvas, card, theme);
            canvas.draw_text_bold(card.x + 18.0, card.y + 18.0, "Desktop Environment", 14.5, theme.text_primary);
            let de_desc = if std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland") {
                "Nox COSMIC (Modified Rust COSMIC Wayland Desktop) • Theme: Obsidian Crimson"
            } else {
                "Nox Desktop Fallback (Xorg + Openbox + Rust nox-panel) • Theme: Obsidian Crimson"
            };
            canvas.draw_text(
                card.x + 18.0,
                card.y + 44.0,
                de_desc,
                12.5,
                theme.text_secondary,
            );
            canvas.draw_text(
                card.x + 18.0,
                card.y + 70.0,
                &format!("Hostname: {}   |   Config: /etc/nox/nox.toml", snap.hostname),
                12.5,
                theme.text_secondary,
            );
            if button(
                canvas,
                input,
                Rect::new(card.x + 18.0, card.y + 106.0, 176.0, 36.0),
                "Refresh Wallpaper",
                false,
                theme,
            ) {
                launch_detached("/usr/local/bin/nox-wallpaper");
                *banner_msg = "Refreshed Nox OS desktop wallpaper".into();
            }
            if is_live_iso
                && button(
                    canvas,
                    input,
                    Rect::new(card.x + 208.0, card.y + 106.0, 196.0, 36.0),
                    "Install Nox OS to Disk",
                    true,
                    theme,
                )
            {
                launch_detached("if command -v cosmic-term >/dev/null 2>&1; then cosmic-term -e /usr/local/bin/nox-install; else lxterminal -e /usr/local/bin/nox-install; fi");
                *banner_msg = "Launched Nox OS Disk Installer (GPT + BIOS & UEFI)".into();
            }

            let pcard = Rect::new(cx, 248.0, cw, 110.0);
            draw_card(canvas, pcard, theme);
            canvas.draw_text_bold(pcard.x + 18.0, pcard.y + 16.0, "Power Controls (via nox-init)", 14.5, theme.text_primary);
            if button(
                canvas,
                input,
                Rect::new(pcard.x + 18.0, pcard.y + 54.0, 140.0, 36.0),
                "Reboot System",
                false,
                theme,
            ) {
                let _ = send_request(&IpcRequest::Reboot);
                *banner_msg = "Sent reboot signal to nox-init".into();
            }
            if button(
                canvas,
                input,
                Rect::new(pcard.x + 174.0, pcard.y + 54.0, 140.0, 36.0),
                "Power Off",
                true,
                theme,
            ) {
                let _ = send_request(&IpcRequest::Poweroff);
                *banner_msg = "Sent poweroff signal to nox-init".into();
            }
        }
    }

    // Bottom status bar
    canvas.draw_text_clipped(cx, h - 28.0, cw, banner_msg, 11.5, theme.text_muted, false);
}

fn fetch_services() -> Vec<ServiceStatus> {
    match send_request(&IpcRequest::ListServices) {
        Ok(IpcResponse::Services { services }) => services,
        _ => Vec::new(),
    }
}

fn probe_display_state() -> DisplayState {
    let mut st = DisplayState::default();
    let is_wayland = std::env::var("WAYLAND_DISPLAY").is_ok()
        || std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland");
    st.backend = if is_wayland {
        "COSMIC Wayland (cosmic-randr)".into()
    } else {
        "X11 / XRandR".into()
    };

    // Read preferred EDID mode from Linux DRM sysfs
    if let Some((conn, pref)) = read_drm_preferred_mode() {
        st.output_name = conn;
        st.preferred_res = pref;
    }

    // Query cosmic-randr list when available on Wayland
    if is_wayland {
        if let Ok(out) = Command::new("cosmic-randr").arg("list").output() {
            if out.status.success() {
                let raw = String::from_utf8_lossy(&out.stdout);
                let txt = strip_ansi(&raw);
                for line in txt.lines() {
                    let trimmed = line.trim();
                    if !line.starts_with(' ') && !line.starts_with('\t') && !trimmed.is_empty() {
                        if let Some(name) = trimmed.split_whitespace().next() {
                            if !name.eq_ignore_ascii_case("modes:") {
                                st.output_name = name.trim_end_matches(':').to_string();
                            }
                        }
                    }
                    if trimmed.contains("(current)") {
                        if let Some(res) = trimmed.split_whitespace().next() {
                            if res.contains('x') {
                                st.current_res = res.to_string();
                            }
                        }
                    }
                    if let Some(rest) = trimmed.strip_prefix("Scale:") {
                        st.scale = rest.trim().to_string();
                    }
                }
            }
        }
    } else if let Ok(out) = Command::new("xrandr").arg("--current").output() {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            for line in txt.lines() {
                if line.contains(" connected") {
                    if let Some(name) = line.split_whitespace().next() {
                        st.output_name = name.to_string();
                    }
                }
                if line.contains('*') {
                    if let Some(res) = line.split_whitespace().next() {
                        st.current_res = res.to_string();
                    }
                }
            }
        }
    }

    if st.current_res == "Auto" && st.preferred_res != "Auto" {
        st.current_res = st.preferred_res.clone();
    }
    st
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for ch in chars.by_ref() {
                if ch.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn read_drm_modes() -> Vec<(String, Vec<(u32, u32)>)> {
    let mut results = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return results;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || !name.contains('-') || name.contains("Writeback") {
            continue;
        }
        let status = fs::read_to_string(entry.path().join("status")).unwrap_or_default();
        if status.trim() != "connected" {
            continue;
        }
        let modes_raw = fs::read_to_string(entry.path().join("modes")).unwrap_or_default();
        let modes: Vec<(u32, u32)> = modes_raw.lines().filter_map(parse_wh).collect();
        if !modes.is_empty() {
            let conn = name
                .split_once('-')
                .map(|(_, c)| c.to_string())
                .unwrap_or(name);
            results.push((conn, modes));
        }
    }
    results
}

fn read_drm_preferred_mode() -> Option<(String, String)> {
    let all = read_drm_modes();
    let (conn, modes) = all.into_iter().next()?;
    let (w, h) = modes.into_iter().next()?;
    Some((conn, format!("{w}x{h}")))
}

fn find_nearest_drm_mode(target_w: u32, target_h: u32) -> Option<(u32, u32)> {
    let all = read_drm_modes();
    let (_, modes) = all.into_iter().next()?;
    modes
        .into_iter()
        .min_by_key(|&(w, h)| w.abs_diff(target_w) + h.abs_diff(target_h))
        .filter(|&(w, h)| w.abs_diff(target_w) <= 64 && h.abs_diff(target_h) <= 64)
}

fn apply_auto_fit(display: &DisplayState) -> String {
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        let _ = fs::remove_file(Path::new(&rt).join("nox-display-manual"));
    }
    if let Some((conn, pref)) = read_drm_preferred_mode() {
        if let Some((w, h)) = parse_wh(&pref) {
            let target = if display.output_name.is_empty() {
                conn
            } else {
                display.output_name.clone()
            };
            return apply_resolution(&target, w, h, None);
        }
    }
    let _ = Command::new("xrandr").arg("--auto").status();
    "Auto-fit display mode applied".into()
}

fn apply_scale(display: &DisplayState, scale: f32) -> String {
    let (w, h) = parse_wh(&display.current_res)
        .or_else(|| parse_wh(&display.preferred_res))
        .unwrap_or((1280, 720));
    apply_resolution(&display.output_name, w, h, Some(scale))
}

fn apply_resolution(output: &str, w: u32, h: u32, scale: Option<f32>) -> String {
    // Record manual mode alongside current DRM preferred mode so dynamic window resizes
    // still take over automatically whenever the host VM window changes size later.
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        let pref = read_drm_preferred_mode()
            .map(|(_, m)| m)
            .unwrap_or_default();
        let _ = fs::write(
            Path::new(&rt).join("nox-display-manual"),
            format!("{pref}\n"),
        );
    }

    if std::env::var("WAYLAND_DISPLAY").is_ok() {
        let run_cosmic_randr = |rw: u32, rh: u32| {
            let mut cmd = Command::new("cosmic-randr");
            cmd.args(["mode", output, &rw.to_string(), &rh.to_string()]);
            if let Some(sc) = scale {
                cmd.args(["--scale", &format!("{sc:.2}")]);
            }
            cmd.output()
        };

        match run_cosmic_randr(w, h) {
            Ok(out) if out.status.success() => {
                let _ = Command::new("pkill").args(["-x", "cosmic-bg"]).status();
                let _ = Command::new("pkill").args(["-x", "cosmic-panel"]).status();
                if let Some(sc) = scale {
                    format!("Applied {w}x{h} @ {:.0}% on {output}", sc * 100.0)
                } else {
                    format!("Applied {w}x{h} on {output}")
                }
            }
            Ok(out) => {
                // If exact preset isn't in EDID (e.g. 1366x768 vs 1360x768 on QEMU), try nearest DRM mode
                if let Some((nw, nh)) = find_nearest_drm_mode(w, h) {
                    if (nw, nh) != (w, h) {
                        if let Ok(out2) = run_cosmic_randr(nw, nh) {
                            if out2.status.success() {
                                let _ = Command::new("pkill").args(["-x", "cosmic-bg"]).status();
                                let _ = Command::new("pkill").args(["-x", "cosmic-panel"]).status();
                                return format!("Applied nearest mode {nw}x{nh} on {output}");
                            }
                        }
                    }
                }
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                if err.is_empty() {
                    format!("Mode {w}x{h} unsupported on {output}")
                } else {
                    format!("cosmic-randr: {err}")
                }
            }
            Err(e) => format!("cosmic-randr unavailable: {e}"),
        }
    } else {
        let mode = format!("{w}x{h}");
        match Command::new("xrandr")
            .args(["--output", output, "--mode", &mode])
            .status()
        {
            Ok(st) if st.success() => format!("Applied {mode} on {output}"),
            _ => format!("Mode {mode} unavailable on {output}"),
        }
    }
}

fn parse_wh(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.trim().split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}
