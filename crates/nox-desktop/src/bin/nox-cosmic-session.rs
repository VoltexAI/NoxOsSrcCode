//! Lightweight Rust session supervisor for Modified COSMIC Desktop (Nox COSMIC) under `nox-init`.
//! Speaks the native `cosmic-comp-ipc` Unix socketpair protocol directly (no `systemd --user` needed).

#[cfg(target_os = "linux")]
fn main() {
    use serde::Deserialize;
    use std::collections::HashMap;
    use std::env;
    use std::fs;
    use std::io::Read;
    use std::os::unix::io::IntoRawFd;
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "snake_case", tag = "message")]
    enum CompMessage {
        SetEnv { variables: HashMap<String, String> },
    }

    if env::args().any(|a| a == "--version") {
        println!("nox-cosmic-session {} (Nox OS Modified COSMIC Supervisor)", nox_core::NOX_VERSION);
        return;
    }

    if !Path::new("/usr/bin/cosmic-comp").exists() {
        eprintln!("[nox-cosmic-session] /usr/bin/cosmic-comp not installed; exiting for fallback.");
        std::process::exit(10);
    }

    // Wait briefly for seatd socket started by nox-init (03-seatd.toml)
    let seatd_sock = env::var("SEATD_SOCK").unwrap_or_else(|_| "/run/seatd.sock".to_string());
    let wait_start = Instant::now();
    while !Path::new(&seatd_sock).exists() && wait_start.elapsed() < Duration::from_secs(6) {
        std::thread::sleep(Duration::from_millis(100));
    }

    // Core Wayland & Modified COSMIC environment
    let home = env::var("HOME").unwrap_or_else(|_| "/home/nox".to_string());
    let runtime_dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/1000".to_string());
    let _ = fs::create_dir_all(&runtime_dir);

    env::set_var("XDG_RUNTIME_DIR", &runtime_dir);
    env::set_var("XDG_CURRENT_DESKTOP", "COSMIC");
    env::set_var("XDG_SESSION_DESKTOP", "COSMIC");
    env::set_var("XDG_SESSION_TYPE", "wayland");
    env::set_var("LIBSEAT_BACKEND", "seatd");
    env::set_var("SEATD_SOCK", &seatd_sock);
    env::set_var("COSMIC_DATA_CONTROL_ENABLED", "1");
    env::set_var("QT_QPA_PLATFORM", "wayland");
    env::set_var("MOZ_ENABLE_WAYLAND", "1");
    env::set_var("GTK_THEME", "Adwaita:dark");
    env::set_var("SHELL", "/usr/local/bin/nox-sh");

    // Seed user's Modified Nox COSMIC config directory from /etc/skel/.config/cosmic on first boot
    let user_cosmic_cfg = Path::new(&home).join(".config/cosmic");
    let skel_cosmic_cfg = Path::new("/etc/skel/.config/cosmic");
    if !user_cosmic_cfg.exists() && skel_cosmic_cfg.exists() {
        let _ = copy_dir_recursive(skel_cosmic_cfg, &user_cosmic_cfg);
    }

    // Detect virtual/software GPU so cosmic-comp + iced apps render fast and reliably inside VMs
    let is_vm_gpu = detect_virtual_gpu();
    if is_vm_gpu {
        println!("[nox-cosmic-session] Virtual GPU detected -> enabling software-friendly EGL/tiny-skia acceleration");
        env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
        env::set_var("GALLIUM_DRIVER", "llvmpipe");
        env::set_var("WLR_RENDERER_ALLOW_SOFTWARE", "1");
        env::set_var("ICED_BACKEND", "tiny-skia");
        env::set_var("WGPU_POWER_PREF", "low");
        // Ensure cursor shows cleanly on software/virtio KMS displays
        env::set_var("WLR_NO_HARDWARE_CURSORS", "1");
        env::set_var("COSMIC_DISABLE_DIRECT_SCANOUT", "1");
    }

    // Create cosmic-comp-ipc socket pair (exact protocol from pop-os/cosmic-comp)
    let (mut session_sock, comp_sock) = match UnixStream::pair() {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("[nox-cosmic-session] UnixStream::pair failed: {e}");
            std::process::exit(11);
        }
    };
    let comp_fd = comp_sock.into_raw_fd();
    unsafe {
        let flags = libc::fcntl(comp_fd, libc::F_GETFD);
        if flags >= 0 {
            libc::fcntl(comp_fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC);
        }
    }

    println!("[nox-cosmic-session] Launching cosmic-comp (COSMIC_SESSION_SOCK={comp_fd})...");
    let mut comp_child = match Command::new("/usr/bin/cosmic-comp")
        .env("COSMIC_SESSION_SOCK", comp_fd.to_string())
        .stdin(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[nox-cosmic-session] failed to spawn cosmic-comp: {e}");
            unsafe { libc::close(comp_fd) };
            std::process::exit(12);
        }
    };
    // Close our copy of the child socket end so EOF is detected cleanly if cosmic-comp exits
    unsafe { libc::close(comp_fd) };

    // Read length-prefixed SetEnv IPC frame from cosmic-comp (with generous timeout for software TCG VMs)
    let _ = session_sock.set_read_timeout(Some(Duration::from_secs(40)));
    let mut len_buf = [0u8; 2];
    let comp_env = match session_sock.read_exact(&mut len_buf) {
        Ok(()) => {
            let msg_len = u16::from_ne_bytes(len_buf) as usize;
            let mut payload = vec![0u8; msg_len];
            match session_sock.read_exact(&mut payload) {
                Ok(()) => match serde_json::from_slice::<CompMessage>(&payload) {
                    Ok(CompMessage::SetEnv { variables }) => variables,
                    Err(e) => {
                        eprintln!("[nox-cosmic-session] decode cosmic-comp IPC failed: {e}");
                        HashMap::new()
                    }
                },
                Err(e) => {
                    eprintln!("[nox-cosmic-session] read cosmic-comp IPC payload failed: {e}");
                    HashMap::new()
                }
            }
        }
        Err(e) => {
            eprintln!("[nox-cosmic-session] cosmic-comp did not send SetEnv ({e})");
            if let Ok(Some(st)) = comp_child.try_wait() {
                eprintln!("[nox-cosmic-session] cosmic-comp exited early with {st}");
                std::process::exit(13);
            }
            // Fallback: probe $XDG_RUNTIME_DIR/wayland-* directly
            let mut m = HashMap::new();
            for cand in ["wayland-1", "wayland-0"] {
                if Path::new(&runtime_dir).join(cand).exists() {
                    m.insert("WAYLAND_DISPLAY".to_string(), cand.to_string());
                    break;
                }
            }
            m
        }
    };

    if !comp_env.contains_key("WAYLAND_DISPLAY") {
        eprintln!("[nox-cosmic-session] WAYLAND_DISPLAY missing after cosmic-comp startup");
        let _ = comp_child.kill();
        let _ = comp_child.wait();
        std::process::exit(14);
    }

    for (k, v) in &comp_env {
        println!("[nox-cosmic-session] cosmic-comp env: {k}={v}");
        env::set_var(k, v);
    }

    // Ensure Wayland clients & XWayland apps can reach our display
    let daemon_specs: Vec<(&str, Vec<&str>, bool)> = vec![
        ("/usr/bin/cosmic-bg", vec![], true),
        ("/usr/bin/cosmic-panel", vec![], true),
        ("/usr/bin/cosmic-notifications", vec![], true),
        ("/usr/bin/cosmic-osd", vec![], true),
    ];

    struct ManagedDaemon {
        bin: String,
        args: Vec<String>,
        restart: bool,
        child: Option<Child>,
    }

    let mut daemons: Vec<ManagedDaemon> = Vec::new();
    for (bin, args, restart) in daemon_specs {
        if !Path::new(bin).exists() {
            continue;
        }
        let child = spawn_daemon(bin, &args);
        daemons.push(ManagedDaemon {
            bin: bin.to_string(),
            args: args.into_iter().map(|s| s.to_string()).collect(),
            restart,
            child,
        });
        std::thread::sleep(Duration::from_millis(200));
    }

    // Optional SPICE guest agent when running under virt-manager / GNOME Boxes / UTM SPICE display
    if Path::new("/dev/virtio-ports/com.redhat.spice.0").exists()
        && Path::new("/usr/bin/spice-vdagent").exists()
    {
        let child = spawn_daemon("/usr/bin/spice-vdagent", &["-x"]);
        daemons.push(ManagedDaemon {
            bin: "/usr/bin/spice-vdagent".into(),
            args: vec!["-x".into()],
            restart: false,
            child,
        });
    }

    // Dynamic screen resolution & VM window auto-resize watcher (bare-metal EDID + QEMU/VirtualBox/VMware)
    let display_stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let display_stop_thread = std::sync::Arc::clone(&display_stop);
    let runtime_dir_watcher = runtime_dir.clone();
    let _display_watcher = std::thread::spawn(move || {
        use std::sync::atomic::Ordering;
        // Let cosmic-comp finish enumerating outputs before applying initial preferred mode
        std::thread::sleep(Duration::from_millis(900));
        let mut last_applied: HashMap<String, (u32, u32)> = HashMap::new();
        let manual_sentinel = Path::new(&runtime_dir_watcher).join("nox-display-manual");

        while !display_stop_thread.load(Ordering::Relaxed) {
            if Path::new("/usr/bin/cosmic-randr").exists() {
                let connected = read_connected_drm_preferred_modes();
                for (conn, (w, h)) in connected {
                    let pref_str = format!("{w}x{h}");
                    // Respect manual mode picked in Control Center until hardware/VM preferred mode changes
                    if let Ok(saved_pref) = fs::read_to_string(&manual_sentinel) {
                        if saved_pref.trim() == pref_str {
                            last_applied.insert(conn, (w, h));
                            continue;
                        } else {
                            // VM window resized or monitor changed -> resume automatic fitting!
                            let _ = fs::remove_file(&manual_sentinel);
                        }
                    }

                    if last_applied.get(&conn) != Some(&(w, h)) {
                        let was_already_set = last_applied.contains_key(&conn);
                        let target_output = resolve_cosmic_output(&conn).unwrap_or_else(|| conn.clone());
                        match Command::new("/usr/bin/cosmic-randr")
                            .args(["mode", &target_output, &w.to_string(), &h.to_string()])
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::piped())
                            .output()
                        {
                            Ok(out) if out.status.success() => {
                                println!("[nox-cosmic-session] Auto-fit display {target_output} -> {w}x{h}");
                                last_applied.insert(conn, (w, h));
                                if was_already_set {
                                    // Refresh layer-shell wallpaper & taskbar so they immediately span full new width/height
                                    let _ = Command::new("pkill").args(["-x", "cosmic-bg"]).status();
                                    let _ = Command::new("pkill").args(["-x", "cosmic-panel"]).status();
                                }
                            }
                            Ok(_) => {
                                // Output might not be registered yet; retry on next tick
                            }
                            Err(_) => {}
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });

    // Launch Nox Control Center on first session boot if XWayland DISPLAY is available
    let welcomed = Path::new(&home).join(".nox-welcomed");
    if !welcomed.exists()
        && env::var("DISPLAY").is_ok()
        && Path::new("/usr/local/bin/nox-center").exists()
    {
        let _ = fs::write(&welcomed, b"1\n");
        std::thread::sleep(Duration::from_millis(1200));
        let _ = Command::new("/usr/local/bin/nox-center")
            .stdin(Stdio::null())
            .spawn();
    }

    println!("[nox-cosmic-session] Nox COSMIC Desktop session active!");

    // Supervise cosmic-comp and COSMIC daemons
    loop {
        match comp_child.try_wait() {
            Ok(Some(status)) => {
                println!("[nox-cosmic-session] cosmic-comp exited ({status}); ending session.");
                break;
            }
            Ok(None) => {}
            Err(_) => break,
        }

        for d in &mut daemons {
            if let Some(ch) = d.child.as_mut() {
                if let Ok(Some(st)) = ch.try_wait() {
                    eprintln!("[nox-cosmic-session] {} exited ({st})", d.bin);
                    d.child = None;
                    if d.restart {
                        let refs: Vec<&str> = d.args.iter().map(|s| s.as_str()).collect();
                        d.child = spawn_daemon(&d.bin, &refs);
                    }
                }
            }
        }

        std::thread::sleep(Duration::from_millis(400));
    }

    display_stop.store(true, std::sync::atomic::Ordering::Relaxed);

    for d in &mut daemons {
        if let Some(mut ch) = d.child.take() {
            let _ = ch.kill();
            let _ = ch.wait();
        }
    }
    let _ = comp_child.kill();
    let _ = comp_child.wait();

    fn read_connected_drm_preferred_modes() -> Vec<(String, (u32, u32))> {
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
            let modes = fs::read_to_string(entry.path().join("modes")).unwrap_or_default();
            if let Some(first) = modes.lines().find(|l| l.contains('x')) {
                if let Some((ws, hs)) = first.trim().split_once('x') {
                    if let (Ok(w), Ok(h)) = (ws.parse::<u32>(), hs.parse::<u32>()) {
                        if w >= 640 && h >= 480 {
                            let conn = name
                                .split_once('-')
                                .map(|(_, c)| c.to_string())
                                .unwrap_or(name);
                            results.push((conn, (w, h)));
                        }
                    }
                }
            }
        }
        results
    }

    fn resolve_cosmic_output(drm_conn: &str) -> Option<String> {
        let out = Command::new("/usr/bin/cosmic-randr")
            .arg("list")
            .stdin(Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let raw = String::from_utf8_lossy(&out.stdout);
        let txt = strip_ansi(&raw);
        let mut outputs: Vec<String> = Vec::new();
        for line in txt.lines() {
            let trimmed = line.trim();
            if !line.starts_with(' ') && !line.starts_with('\t') && !trimmed.is_empty() {
                if let Some(name) = trimmed.split_whitespace().next() {
                    let clean = name.trim_end_matches(':').to_string();
                    if !clean.is_empty() && !clean.eq_ignore_ascii_case("modes") {
                        outputs.push(clean);
                    }
                }
            }
        }
        if let Some(exact) = outputs.iter().find(|o| o.eq_ignore_ascii_case(drm_conn)) {
            return Some(exact.clone());
        }
        if outputs.len() == 1 {
            return outputs.into_iter().next();
        }
        None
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

    fn spawn_daemon(bin: &str, args: &[&str]) -> Option<Child> {
        match Command::new(bin).args(args).stdin(Stdio::null()).spawn() {
            Ok(c) => {
                println!("[nox-cosmic-session] Started {bin} (pid {})", c.id());
                Some(c)
            }
            Err(e) => {
                eprintln!("[nox-cosmic-session] Failed to start {bin}: {e}");
                None
            }
        }
    }

    fn detect_virtual_gpu() -> bool {
        if let Ok(entries) = fs::read_dir("/sys/class/drm") {
            for e in entries.flatten() {
                let uevent = e.path().join("device/uevent");
                if let Ok(txt) = fs::read_to_string(uevent) {
                    let low = txt.to_lowercase();
                    if low.contains("virtio")
                        || low.contains("bochs")
                        || low.contains("qxl")
                        || low.contains("vmwgfx")
                        || low.contains("vboxvideo")
                        || low.contains("cirrus")
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let ty = entry.file_type()?;
            let to = dst.join(entry.file_name());
            if ty.is_dir() {
                copy_dir_recursive(&entry.path(), &to)?;
            } else {
                fs::copy(entry.path(), to)?;
            }
        }
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("nox-cosmic-session is a Linux Wayland session supervisor.");
}
