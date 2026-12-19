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
    Resources,
    Services,
    Software,
    Settings,
}

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("nox-center {NOX_VERSION} ({NOX_NAME} Control Center)");
        return;
    }

    let theme = Theme::midnight_mint();
    let mut win = match NativeWindow::create(WindowConfig::normal("Nox Control Center", 920, 600)) {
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
    let mut banner_msg = String::from("Welcome to Nox OS — lightweight Rust platform on Ubuntu 24.04");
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
    banner_msg: &mut String,
) {
    let w = canvas.width() as f32;
    let h = canvas.height() as f32;
    canvas.clear(theme.bg_deep);

    // Sidebar
    let side_w = 210.0;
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
        (Tab::Resources, "Resources"),
        (Tab::Services, "Services (nox-init)"),
        (Tab::Software, "Software Store"),
        (Tab::Settings, "System & Power"),
    ];
    let mut ty = 78.0;
    for (t, label) in tabs {
        if nav_item(canvas, input, Rect::new(12.0, ty, side_w - 24.0, 38.0), label, *tab == t, theme) {
            *tab = t;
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
                "Ultra-lightweight Rust desktop platform built on Ubuntu 24.04 LTS Server",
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
            let btn_w = (cw - 30.0) / 3.0;
            if button(
                canvas,
                input,
                Rect::new(cx, 306.0, btn_w, 42.0),
                "Open Nox Terminal",
                true,
                theme,
            ) {
                launch_detached("if command -v cosmic-term >/dev/null 2>&1; then cosmic-term; else lxterminal -e /usr/local/bin/nox-sh --login; fi");
            }
            if button(
                canvas,
                input,
                Rect::new(cx + btn_w + 15.0, 306.0, btn_w, 42.0),
                "Open File Manager",
                false,
                theme,
            ) {
                launch_detached("if command -v cosmic-files >/dev/null 2>&1; then cosmic-files; else pcmanfm; fi");
            }
            if button(
                canvas,
                input,
                Rect::new(cx + (btn_w + 15.0) * 2.0, 306.0, btn_w, 42.0),
                "Launch TUI Monitor",
                false,
                theme,
            ) {
                launch_detached("if command -v cosmic-term >/dev/null 2>&1; then cosmic-term -e /usr/local/bin/nox-dash; else lxterminal -e /usr/local/bin/nox-dash; fi");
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
            let card = Rect::new(cx, 66.0, cw, 160.0);
            draw_card(canvas, card, theme);
            canvas.draw_text_bold(card.x + 18.0, card.y + 18.0, "Desktop Environment", 14.5, theme.text_primary);
            let de_desc = if std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland") {
                "Nox COSMIC (Modified Rust COSMIC Wayland Desktop) • Theme: Midnight Mint"
            } else {
                "Nox Desktop Fallback (Xorg + Openbox + Rust nox-panel) • Theme: Midnight Mint"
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
                "Regenerate Wallpaper",
                false,
                theme,
            ) {
                launch_detached("/usr/local/bin/nox-wallpaper");
                *banner_msg = "Refreshed Nox OS desktop wallpaper".into();
            }

            let pcard = Rect::new(cx, 246.0, cw, 110.0);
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
