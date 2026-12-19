mod control;
mod mount;
mod supervisor;

#[cfg(unix)]
fn main() {
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use nox_core::config::NoxConfig;
    use nox_core::ipc::{IpcRequest, IpcResponse};
    use nox_core::service::load_services_from_dir;
    use nox_core::{NOX_CODENAME, NOX_NAME, NOX_SERVICES_DIR, NOX_SOCKET_PATH, NOX_VERSION};

    static SHUTDOWN_ACTION: AtomicUsize = AtomicUsize::new(0);
    // 0 = running, 1 = poweroff, 2 = reboot

    extern "C" fn handle_poweroff(_: libc::c_int) {
        SHUTDOWN_ACTION.store(1, Ordering::SeqCst);
    }
    extern "C" fn handle_reboot(_: libc::c_int) {
        SHUTDOWN_ACTION.store(2, Ordering::SeqCst);
    }

    let args: Vec<String> = std::env::args().collect();
    let is_pid1 = std::process::id() == 1;
    let mut services_dir = NOX_SERVICES_DIR.to_string();
    let mut socket_path = NOX_SOCKET_PATH.to_string();
    let mut log_dir = supervisor::default_log_dir();
    let mut headless = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--services-dir" if i + 1 < args.len() => {
                services_dir = args[i + 1].clone();
                i += 2;
            }
            "--socket" if i + 1 < args.len() => {
                socket_path = args[i + 1].clone();
                i += 2;
            }
            "--log-dir" if i + 1 < args.len() => {
                log_dir = args[i + 1].clone();
                i += 2;
            }
            "--headless" => {
                headless = true;
                i += 1;
            }
            "--version" => {
                println!("nox-init {NOX_VERSION} ({NOX_NAME} {NOX_CODENAME})");
                return;
            }
            _ => i += 1,
        }
    }

    let boot_start = Instant::now();
    std::env::set_var("PATH", "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin");

    if is_pid1 {
        mount::mount_early_filesystems();
    }

    // Check kernel cmdline for headless/nogui override
    if let Ok(cmdline) = std::fs::read_to_string("/proc/cmdline") {
        if cmdline.contains("nox.headless=1") || cmdline.contains("nox.nogui=1") {
            headless = true;
        }
    }

    let cfg = NoxConfig::load_default();
    if !cfg.graphical_desktop {
        headless = true;
    }

    if is_pid1 {
        let hostname = std::fs::read_to_string("/etc/hostname")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| cfg.hostname.clone());
        mount::set_system_hostname(&hostname);

        unsafe {
            libc::signal(libc::SIGTERM, handle_poweroff as *const () as usize);
            libc::signal(libc::SIGINT, handle_reboot as *const () as usize);
            libc::signal(libc::SIGUSR1, handle_poweroff as *const () as usize);
            libc::signal(libc::SIGUSR2, handle_reboot as *const () as usize);
        }
    } else {
        unsafe {
            libc::signal(libc::SIGTERM, handle_poweroff as *const () as usize);
            libc::signal(libc::SIGINT, handle_poweroff as *const () as usize);
        }
    }

    println!();
    println!("\x1b[1;36m━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\x1b[0m");
    println!(
        "\x1b[1;32m  ☽  {NOX_NAME} {NOX_VERSION} \"{NOX_CODENAME}\" — Custom Rust PID {} Init\x1b[0m",
        std::process::id()
    );
    println!("\x1b[1;36m━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\x1b[0m");
    println!(
        "\x1b[32m[  OK  ]\x1b[0m Mounted early virtual filesystems & set hostname '{}'",
        cfg.hostname
    );

    let ipc_rx = match control::start_ipc_server(&socket_path) {
        Ok(rx) => {
            println!("\x1b[32m[  OK  ]\x1b[0m IPC control socket listening on {socket_path}");
            Some(rx)
        }
        Err(e) => {
            eprintln!("\x1b[33m[ WARN ]\x1b[0m IPC socket unavailable: {e}");
            None
        }
    };

    let specs = match load_services_from_dir(Path::new(&services_dir)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("\x1b[33m[ WARN ]\x1b[0m Failed reading {services_dir}: {e}");
            Vec::new()
        }
    };

    let mut sup = supervisor::Supervisor::new(specs, headless, log_dir);
    sup.start_all_enabled();

    println!(
        "\x1b[32m[  OK  ]\x1b[0m {NOX_NAME} ready in {} ms (mode: {})",
        boot_start.elapsed().as_millis(),
        if headless { "headless/console" } else { "graphical desktop" }
    );

    // Main supervisor & IPC loop
    loop {
        sup.tick();

        if let Some(rx) = &ipc_rx {
            while let Ok(msg) = rx.try_recv() {
                let reply = match msg.req {
                    IpcRequest::Ping => IpcResponse::Pong {
                        pid: std::process::id(),
                        uptime_secs: boot_start.elapsed().as_secs(),
                        version: NOX_VERSION.to_string(),
                    },
                    IpcRequest::ListServices => IpcResponse::Services {
                        services: sup.statuses(),
                    },
                    IpcRequest::StartService { name } => match sup.start_by_name(&name) {
                        Ok(message) => IpcResponse::Ok { message },
                        Err(message) => IpcResponse::Error { message },
                    },
                    IpcRequest::StopService { name } => match sup.stop_by_name(&name) {
                        Ok(message) => IpcResponse::Ok { message },
                        Err(message) => IpcResponse::Error { message },
                    },
                    IpcRequest::RestartService { name } => match sup.restart_by_name(&name) {
                        Ok(message) => IpcResponse::Ok { message },
                        Err(message) => IpcResponse::Error { message },
                    },
                    IpcRequest::ServiceLogs { name, lines } => IpcResponse::Logs {
                        lines: sup.read_logs(&name, lines),
                        name,
                    },
                    IpcRequest::Poweroff => {
                        SHUTDOWN_ACTION.store(1, Ordering::SeqCst);
                        IpcResponse::Ok {
                            message: "initiating Nox OS poweroff".into(),
                        }
                    }
                    IpcRequest::Reboot => {
                        SHUTDOWN_ACTION.store(2, Ordering::SeqCst);
                        IpcResponse::Ok {
                            message: "initiating Nox OS reboot".into(),
                        }
                    }
                };
                let _ = msg.reply_tx.send(reply);
            }
        }

        let action = SHUTDOWN_ACTION.load(Ordering::SeqCst);
        if action != 0 {
            println!("\x1b[33m[ INFO ]\x1b[0m Stopping Nox OS services...");
            sup.stop_all();
            let _ = std::fs::remove_file(&socket_path);
            if is_pid1 {
                unsafe {
                    libc::sync();
                    #[cfg(target_os = "linux")]
                    {
                        let cmd = if action == 2 {
                            libc::RB_AUTOBOOT
                        } else {
                            libc::RB_POWER_OFF
                        };
                        libc::reboot(cmd);
                    }
                }
            }
            break;
        }

        std::thread::sleep(Duration::from_millis(80));
    }
}

#[cfg(not(unix))]
fn main() {
    eprintln!("nox-init is a Linux PID 1 init system and only runs on Unix/Linux.");
}
