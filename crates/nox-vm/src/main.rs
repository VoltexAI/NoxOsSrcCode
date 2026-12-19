mod backend;
mod config;
mod doctor;
mod gui;

use clap::{Parser, Subcommand, ValueEnum};

use config::{load_all_profiles, save_profile, DisplayMode, VmEngine, VmProfile};
use doctor::HostDiagnostics;
use nox_core::NOX_VERSION;

#[derive(Parser)]
#[command(
    name = "nox-vm",
    version = NOX_VERSION,
    about = "Nox OS Dual-Mode VM Runner (Windows WHPX + Linux KVM + QEMU Desktop)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Clone, Copy, ValueEnum)]
enum EngineArg {
    Auto,
    Qemu,
    Native,
}

#[derive(Subcommand)]
enum Commands {
    /// Open the graphical Nox VM Manager window (default when double-clicked on Windows)
    Gui,
    /// Inspect host virtualization support (Windows WHPX, Linux KVM, QEMU)
    Doctor,
    /// List saved VM profiles
    List,
    /// Create a new VM profile
    Create {
        name: String,
        #[arg(long, default_value_t = 1536)]
        ram: u32,
        #[arg(long, default_value_t = 2)]
        cpus: u32,
        #[arg(long)]
        iso: Option<String>,
        #[arg(long)]
        disk: Option<String>,
    },
    /// Run a Nox OS virtual machine from CLI
    Run {
        /// Saved profile name (optional)
        #[arg(long)]
        name: Option<String>,
        /// Boot from ISO image
        #[arg(long)]
        iso: Option<String>,
        /// Boot or attach raw/qcow2 disk image
        #[arg(long)]
        disk: Option<String>,
        /// Direct Linux kernel bzImage path
        #[arg(long)]
        kernel: Option<String>,
        /// Direct initrd/initramfs path
        #[arg(long)]
        initrd: Option<String>,
        /// Memory in MiB
        #[arg(long)]
        ram: Option<u32>,
        /// Virtual CPU count
        #[arg(long)]
        cpus: Option<u32>,
        /// Hypervisor engine: auto, qemu, native
        #[arg(long, value_enum, default_value_t = EngineArg::Auto)]
        engine: EngineArg,
        /// Run in headless serial console mode (no graphical desktop window)
        #[arg(long)]
        headless: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    let diag = HostDiagnostics::probe();

    match cli.command {
        None | Some(Commands::Gui) => {
            if let Err(e) = gui::launch_gui() {
                eprintln!("nox-vm GUI unavailable ({e}). Run `nox-vm doctor` or `nox-vm run --help`.");
                std::process::exit(1);
            }
        }
        Some(Commands::Doctor) => {
            diag.print_report();
        }
        Some(Commands::List) => {
            for p in load_all_profiles() {
                println!(
                    "{:<20} {:>5} MiB  {} vCPU  engine={:?}  display={:?}",
                    p.name, p.memory_mb, p.vcpus, p.engine, p.display
                );
            }
        }
        Some(Commands::Create {
            name,
            ram,
            cpus,
            iso,
            disk,
        }) => {
            let mut p = VmProfile::default_nox();
            p.name = name;
            p.memory_mb = ram;
            p.vcpus = cpus;
            if iso.is_some() {
                p.iso_path = iso;
            }
            if disk.is_some() {
                p.disk_path = disk;
            }
            match save_profile(&p) {
                Ok(path) => println!("Created VM profile '{}' at {}", p.name, path.display()),
                Err(e) => {
                    eprintln!("nox-vm: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some(Commands::Run {
            name,
            iso,
            disk,
            kernel,
            initrd,
            ram,
            cpus,
            engine,
            headless,
        }) => {
            let mut profile = if let Some(n) = name {
                load_all_profiles()
                    .into_iter()
                    .find(|p| p.name == n)
                    .unwrap_or_else(|| {
                        let mut p = VmProfile::default_nox();
                        p.name = n;
                        p
                    })
            } else {
                VmProfile::default_nox()
            };

            if let Some(i) = iso {
                profile.iso_path = Some(i);
            }
            if let Some(d) = disk {
                profile.disk_path = Some(d);
            }
            if let Some(k) = kernel {
                profile.kernel_path = Some(k);
            }
            if let Some(ir) = initrd {
                profile.initrd_path = Some(ir);
            }
            if let Some(r) = ram {
                profile.memory_mb = r;
            }
            if let Some(c) = cpus {
                profile.vcpus = c;
            }
            profile.engine = match engine {
                EngineArg::Auto => VmEngine::Auto,
                EngineArg::Qemu => VmEngine::Qemu,
                EngineArg::Native => VmEngine::Native,
            };
            if headless {
                profile.display = DisplayMode::Headless;
            }

            if let Err(e) = backend::run_foreground(&profile, &diag) {
                eprintln!("nox-vm error: {e}");
                std::process::exit(1);
            }
        }
    }
}
