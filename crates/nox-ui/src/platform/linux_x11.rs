use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::canvas::Canvas;
use crate::platform::{WindowConfig, WindowEvent, WindowKind};

pub struct NativeWindow {
    conn: RustConnection,
    win_id: Window,
    gc_id: Gcontext,
    depth: u8,
    wm_delete: Atom,
    width: u32,
    height: u32,
    screen_w: u32,
    screen_h: u32,
    visible: bool,
}

impl NativeWindow {
    pub fn create(cfg: WindowConfig) -> Result<Self, String> {
        let (conn, screen_num) =
            RustConnection::connect(None).map_err(|e| format!("X11 connect failed: {e}"))?;
        let screen = &conn.setup().roots[screen_num];
        let screen_w = screen.width_in_pixels as u32;
        let screen_h = screen.height_in_pixels as u32;
        let root = screen.root;
        let depth = screen.root_depth;

        let width = if cfg.kind == WindowKind::DockBottom {
            screen_w
        } else {
            cfg.width
        };
        let height = cfg.height;
        let x = cfg.x.unwrap_or_else(|| {
            if cfg.kind == WindowKind::DockBottom {
                0
            } else {
                ((screen_w.saturating_sub(width)) / 2) as i32
            }
        });
        let y = cfg.y.unwrap_or_else(|| {
            if cfg.kind == WindowKind::DockBottom {
                (screen_h.saturating_sub(height)) as i32
            } else {
                ((screen_h.saturating_sub(height)) / 2) as i32
            }
        });

        let win_id = conn.generate_id().map_err(|e| e.to_string())?;
        let gc_id = conn.generate_id().map_err(|e| e.to_string())?;

        let event_mask = EventMask::EXPOSURE
            | EventMask::STRUCTURE_NOTIFY
            | EventMask::POINTER_MOTION
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::KEY_PRESS;

        let mut win_aux = CreateWindowAux::new()
            .background_pixel(screen.black_pixel)
            .event_mask(event_mask);
        if cfg.kind == WindowKind::PopupBorderless {
            win_aux = win_aux.override_redirect(1);
        }

        conn.create_window(
            depth,
            win_id,
            root,
            x as i16,
            y as i16,
            width as u16,
            height as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &win_aux,
        )
        .map_err(|e| format!("create_window: {e}"))?;

        conn.create_gc(gc_id, win_id, &CreateGCAux::new())
            .map_err(|e| format!("create_gc: {e}"))?;

        // Window title & WM_DELETE_WINDOW protocol
        let wm_protocols = intern(&conn, b"WM_PROTOCOLS")?;
        let wm_delete = intern(&conn, b"WM_DELETE_WINDOW")?;
        let net_wm_name = intern(&conn, b"_NET_WM_NAME")?;
        let utf8_string = intern(&conn, b"UTF8_STRING")?;

        let _ = conn.change_property8(
            PropMode::REPLACE,
            win_id,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            cfg.title.as_bytes(),
        );
        let _ = conn.change_property8(
            PropMode::REPLACE,
            win_id,
            net_wm_name,
            utf8_string,
            cfg.title.as_bytes(),
        );
        let _ = conn.change_property32(
            PropMode::REPLACE,
            win_id,
            wm_protocols,
            AtomEnum::ATOM,
            &[wm_delete],
        );

        if cfg.kind == WindowKind::DockBottom {
            let wm_type = intern(&conn, b"_NET_WM_WINDOW_TYPE")?;
            let wm_type_dock = intern(&conn, b"_NET_WM_WINDOW_TYPE_DOCK")?;
            let wm_state = intern(&conn, b"_NET_WM_STATE")?;
            let state_sticky = intern(&conn, b"_NET_WM_STATE_STICKY")?;
            let state_above = intern(&conn, b"_NET_WM_STATE_ABOVE")?;
            let state_skip_taskbar = intern(&conn, b"_NET_WM_STATE_SKIP_TASKBAR")?;
            let strut_partial = intern(&conn, b"_NET_WM_STRUT_PARTIAL")?;
            let strut = intern(&conn, b"_NET_WM_STRUT")?;

            let _ = conn.change_property32(
                PropMode::REPLACE,
                win_id,
                wm_type,
                AtomEnum::ATOM,
                &[wm_type_dock],
            );
            let _ = conn.change_property32(
                PropMode::REPLACE,
                win_id,
                wm_state,
                AtomEnum::ATOM,
                &[state_sticky, state_above, state_skip_taskbar],
            );
            // Reserve bottom strut across full screen width so Openbox windows don't overlap the taskbar
            let _ = conn.change_property32(
                PropMode::REPLACE,
                win_id,
                strut_partial,
                AtomEnum::CARDINAL,
                &[0, 0, 0, height, 0, 0, 0, 0, 0, 0, 0, screen_w.saturating_sub(1)],
            );
            let _ = conn.change_property32(
                PropMode::REPLACE,
                win_id,
                strut,
                AtomEnum::CARDINAL,
                &[0, 0, 0, height],
            );
            // Set WM_NORMAL_HINTS with USPosition | PPosition | PSize (flags = 1 | 4 | 8 = 13)
            let mut hints = [0u32; 18];
            hints[0] = 1 | 4 | 8;
            hints[1] = x as u32;
            hints[2] = y as u32;
            hints[3] = width;
            hints[4] = height;
            let _ = conn.change_property32(
                PropMode::REPLACE,
                win_id,
                AtomEnum::WM_NORMAL_HINTS,
                AtomEnum::WM_SIZE_HINTS,
                &hints,
            );
        }

        conn.map_window(win_id).map_err(|e| format!("map_window: {e}"))?;
        if cfg.kind == WindowKind::DockBottom {
            let _ = conn.configure_window(
                win_id,
                &ConfigureWindowAux::new().x(x).y(y).width(width).height(height),
            );
        }
        conn.flush().map_err(|e| format!("flush: {e}"))?;

        Ok(Self {
            conn,
            win_id,
            gc_id,
            depth,
            wm_delete,
            width,
            height,
            screen_w,
            screen_h,
            visible: true,
        })
    }

    pub fn present(&mut self, canvas: &mut Canvas) -> Result<(), String> {
        if !self.visible {
            return Ok(());
        }
        let w = canvas.width();
        let h = canvas.height();
        let bytes = canvas.as_bgra_bytes();
        // Send in horizontal strips so large windows stay well within X11 max_request_length.
        let strip_h = 64u32;
        let row_bytes = (w * 4) as usize;
        let mut y = 0u32;
        while y < h {
            let cur_h = (h - y).min(strip_h);
            let start = (y as usize) * row_bytes;
            let end = ((y + cur_h) as usize) * row_bytes;
            self.conn
                .put_image(
                    ImageFormat::Z_PIXMAP,
                    self.win_id,
                    self.gc_id,
                    w as u16,
                    cur_h as u16,
                    0,
                    y as i16,
                    0,
                    self.depth,
                    &bytes[start..end],
                )
                .map_err(|e| format!("put_image: {e}"))?;
            y += cur_h;
        }
        self.conn.flush().map_err(|e| format!("flush: {e}"))?;
        Ok(())
    }

    pub fn poll_events(&mut self) -> Vec<WindowEvent> {
        let mut out = Vec::new();
        while let Ok(Some(ev)) = self.conn.poll_for_event() {
            match ev {
                Event::Expose(_) => out.push(WindowEvent::Redraw),
                Event::ConfigureNotify(e) => {
                    let nw = e.width as u32;
                    let nh = e.height as u32;
                    if nw != self.width || nh != self.height {
                        self.width = nw;
                        self.height = nh;
                        out.push(WindowEvent::Resize(nw, nh));
                    }
                }
                Event::MotionNotify(e) => {
                    out.push(WindowEvent::MouseMove(e.event_x as i32, e.event_y as i32));
                }
                Event::ButtonPress(e) => {
                    out.push(WindowEvent::MouseDown(
                        e.event_x as i32,
                        e.event_y as i32,
                        e.detail,
                    ));
                }
                Event::ButtonRelease(e) => {
                    out.push(WindowEvent::MouseUp(
                        e.event_x as i32,
                        e.event_y as i32,
                        e.detail,
                    ));
                }
                Event::KeyPress(e) => {
                    // Common X11 evdev keycodes for Escape / Return / Backspace
                    match e.detail {
                        9 => out.push(WindowEvent::Escape),
                        22 => out.push(WindowEvent::Backspace),
                        36 => out.push(WindowEvent::Enter),
                        _ => {}
                    }
                }
                Event::ClientMessage(e) => {
                    if e.data.as_data32()[0] == self.wm_delete {
                        out.push(WindowEvent::CloseRequested);
                    }
                }
                _ => {}
            }
        }
        out
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn screen_size(&self) -> (u32, u32) {
        (self.screen_w, self.screen_h)
    }

    pub fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if visible {
            let _ = self.conn.map_window(self.win_id);
            let _ = self.conn.configure_window(
                self.win_id,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            );
        } else {
            let _ = self.conn.unmap_window(self.win_id);
        }
        let _ = self.conn.flush();
    }

    pub fn move_resize(&mut self, x: i32, y: i32, w: u32, h: u32) {
        self.width = w;
        self.height = h;
        let _ = self.conn.configure_window(
            self.win_id,
            &ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .width(w)
                .height(h),
        );
        let _ = self.conn.flush();
    }
}

fn intern(conn: &RustConnection, name: &[u8]) -> Result<Atom, String> {
    conn.intern_atom(false, name)
        .map_err(|e| format!("intern_atom: {e}"))?
        .reply()
        .map(|r| r.atom)
        .map_err(|e| format!("intern_atom reply: {e}"))
}
