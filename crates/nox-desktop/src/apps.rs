use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct DesktopApp {
    pub name: String,
    pub category: String,
    pub description: String,
    pub exec: String,
    pub badge: String,
}

pub fn discover_apps() -> Vec<DesktopApp> {
    let mut apps = vec![
        DesktopApp {
            name: "Nox Terminal".into(),
            category: "System".into(),
            description: "Lightweight terminal running nox-sh (Rust)".into(),
            exec: "lxterminal -e /usr/local/bin/nox-sh --login".into(),
            badge: ">_".into(),
        },
        DesktopApp {
            name: "File Manager".into(),
            category: "Accessories".into(),
            description: "Browse files and folders (PCManFM)".into(),
            exec: "pcmanfm".into(),
            badge: "FM".into(),
        },
        DesktopApp {
            name: "Nox Control Center".into(),
            category: "System".into(),
            description: "System info, services, resources & software store".into(),
            exec: "/usr/local/bin/nox-center".into(),
            badge: "CC".into(),
        },
        DesktopApp {
            name: "System Monitor (TUI)".into(),
            category: "System".into(),
            description: "Live CPU, memory, process & service dashboard".into(),
            exec: "lxterminal -e /usr/local/bin/nox-dash".into(),
            badge: "DM".into(),
        },
        DesktopApp {
            name: "Text Editor".into(),
            category: "Accessories".into(),
            description: "Lightweight code and text editor".into(),
            exec: "mousepad".into(),
            badge: "ED".into(),
        },
    ];

    // Scan installed .desktop entries from Ubuntu / apt packages
    let dir = Path::new("/usr/share/applications");
    if let Ok(entries) = fs::read_dir(dir) {
        let mut discovered = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            if let Some(app) = parse_desktop_file(&path) {
                if !apps.iter().any(|a| a.name.eq_ignore_ascii_case(&app.name)) {
                    discovered.push(app);
                }
            }
        }
        discovered.sort_by(|a, b| a.name.cmp(&b.name));
        apps.extend(discovered.into_iter().take(24));
    }

    apps
}

fn parse_desktop_file(path: &Path) -> Option<DesktopApp> {
    let raw = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut name = String::new();
    let mut exec = String::new();
    let mut comment = String::new();
    let mut categories = String::new();
    let mut no_display = false;
    let mut hidden = false;

    for line in raw.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_entry = l == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            match k {
                "Name" if name.is_empty() => name = v.to_string(),
                "Exec" if exec.is_empty() => exec = strip_field_codes(v),
                "Comment" if comment.is_empty() => comment = v.to_string(),
                "Categories" => categories = v.to_string(),
                "NoDisplay" if v == "true" => no_display = true,
                "Hidden" if v == "true" => hidden = true,
                _ => {}
            }
        }
    }

    if no_display || hidden || name.is_empty() || exec.is_empty() {
        return None;
    }

    let category = if categories.contains("Network") || categories.contains("WebBrowser") {
        "Internet"
    } else if categories.contains("Development") {
        "Development"
    } else if categories.contains("System") || categories.contains("Settings") {
        "System"
    } else {
        "Accessories"
    }
    .to_string();

    let badge: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();

    Some(DesktopApp {
        name,
        category,
        description: if comment.is_empty() {
            "Installed Ubuntu/Nox application".into()
        } else {
            comment
        },
        exec,
        badge: if badge.is_empty() { "AP".into() } else { badge },
    })
}

fn strip_field_codes(exec: &str) -> String {
    exec.split_whitespace()
        .filter(|tok| !tok.starts_with('%'))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn launch_detached(cmd_line: &str) {
    let _ = Command::new("/bin/sh")
        .args(["-c", cmd_line])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
