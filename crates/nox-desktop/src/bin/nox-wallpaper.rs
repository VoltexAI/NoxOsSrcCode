use std::path::PathBuf;

use nox_ui::{Canvas, Color, Rect};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut width = 1280u32;
    let mut height = 720u32;
    let mut output_path: Option<PathBuf> = None;
    let mut set_x11 = true;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--width" if i + 1 < args.len() => {
                width = args[i + 1].parse().unwrap_or(1280);
                i += 2;
            }
            "--height" if i + 1 < args.len() => {
                height = args[i + 1].parse().unwrap_or(720);
                i += 2;
            }
            "--output" if i + 1 < args.len() => {
                output_path = Some(PathBuf::from(&args[i + 1]));
                set_x11 = false;
                i += 2;
            }
            _ => i += 1,
        }
    }

    #[cfg(target_os = "linux")]
    if set_x11 {
        if let Ok((sw, sh)) = query_x11_screen_size() {
            width = sw;
            height = sh;
        }
    }

    let mut canvas = render_nox_wallpaper(width, height);

    if let Some(path) = output_path {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = canvas.save_png(&path) {
            eprintln!("nox-wallpaper: {e}");
            std::process::exit(1);
        }
        println!("Saved Nox OS wallpaper to {}", path.display());
        return;
    }

    #[cfg(target_os = "linux")]
    if set_x11 {
        if let Err(e) = set_x11_root_wallpaper(&mut canvas) {
            eprintln!("nox-wallpaper X11 warning: {e}");
        }
    }

    // Save cached PNG for pcmanfm desktop mode after root pixmap is visible
    let cache_png = PathBuf::from("/tmp/nox-wallpaper.png");
    let _ = canvas.save_png(&cache_png);
}

fn render_nox_wallpaper(width: u32, height: u32) -> Canvas {
    let w = width as f32;
    let h = height as f32;
    let mut canvas = Canvas::new(width, height);

    // Rich midnight obsidian-to-deep-indigo backdrop
    canvas.fill_gradient_v(
        Rect::new(0.0, 0.0, w, h),
        Color::rgb(10, 15, 24),
        Color::rgb(19, 28, 46),
    );

    // Subtle atmospheric glows (layered translucent circles)
    let cx = w * 0.5;
    let cy = h * 0.45;
    for (r, alpha) in [
        (h * 0.52, 10u8),
        (h * 0.38, 16u8),
        (h * 0.25, 22u8),
    ] {
        canvas.fill_circle(cx - w * 0.14, cy - h * 0.05, r, Color::rgba(30, 198, 138, alpha));
        canvas.fill_circle(cx + w * 0.18, cy + h * 0.10, r * 0.9, Color::rgba(108, 114, 245, alpha));
    }

    // Minimalist geometric horizon lines
    for step in 0..8 {
        let y = h * 0.62 + step as f32 * (h * 0.045);
        canvas.draw_line(0.0, y, w, y, 1.0, Color::rgba(255, 255, 255, 10));
    }

    // Crisp central Nox OS eclipse emblem
    let emblem_r = (h * 0.095).clamp(44.0, 88.0);
    canvas.fill_circle(cx, cy - 26.0, emblem_r + 14.0, Color::rgba(30, 198, 138, 24));
    canvas.draw_nox_logo(
        cx,
        cy - 26.0,
        emblem_r,
        Color::rgb(30, 198, 138),
        Color::rgb(15, 22, 35),
    );

    let title = "N O X   O S";
    let tw = canvas.measure_text(title, 26.0, true);
    canvas.draw_text_bold(cx - tw * 0.5, cy + emblem_r + 6.0, title, 26.0, Color::rgb(235, 243, 252));

    let sub = "Modified COSMIC Rust Desktop • Ubuntu 24.04 Base";
    let sw = canvas.measure_text(sub, 13.5, false);
    canvas.draw_text(cx - sw * 0.5, cy + emblem_r + 42.0, sub, 13.5, Color::rgb(148, 168, 195));

    canvas
}

#[cfg(target_os = "linux")]
fn query_x11_screen_size() -> Result<(u32, u32), String> {
    use x11rb::connection::Connection;
    use x11rb::rust_connection::RustConnection;
    let (conn, screen_num) = RustConnection::connect(None).map_err(|e| e.to_string())?;
    let screen = &conn.setup().roots[screen_num];
    Ok((screen.width_in_pixels as u32, screen.height_in_pixels as u32))
}

#[cfg(target_os = "linux")]
fn set_x11_root_wallpaper(canvas: &mut Canvas) -> Result<(), String> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::*;
    use x11rb::rust_connection::RustConnection;

    let (conn, screen_num) = RustConnection::connect(None).map_err(|e| e.to_string())?;
    let screen = &conn.setup().roots[screen_num];
    let root = screen.root;
    let depth = screen.root_depth;
    let w = canvas.width();
    let h = canvas.height();

    let pixmap = conn.generate_id().map_err(|e| e.to_string())?;
    let gc = conn.generate_id().map_err(|e| e.to_string())?;
    conn.create_pixmap(depth, pixmap, root, w as u16, h as u16)
        .map_err(|e| e.to_string())?;
    conn.create_gc(gc, pixmap, &CreateGCAux::new())
        .map_err(|e| e.to_string())?;

    let bytes = canvas.as_bgra_bytes();
    let strip_h = 64u32;
    let row_bytes = (w * 4) as usize;
    let mut y = 0u32;
    while y < h {
        let cur_h = (h - y).min(strip_h);
        let start = (y as usize) * row_bytes;
        let end = ((y + cur_h) as usize) * row_bytes;
        conn.put_image(
            ImageFormat::Z_PIXMAP,
            pixmap,
            gc,
            w as u16,
            cur_h as u16,
            0,
            y as i16,
            0,
            depth,
            &bytes[start..end],
        )
        .map_err(|e| e.to_string())?;
        y += cur_h;
    }

    conn.change_window_attributes(root, &ChangeWindowAttributesAux::new().background_pixmap(pixmap))
        .map_err(|e| e.to_string())?;
    conn.clear_area(false, root, 0, 0, w as u16, h as u16)
        .map_err(|e| e.to_string())?;
    // Retain resources after disconnect so the root pixmap persists
    conn.set_close_down_mode(CloseDown::RETAIN_PERMANENT)
        .map_err(|e| e.to_string())?;
    conn.flush().map_err(|e| e.to_string())?;
    Ok(())
}
