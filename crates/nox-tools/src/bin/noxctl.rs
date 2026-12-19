use clap::{Parser, Subcommand};

use nox_core::ipc::{send_request, IpcRequest, IpcResponse};
use nox_core::sysinfo::{CpuTracker, SystemSnapshot};
use nox_core::{format_bytes, format_uptime, NOX_CODENAME, NOX_NAME, NOX_VERSION};

#[derive(Parser)]
#[command(name = "noxctl", version = NOX_VERSION, about = "Nox OS Rust system & service controller")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Show overall Nox OS system status and hardware resources
    Status {
        /// Output JSON instead of human-readable table
        #[arg(long)]
        json: bool,
    },
    /// Manage nox-init supervised services
    Service {
        #[command(subcommand)]
        action: ServiceAction,
    },
    /// Show live network interface statistics
    Net,
    /// Power off Nox OS cleanly via nox-init
    Poweroff,
    /// Reboot Nox OS cleanly via nox-init
    Reboot,
}

#[derive(Subcommand)]
enum ServiceAction {
    /// List all services and their live state
    List,
    /// Start a service by name
    Start { name: String },
    /// Stop a service by name
    Stop { name: String },
    /// Restart a service by name
    Restart { name: String },
    /// View recent logs for a service
    Logs {
        name: String,
        #[arg(short = 'n', long, default_value_t = 40)]
        lines: usize,
    },
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Status { json } => cmd_status(json),
        Commands::Service { action } => cmd_service(action),
        Commands::Net => cmd_net(),
        Commands::Poweroff => send_and_print(IpcRequest::Poweroff),
        Commands::Reboot => send_and_print(IpcRequest::Reboot),
    }
}

fn cmd_status(json: bool) {
    let mut cpu = CpuTracker::new();
    std::thread::sleep(std::time::Duration::from_millis(120));
    let pct = cpu.sample_percent();
    let snap = SystemSnapshot::collect(pct);

    if json {
        println!("{}", serde_json::to_string_pretty(&snap).unwrap_or_default());
        return;
    }

    println!("\x1b[1;32m☽ {NOX_NAME} {NOX_VERSION} ({NOX_CODENAME})\x1b[0m");
    println!("  Base:      {}", snap.base_distro);
    println!("  Hostname:  {}", snap.hostname);
    println!("  Kernel:    {} ({})", snap.kernel, snap.arch);
    println!("  Init:      {}", snap.init_system);
    println!(
        "  Userland:  {}",
        if snap.rust_coreutils_active {
            "Rust uutils-coreutils + nox-sh"
        } else {
            "Standard + nox-sh"
        }
    );
    println!("  Uptime:    {}", format_uptime(snap.uptime_secs));
    println!(
        "  CPU:       {} ({} cores) — {:.1}% (load {:.2} {:.2} {:.2})",
        snap.cpu_model,
        snap.cpu_cores,
        snap.cpu_usage_percent,
        snap.load_avg.0,
        snap.load_avg.1,
        snap.load_avg.2
    );
    println!(
        "  Memory:    {} / {} ({:.1}%)",
        format_bytes(snap.memory.used_bytes),
        format_bytes(snap.memory.total_bytes),
        snap.memory.used_percent()
    );
    if !snap.disks.is_empty() {
        println!("  Disks:");
        for d in &snap.disks {
            println!(
                "    {:<12} {:<8} {} / {} ({} free)",
                d.mount_point,
                d.fs_type,
                format_bytes(d.used_bytes),
                format_bytes(d.total_bytes),
                format_bytes(d.available_bytes)
            );
        }
    }
    if let Ok(IpcResponse::Pong { pid, uptime_secs, version }) = send_request(&IpcRequest::Ping) {
        println!(
            "  nox-init:  \x1b[32monline\x1b[0m (pid {pid}, v{version}, up {})",
            format_uptime(uptime_secs)
        );
    } else {
        println!("  nox-init:  \x1b[33mnot active on this host\x1b[0m");
    }
}

fn cmd_service(action: ServiceAction) {
    match action {
        ServiceAction::List => match send_request(&IpcRequest::ListServices) {
            Ok(IpcResponse::Services { services }) => {
                println!(
                    "{:<18} {:<11} {:<10} {:<7} {:<9} {}",
                    "SERVICE", "STATE", "KIND", "PID", "UPTIME", "DESCRIPTION"
                );
                println!("{}", "─".repeat(78));
                for s in services {
                    let state_str = format!("{:?}", s.state);
                    let pid_str = s
                        .pid
                        .map(|p| p.to_string())
                        .unwrap_or_else(|| "-".to_string());
                    let up = if s.uptime_secs > 0 {
                        format_uptime(s.uptime_secs)
                    } else {
                        "-".to_string()
                    };
                    println!(
                        "{:<18} {:<11} {:<10} {:<7} {:<9} {}",
                        s.name,
                        state_str,
                        format!("{:?}", s.kind),
                        pid_str,
                        up,
                        s.description
                    );
                }
            }
            Ok(other) => println!("{other:?}"),
            Err(e) => {
                eprintln!("noxctl: {e}");
                std::process::exit(1);
            }
        },
        ServiceAction::Start { name } => send_and_print(IpcRequest::StartService { name }),
        ServiceAction::Stop { name } => send_and_print(IpcRequest::StopService { name }),
        ServiceAction::Restart { name } => send_and_print(IpcRequest::RestartService { name }),
        ServiceAction::Logs { name, lines } => {
            match send_request(&IpcRequest::ServiceLogs { name, lines }) {
                Ok(IpcResponse::Logs { name, lines }) => {
                    println!("=== Logs for {name} ===");
                    for l in lines {
                        println!("{l}");
                    }
                }
                Ok(IpcResponse::Error { message }) => {
                    eprintln!("noxctl: {message}");
                    std::process::exit(1);
                }
                Ok(other) => println!("{other:?}"),
                Err(e) => {
                    eprintln!("noxctl: {e}");
                    std::process::exit(1);
                }
            }
        }
    }
}

fn cmd_net() {
    let snap = SystemSnapshot::collect(0.0);
    println!("{:<16} {:<14} {:<14}", "INTERFACE", "RX", "TX");
    println!("{}", "─".repeat(46));
    for iface in snap.network {
        println!(
            "{:<16} {:<14} {:<14}",
            iface.name,
            format_bytes(iface.rx_bytes),
            format_bytes(iface.tx_bytes)
        );
    }
}

fn send_and_print(req: IpcRequest) {
    match send_request(&req) {
        Ok(IpcResponse::Ok { message }) => println!("\x1b[32m[OK]\x1b[0m {message}"),
        Ok(IpcResponse::Error { message }) => {
            eprintln!("\x1b[31m[ERR]\x1b[0m {message}");
            std::process::exit(1);
        }
        Ok(other) => println!("{other:?}"),
        Err(e) => {
            eprintln!("noxctl: {e}");
            std::process::exit(1);
        }
    }
}
