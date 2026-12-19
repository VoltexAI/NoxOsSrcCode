use std::collections::HashMap;
use std::env;
use std::path::PathBuf;

use nox_core::sysinfo::SystemSnapshot;
use nox_core::{format_bytes, format_uptime, NOX_CODENAME, NOX_NAME, NOX_VERSION};

pub struct ShellState {
    pub aliases: HashMap<String, String>,
    pub history: Vec<String>,
    pub last_status: i32,
    pub should_exit: bool,
    pub exit_code: i32,
}

impl Default for ShellState {
    fn default() -> Self {
        let mut aliases = HashMap::new();
        aliases.insert("ll".into(), "ls -la".into());
        aliases.insert("la".into(), "ls -A".into());
        aliases.insert("cls".into(), "clear".into());
        Self {
            aliases,
            history: Vec::new(),
            last_status: 0,
            should_exit: false,
            exit_code: 0,
        }
    }
}

/// Attempts to run a built-in command. Returns `Some(exit_code)` if handled.
pub fn try_builtin(args: &[String], state: &mut ShellState) -> Option<i32> {
    let cmd = args.first()?.as_str();
    match cmd {
        "cd" => {
            let target = args
                .get(1)
                .cloned()
                .or_else(|| env::var("HOME").ok())
                .unwrap_or_else(|| "/".to_string());
            let path = PathBuf::from(&target);
            match env::set_current_dir(&path) {
                Ok(()) => Some(0),
                Err(e) => {
                    eprintln!("nox-sh: cd: {target}: {e}");
                    Some(1)
                }
            }
        }
        "pwd" => {
            match env::current_dir() {
                Ok(dir) => {
                    println!("{}", dir.display());
                    Some(0)
                }
                Err(e) => {
                    eprintln!("nox-sh: pwd: {e}");
                    Some(1)
                }
            }
        }
        "export" => {
            if args.len() == 1 {
                for (k, v) in env::vars() {
                    println!("{k}={v}");
                }
                return Some(0);
            }
            for item in &args[1..] {
                if let Some((k, v)) = item.split_once('=') {
                    env::set_var(k, v);
                }
            }
            Some(0)
        }
        "unset" => {
            for k in &args[1..] {
                env::remove_var(k);
            }
            Some(0)
        }
        "alias" => {
            if args.len() == 1 {
                for (k, v) in &state.aliases {
                    println!("alias {k}='{v}'");
                }
            } else {
                for item in &args[1..] {
                    if let Some((k, v)) = item.split_once('=') {
                        state.aliases.insert(k.to_string(), v.to_string());
                    }
                }
            }
            Some(0)
        }
        "history" => {
            for (i, line) in state.history.iter().enumerate() {
                println!("{:>4}  {line}", i + 1);
            }
            Some(0)
        }
        "clear" => {
            print!("\x1b[2J\x1b[H");
            Some(0)
        }
        "sysinfo" | "nox-banner" => {
            print_sysinfo();
            Some(0)
        }
        "help" => {
            println!("\x1b[1;32m{NOX_NAME} {NOX_VERSION} ({NOX_CODENAME}) — nox-sh\x1b[0m");
            println!("Built-ins: cd, pwd, export, unset, alias, history, sysinfo, clear, help, exit");
            println!("Nox Tools: noxctl (services/power), nox-pkg (apt packages), nox-dash (TUI monitor), nox-center (desktop settings)");
            Some(0)
        }
        "exit" => {
            let code = args.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            state.should_exit = true;
            state.exit_code = code;
            Some(code)
        }
        _ => None,
    }
}

pub fn print_sysinfo() {
    let snap = SystemSnapshot::collect(0.0);
    let user = env::var("USER").unwrap_or_else(|_| "nox".to_string());
    let mem_used = format_bytes(snap.memory.used_bytes);
    let mem_total = format_bytes(snap.memory.total_bytes);
    let coreutils = if snap.rust_coreutils_active {
        "uutils-coreutils (Rust)"
    } else {
        "standard coreutils"
    };

    println!();
    println!("  \x1b[1;32m      ▄▄▄▄▄      \x1b[0m  \x1b[1;32m{user}\x1b[0m@\x1b[1;36m{}\x1b[0m", snap.hostname);
    println!("  \x1b[1;32m    ▄███████▄    \x1b[0m  ──────────────────────────────");
    println!("  \x1b[1;32m   █████▀  ▀██   \x1b[0m  \x1b[1mOS:\x1b[0m       {}", snap.os_name);
    println!("  \x1b[1;32m   █████    \x1b[1;34m●\x1b[1;32m    \x1b[0m  \x1b[1mBase:\x1b[0m     {}", snap.base_distro);
    println!("  \x1b[1;32m   █████▄  ▄██   \x1b[0m  \x1b[1mKernel:\x1b[0m   {} ({})", snap.kernel, snap.arch);
    let init_label = if snap.init_system == "nox-init" {
        "nox-init (Rust PID 1)".to_string()
    } else {
        snap.init_system.clone()
    };
    println!("  \x1b[1;32m    ▀███████▀    \x1b[0m  \x1b[1mInit:\x1b[0m     {init_label}");
    println!("  \x1b[1;32m      ▀▀▀▀▀      \x1b[0m  \x1b[1mShell:\x1b[0m    nox-sh {NOX_VERSION} (Rust)");
    println!("                     \x1b[1mUserland:\x1b[0m {coreutils}");
    println!("                     \x1b[1mCPU:\x1b[0m      {} ({} cores)", snap.cpu_model, snap.cpu_cores);
    println!("                     \x1b[1mMemory:\x1b[0m   {mem_used} / {mem_total}");
    println!("                     \x1b[1mUptime:\x1b[0m   {}", format_uptime(snap.uptime_secs));
    println!();
}
