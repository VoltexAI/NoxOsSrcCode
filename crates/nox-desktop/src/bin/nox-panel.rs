use std::time::{Duration, Instant};

use chrono::Local;
use nox_core::ipc::{send_request, IpcRequest};
use nox_core::sysinfo::{read_memory_info, CpuTracker};
use nox_core::{format_bytes, NOX_NAME, NOX_VERSION};
use nox_desktop::apps::{discover_apps, launch_detached, DesktopApp};
use nox_desktop::ewmh::{ClientWindow, EwmhClient};
use nox_ui::widgets::{button, nav_item};
use nox_ui::{Canvas, Color, NativeWindow, Rect, Theme, UiInput, WindowConfig, WindowEvent, WindowKind};

const PANEL_HEIGHT: u32 = 44;
const MENU_WIDTH: u32 = 420;
const MENU_HEIGHT: u32 = 460;

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("nox-panel {NOX_VERSION} ({NOX_NAME} Taskbar & Start Menu)");
        return;
    }

    let theme = Theme::midnight_mint();
    let mut panel_win = match NativeWindow::create(WindowConfig {
        title: "Nox Panel".into(),
        width: 1280,
        height: PANEL_HEIGHT,
        x: Some(0),
        y: None,
        kind: WindowKind::DockBottom,
    }) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("nox-panel: {e}");
            std::process::exit(1);
        }
    };

    let (screen_w, screen_h) = panel_win.screen_size();
    let mut menu_win = NativeWindow::create(WindowConfig {
        title: "Nox Menu".into(),
        width: MENU_WIDTH,
        height: MENU_HEIGHT,
        x: Some(8),
        y: Some((screen_h.saturating_sub(PANEL_HEIGHT + MENU_HEIGHT + 8)) as i32),
        kind: WindowKind::PopupBorderless,
    })
    .ok();
    if let Some(mw) = menu_win.as_mut() {
        mw.set_visible(false);
    }

    let mut panel_canvas = Canvas::new(screen_w, PANEL_HEIGHT);
    let mut menu_canvas = Canvas::new(MENU_WIDTH, MENU_HEIGHT);
    let mut panel_input = UiInput::default();
    let mut menu_input = UiInput::default();

    let ewmh = EwmhClient::connect().ok();
    let mut cpu = CpuTracker::new();
    let mut cpu_pct = 0.0f32;
    let mut mem = read_memory_info();
    let mut clients: Vec<ClientWindow> = Vec::new();
    let mut apps: Vec<DesktopApp> = discover_apps();

    let mut menu_open = false;
    let mut active_cat = String::from("All");
    let mut last_poll = Instant::now() - Duration::from_secs(5);
    let mut dirty = true;

    loop {
        panel_input.begin_frame();
        for ev in panel_win.poll_events() {
            match ev {
                WindowEvent::MouseMove(x, y) => {
                    panel_input.mouse_x = x as f32;
                    panel_input.mouse_y = y as f32;
                    dirty = true;
                }
                WindowEvent::MouseDown(x, y, btn) => {
                    panel_input.mouse_x = x as f32;
                    panel_input.mouse_y = y as f32;
                    if btn == 1 {
                        panel_input.mouse_down = true;
                        panel_input.clicked = true;
                    }
                    dirty = true;
                }
                WindowEvent::MouseUp(_, _, _) => {
                    panel_input.mouse_down = false;
                }
                WindowEvent::Redraw => dirty = true,
                WindowEvent::CloseRequested => return,
                _ => {}
            }
        }

        menu_input.begin_frame();
        if let Some(mw) = menu_win.as_mut() {
            for ev in mw.poll_events() {
                match ev {
                    WindowEvent::MouseMove(x, y) => {
                        menu_input.mouse_x = x as f32;
                        menu_input.mouse_y = y as f32;
                        dirty = true;
                    }
                    WindowEvent::MouseDown(x, y, btn) => {
                        menu_input.mouse_x = x as f32;
                        menu_input.mouse_y = y as f32;
                        if btn == 1 {
                            menu_input.clicked = true;
                        }
                        dirty = true;
                    }
                    WindowEvent::Escape => {
                        menu_open = false;
                        mw.set_visible(false);
                        dirty = true;
                    }
                    WindowEvent::Redraw => dirty = true,
                    _ => {}
                }
            }
        }

        if last_poll.elapsed() >= Duration::from_secs(1) {
            cpu_pct = cpu.sample_percent();
            mem = read_memory_info();
            if let Some(e) = &ewmh {
                clients = e.list_windows();
            }
            last_poll = Instant::now();
            dirty = true;
        }

        if dirty {
            let (pw, ph) = panel_win.size();
            panel_canvas.resize(pw, ph);
            draw_panel(
                &mut panel_canvas,
                &panel_input,
                &theme,
                menu_open,
                cpu_pct,
                &mem,
                &clients,
                &mut |action| match action {
                    PanelAction::ToggleMenu => {
                        menu_open = !menu_open;
                        if menu_open {
                            apps = discover_apps();
                        }
                        if let Some(mw) = menu_win.as_mut() {
                            mw.set_visible(menu_open);
                        }
                    }
                    PanelAction::Launch(cmd) => {
                        menu_open = false;
                        if let Some(mw) = menu_win.as_mut() {
                            mw.set_visible(false);
                        }
                        launch_detached(cmd);
                    }
                    PanelAction::FocusWindow(wid) => {
                        if let Some(e) = &ewmh {
                            e.focus_window(wid);
                        }
                    }
                },
            );
            let _ = panel_win.present(&mut panel_canvas);

            if menu_open {
                if let Some(mw) = menu_win.as_mut() {
                    let close_menu = draw_start_menu(
                        &mut menu_canvas,
                        &menu_input,
                        &theme,
                        &apps,
                        &mut active_cat,
                    );
                    let _ = mw.present(&mut menu_canvas);
                    if close_menu {
                        menu_open = false;
                        mw.set_visible(false);
                    }
                }
            }
            dirty = false;
        }

        std::thread::sleep(Duration::from_millis(24));
    }
}

enum PanelAction<'a> {
    ToggleMenu,
    Launch(&'a str),
    FocusWindow(u32),
}

#[allow(clippy::too_many_arguments)]
fn draw_panel(
    canvas: &mut Canvas,
    input: &UiInput,
    theme: &Theme,
    menu_open: bool,
    cpu_pct: f32,
    mem: &nox_core::sysinfo::MemoryInfo,
    clients: &[ClientWindow],
    on_action: &mut dyn FnMut(PanelAction<'_>),
) {
    let w = canvas.width() as f32;
    let h = canvas.height() as f32;
    canvas.clear(theme.bg_panel);
    canvas.draw_line(0.0, 0.5, w, 0.5, 1.0, theme.border);

    // 1. Nox Start Menu button (Mint-style bottom-left)
    let start_rect = Rect::new(8.0, 6.0, 96.0, h - 12.0);
    let start_hover = start_rect.contains(input.mouse_x, input.mouse_y);
    let start_bg = if menu_open {
        theme.accent
    } else if start_hover {
        theme.bg_card_hover
    } else {
        theme.bg_card
    };
    canvas.fill_rounded_rect(start_rect, 8.0, start_bg);
    canvas.draw_nox_logo(
        start_rect.x + 20.0,
        start_rect.y + start_rect.h * 0.5,
        9.0,
        if menu_open { theme.bg_deep } else { theme.accent },
        start_bg,
    );
    canvas.draw_text_bold(
        start_rect.x + 36.0,
        start_rect.y + 8.0,
        "Nox",
        14.0,
        if menu_open {
            theme.bg_deep
        } else {
            theme.text_primary
        },
    );
    if start_hover && input.clicked {
        on_action(PanelAction::ToggleMenu);
    }

    // 2. Pinned quick-launch icons
    let quick: &[(&str, &str)] = &[
        (">_", "lxterminal -e /usr/local/bin/nox-sh --login"),
        ("Files", "pcmanfm"),
        ("Center", "/usr/local/bin/nox-center"),
    ];
    let mut x = start_rect.x + start_rect.w + 10.0;
    for &(label, cmd) in quick {
        let bw = canvas.measure_text(label, 12.5, false) + 20.0;
        let r = Rect::new(x, 7.0, bw, h - 14.0);
        if button(canvas, input, r, label, false, theme) {
            on_action(PanelAction::Launch(cmd));
        }
        x += bw + 6.0;
    }

    canvas.draw_line(x + 4.0, 10.0, x + 4.0, h - 10.0, 1.0, theme.border);
    x += 14.0;

    // 3. Right telemetry + clock area
    let now_str = Local::now().format("%H:%M  %b %d").to_string();
    let clock_w = canvas.measure_text(&now_str, 13.0, true) + 22.0;
    let clock_rect = Rect::new(w - clock_w - 8.0, 7.0, clock_w, h - 14.0);
    canvas.fill_rounded_rect(clock_rect, 8.0, theme.bg_card);
    canvas.draw_text_bold(
        clock_rect.x + 11.0,
        clock_rect.y + 7.5,
        &now_str,
        13.0,
        theme.text_primary,
    );

    let mem_short = format_bytes(mem.used_bytes);
    let stats_text = format!("CPU {:>2.0}%  RAM {}", cpu_pct, mem_short);
    let stats_w = canvas.measure_text(&stats_text, 12.0, false) + 20.0;
    let stats_rect = Rect::new(clock_rect.x - stats_w - 8.0, 7.0, stats_w, h - 14.0);
    let stats_hover = stats_rect.contains(input.mouse_x, input.mouse_y);
    canvas.fill_rounded_rect(
        stats_rect,
        8.0,
        if stats_hover {
            theme.bg_card_hover
        } else {
            theme.bg_card
        },
    );
    canvas.draw_text(
        stats_rect.x + 10.0,
        stats_rect.y + 8.0,
        &stats_text,
        12.0,
        theme.accent,
    );
    if stats_hover && input.clicked {
        on_action(PanelAction::Launch("/usr/local/bin/nox-center"));
    }

    // 4. Center taskbar window list
    let avail_w = (stats_rect.x - x - 12.0).max(0.0);
    if !clients.is_empty() && avail_w > 60.0 {
        let tab_w = (avail_w / clients.len() as f32 - 6.0).clamp(90.0, 185.0);
        for c in clients {
            if x + tab_w > stats_rect.x - 8.0 {
                break;
            }
            let r = Rect::new(x, 7.0, tab_w, h - 14.0);
            let hovered = r.contains(input.mouse_x, input.mouse_y);
            let bg = if c.active {
                theme.bg_card_hover
            } else if hovered {
                theme.bg_card
            } else {
                theme.bg_deep
            };
            canvas.fill_rounded_rect(r, 7.0, bg);
            if c.active {
                canvas.fill_rounded_rect(
                    Rect::new(r.x + 8.0, r.y + r.h - 3.0, r.w - 16.0, 2.5),
                    1.5,
                    theme.accent,
                );
            }
            canvas.draw_text_clipped(
                r.x + 10.0,
                r.y + 8.0,
                r.w - 20.0,
                &c.title,
                12.5,
                if c.active {
                    theme.text_primary
                } else {
                    theme.text_secondary
                },
                c.active,
            );
            if hovered && input.clicked {
                on_action(PanelAction::FocusWindow(c.id));
            }
            x += tab_w + 6.0;
        }
    }
}

fn draw_start_menu(
    canvas: &mut Canvas,
    input: &UiInput,
    theme: &Theme,
    apps: &[DesktopApp],
    active_cat: &mut String,
) -> bool {
    let w = canvas.width() as f32;
    let h = canvas.height() as f32;
    canvas.clear(theme.bg_panel);
    canvas.stroke_rounded_rect(Rect::new(0.5, 0.5, w - 1.0, h - 1.0), 10.0, 1.5, theme.border);

    // Header
    canvas.fill_rect(Rect::new(1.0, 1.0, w - 2.0, 56.0), theme.bg_deep);
    canvas.draw_nox_logo(30.0, 29.0, 14.0, theme.accent, theme.bg_deep);
    canvas.draw_text_bold(54.0, 14.0, "Nox OS Menu", 16.0, theme.text_primary);
    canvas.draw_text(
        54.0,
        34.0,
        "Ubuntu 24.04 Base • Rust Platform",
        11.5,
        theme.text_muted,
    );

    // Left category sidebar
    let cats = ["All", "System", "Accessories", "Internet", "Development"];
    let mut cy = 70.0;
    for cat in cats {
        let r = Rect::new(10.0, cy, 118.0, 34.0);
        if nav_item(canvas, input, r, cat, active_cat == cat, theme) {
            *active_cat = cat.to_string();
        }
        cy += 38.0;
    }

    canvas.draw_line(136.0, 62.0, 136.0, h - 54.0, 1.0, theme.border);

    // Right application list
    let filtered: Vec<&DesktopApp> = apps
        .iter()
        .filter(|a| active_cat == "All" || a.category == *active_cat)
        .take(8)
        .collect();

    let mut ay = 68.0;
    for app in filtered {
        let r = Rect::new(146.0, ay, w - 158.0, 40.0);
        let hovered = r.contains(input.mouse_x, input.mouse_y);
        if hovered {
            canvas.fill_rounded_rect(r, 8.0, theme.bg_card_hover);
        }
        canvas.fill_rounded_rect(
            Rect::new(r.x + 6.0, r.y + 6.0, 28.0, 28.0),
            6.0,
            theme.bg_deep,
        );
        canvas.draw_text_bold(r.x + 11.0, r.y + 13.0, &app.badge, 11.0, theme.accent);
        canvas.draw_text_clipped(
            r.x + 42.0,
            r.y + 6.0,
            r.w - 48.0,
            &app.name,
            13.0,
            theme.text_primary,
            true,
        );
        canvas.draw_text_clipped(
            r.x + 42.0,
            r.y + 22.0,
            r.w - 48.0,
            &app.description,
            10.5,
            theme.text_muted,
            false,
        );
        if hovered && input.clicked {
            launch_detached(&app.exec);
            return true;
        }
        ay += 42.0;
    }

    // Bottom power footer
    canvas.draw_line(8.0, h - 50.0, w - 8.0, h - 50.0, 1.0, theme.border);
    if button(
        canvas,
        input,
        Rect::new(12.0, h - 41.0, 126.0, 32.0),
        "Control Center",
        false,
        theme,
    ) {
        launch_detached("/usr/local/bin/nox-center");
        return true;
    }
    if button(
        canvas,
        input,
        Rect::new(w - 204.0, h - 41.0, 92.0, 32.0),
        "Reboot",
        false,
        theme,
    ) {
        let _ = send_request(&IpcRequest::Reboot);
        return true;
    }
    let shut_rect = Rect::new(w - 104.0, h - 41.0, 92.0, 32.0);
    let shut_hover = shut_rect.contains(input.mouse_x, input.mouse_y);
    canvas.fill_rounded_rect(
        shut_rect,
        8.0,
        if shut_hover {
            Color::rgb(248, 92, 92)
        } else {
            theme.danger
        },
    );
    canvas.draw_text_bold(
        shut_rect.x + 12.0,
        shut_rect.y + 8.5,
        "Power Off",
        12.5,
        Color::rgb(255, 255, 255),
    );
    if shut_hover && input.clicked {
        let _ = send_request(&IpcRequest::Poweroff);
        return true;
    }

    false
}
