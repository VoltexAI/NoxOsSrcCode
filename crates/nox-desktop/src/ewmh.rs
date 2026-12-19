#[derive(Debug, Clone)]
pub struct ClientWindow {
    pub id: u32,
    pub title: String,
    pub active: bool,
}

#[cfg(target_os = "linux")]
pub struct EwmhClient {
    conn: x11rb::rust_connection::RustConnection,
    root: u32,
    atom_client_list: u32,
    atom_active_window: u32,
    atom_net_wm_name: u32,
    atom_wm_type: u32,
    atom_wm_type_dock: u32,
}

#[cfg(target_os = "linux")]
impl EwmhClient {
    pub fn connect() -> Result<Self, String> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt;
        use x11rb::rust_connection::RustConnection;

        let (conn, screen_num) =
            RustConnection::connect(None).map_err(|e| format!("ewmh X11 connect: {e}"))?;
        let root = conn.setup().roots[screen_num].root;

        let intern = |name: &[u8]| -> Result<u32, String> {
            conn.intern_atom(false, name)
                .map_err(|e| e.to_string())?
                .reply()
                .map(|r| r.atom)
                .map_err(|e| e.to_string())
        };

        Ok(Self {
            atom_client_list: intern(b"_NET_CLIENT_LIST")?,
            atom_active_window: intern(b"_NET_ACTIVE_WINDOW")?,
            atom_net_wm_name: intern(b"_NET_WM_NAME")?,
            atom_wm_type: intern(b"_NET_WM_WINDOW_TYPE")?,
            atom_wm_type_dock: intern(b"_NET_WM_WINDOW_TYPE_DOCK")?,
            conn,
            root,
        })
    }

    pub fn list_windows(&self) -> Vec<ClientWindow> {
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

        let active_id = self
            .conn
            .get_property(false, self.root, self.atom_active_window, AtomEnum::WINDOW, 0, 1)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32()?.next())
            .unwrap_or(0);

        let Ok(cookie) = self.conn.get_property(
            false,
            self.root,
            self.atom_client_list,
            AtomEnum::WINDOW,
            0,
            64,
        ) else {
            return Vec::new();
        };
        let Ok(reply) = cookie.reply() else {
            return Vec::new();
        };
        let Some(ids) = reply.value32() else {
            return Vec::new();
        };

        let mut out = Vec::new();
        for wid in ids {
            if self.is_dock(wid) {
                continue;
            }
            let title = self.window_title(wid).unwrap_or_else(|| format!("Window {wid}"));
            if title == "Nox Panel" || title == "Nox Menu" || title == "pcmanfm" {
                continue;
            }
            out.push(ClientWindow {
                id: wid,
                title,
                active: wid == active_id,
            });
        }
        out
    }

    fn is_dock(&self, wid: u32) -> bool {
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
        if let Ok(c) = self
            .conn
            .get_property(false, wid, self.atom_wm_type, AtomEnum::ATOM, 0, 4)
        {
            if let Ok(r) = c.reply() {
                if let Some(mut vals) = r.value32() {
                    return vals.any(|a| a == self.atom_wm_type_dock);
                }
            }
        }
        false
    }

    fn window_title(&self, wid: u32) -> Option<String> {
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
        if let Ok(c) = self.conn.get_property(
            false,
            wid,
            self.atom_net_wm_name,
            AtomEnum::ANY,
            0,
            128,
        ) {
            if let Ok(r) = c.reply() {
                if !r.value.is_empty() {
                    return Some(String::from_utf8_lossy(&r.value).trim().to_string());
                }
            }
        }
        if let Ok(c) = self.conn.get_property(
            false,
            wid,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            0,
            128,
        ) {
            if let Ok(r) = c.reply() {
                if !r.value.is_empty() {
                    return Some(String::from_utf8_lossy(&r.value).trim().to_string());
                }
            }
        }
        None
    }

    pub fn focus_window(&self, wid: u32) {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{
            ClientMessageData, ClientMessageEvent, ConnectionExt, EventMask,
            CLIENT_MESSAGE_EVENT,
        };
        let event = ClientMessageEvent {
            response_type: CLIENT_MESSAGE_EVENT,
            format: 32,
            sequence: 0,
            window: wid,
            type_: self.atom_active_window,
            data: ClientMessageData::from([2u32, 0, 0, 0, 0]),
        };
        let _ = self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        );
        let _ = self.conn.flush();
    }
}

#[cfg(not(target_os = "linux"))]
pub struct EwmhClient;

#[cfg(not(target_os = "linux"))]
impl EwmhClient {
    pub fn connect() -> Result<Self, String> {
        Err("EWMH is Linux X11 only".into())
    }
    pub fn list_windows(&self) -> Vec<ClientWindow> {
        Vec::new()
    }
    pub fn focus_window(&self, _wid: u32) {}
}
