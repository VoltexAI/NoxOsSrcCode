mod builtins;
mod exec;
mod parser;

use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;

use builtins::{print_sysinfo, ShellState};
use exec::execute_chain;
use parser::parse_line;

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut state = ShellState::default();

    // Non-interactive `-c "<command>"` mode
    if args.len() >= 3 && args[1] == "-c" {
        let line = args[2..].join(" ");
        match parse_line(&line, &state.aliases) {
            Ok(chain) => {
                let code = execute_chain(&chain, &mut state);
                std::process::exit(code);
            }
            Err(e) => {
                eprintln!("nox-sh: {e}");
                std::process::exit(2);
            }
        }
    }

    if args.get(1).map(|s| s.as_str()) == Some("--version") {
        println!("nox-sh {} (Nox OS Rust Shell)", nox_core::NOX_VERSION);
        return;
    }

    let hist_path = history_file();
    if let Ok(raw) = fs::read_to_string(&hist_path) {
        state.history = raw.lines().map(|l| l.to_string()).collect();
    }

    let interactive = io::stdin().is_terminal();
    if interactive && args.iter().any(|a| a == "--login" || a == "-l") {
        print_sysinfo();
    }

    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let mut line = String::new();

    loop {
        if interactive {
            print_prompt(state.last_status);
        }
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break, // EOF
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                state.history.push(trimmed.to_string());
                append_history(&hist_path, trimmed);

                match parse_line(trimmed, &state.aliases) {
                    Ok(chain) => {
                        execute_chain(&chain, &mut state);
                    }
                    Err(e) => {
                        eprintln!("nox-sh: {e}");
                        state.last_status = 2;
                    }
                }
                if state.should_exit {
                    std::process::exit(state.exit_code);
                }
            }
            Err(e) => {
                eprintln!("nox-sh: read error: {e}");
                break;
            }
        }
    }
}

fn print_prompt(last_status: i32) {
    let user = env::var("USER").unwrap_or_else(|_| "nox".to_string());
    let host = fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "nox-os".to_string());
    let cwd = env::current_dir()
        .ok()
        .map(|p| {
            let s = p.display().to_string();
            if let Ok(home) = env::var("HOME") {
                if s == home {
                    return "~".to_string();
                }
                if let Some(rest) = s.strip_prefix(&format!("{home}/")) {
                    return format!("~/{rest}");
                }
            }
            s
        })
        .unwrap_or_else(|| "?".to_string());

    let arrow_color = if last_status == 0 {
        "\x1b[1;32m"
    } else {
        "\x1b[1;31m"
    };
    print!("\x1b[1;32m{user}@{host}\x1b[0m \x1b[1;36m{cwd}\x1b[0m {arrow_color}❯\x1b[0m ");
    let _ = io::stdout().flush();
}

fn history_file() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".nox_history")
}

fn append_history(path: &PathBuf, line: &str) {
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}
