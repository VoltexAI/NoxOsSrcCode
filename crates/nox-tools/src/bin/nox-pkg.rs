use clap::{Parser, Subcommand};
use std::process::Command;

use nox_core::NOX_VERSION;

#[derive(Parser)]
#[command(
    name = "nox-pkg",
    version = NOX_VERSION,
    about = "Nox OS lightweight Rust package manager (Ubuntu apt + curated Nox bundles)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Update Ubuntu/Nox package index
    Update,
    /// Upgrade all installed packages
    Upgrade,
    /// Search Ubuntu repositories
    Search { query: String },
    /// Install one or more packages
    Install {
        #[arg(required = true)]
        packages: Vec<String>,
    },
    /// Remove one or more packages
    Remove {
        #[arg(required = true)]
        packages: Vec<String>,
    },
    /// List installed packages
    List,
    /// Install a curated lightweight Nox OS software bundle
    Bundle {
        /// Bundle name: dev, browser, media, office, rust-cli, containers, or 'list'
        name: String,
    },
}

const BUNDLES: &[(&str, &str, &[&str])] = &[
    (
        "dev",
        "Lightweight developer toolkit (git, gcc, python3, curl, ripgrep, tmux)",
        &["git", "build-essential", "python3", "curl", "ripgrep", "tmux", "pkg-config"],
    ),
    (
        "browser",
        "Lightweight web browsing (falkon or epiphany-browser)",
        &["falkon"],
    ),
    (
        "rust-cli",
        "Modern Rust CLI tools (ripgrep, fd-find, bat, htop)",
        &["ripgrep", "fd-find", "bat"],
    ),
    (
        "media",
        "Lightweight audio/video & image viewer (mpv, feh, pavucontrol)",
        &["mpv", "feh"],
    ),
    (
        "office",
        "Lightweight text editor & PDF viewer (mousepad, evince)",
        &["mousepad", "evince"],
    ),
    (
        "containers",
        "Container runtime tools (podman / docker.io)",
        &["docker.io"],
    ),
];

fn main() {
    let cli = Cli::parse();
    let code = match cli.command {
        Commands::Update => run_apt(&["update"]),
        Commands::Upgrade => run_apt(&["upgrade", "-y"]),
        Commands::Search { query } => run_cmd("apt-cache", &["search", &query]),
        Commands::Install { packages } => {
            let mut args = vec!["install", "-y", "--no-install-recommends"];
            let refs: Vec<&str> = packages.iter().map(|s| s.as_str()).collect();
            args.extend(refs);
            run_apt(&args)
        }
        Commands::Remove { packages } => {
            let mut args = vec!["remove", "-y"];
            let refs: Vec<&str> = packages.iter().map(|s| s.as_str()).collect();
            args.extend(refs);
            run_apt(&args)
        }
        Commands::List => run_cmd("dpkg-query", &["-W", "-f=${Package}\t${Version}\n"]),
        Commands::Bundle { name } => handle_bundle(&name),
    };
    std::process::exit(code);
}

fn handle_bundle(name: &str) -> i32 {
    if name == "list" {
        println!("\x1b[1;32mAvailable Nox OS Bundles:\x1b[0m");
        for (bname, desc, pkgs) in BUNDLES {
            println!("  \x1b[1;36m{bname:<12}\x1b[0m {desc}");
            println!("               packages: {}", pkgs.join(", "));
        }
        return 0;
    }
    if let Some((bname, desc, pkgs)) = BUNDLES.iter().find(|(n, _, _)| *n == name) {
        println!("\x1b[1;32mInstalling Nox bundle '{bname}':\x1b[0m {desc}");
        let _ = run_apt(&["update"]);
        let mut args = vec!["install", "-y", "--no-install-recommends"];
        args.extend_from_slice(pkgs);
        run_apt(&args)
    } else {
        eprintln!("Unknown bundle '{name}'. Run `nox-pkg bundle list` to see available bundles.");
        1
    }
}

fn run_apt(args: &[&str]) -> i32 {
    // Use root directly if uid 0, otherwise elevate via sudo (sudo-rs on Nox OS).
    let is_root = std::env::var("USER").map(|u| u == "root").unwrap_or(false)
        || std::fs::read_to_string("/proc/self/status")
            .map(|s| s.lines().any(|l| l.starts_with("Uid:\t0\t")))
            .unwrap_or(false);

    if is_root {
        run_cmd("apt-get", args)
    } else {
        let mut full = vec!["apt-get"];
        full.extend_from_slice(args);
        run_cmd("sudo", &full)
    }
}

fn run_cmd(program: &str, args: &[&str]) -> i32 {
    match Command::new(program).args(args).status() {
        Ok(st) => st.code().unwrap_or(1),
        Err(e) => {
            eprintln!("nox-pkg: failed to execute {program}: {e}");
            127
        }
    }
}
