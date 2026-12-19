use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use crate::NOX_CONFIG_PATH;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoxConfig {
    #[serde(default = "default_hostname")]
    pub hostname: String,
    #[serde(default = "default_user")]
    pub default_user: String,
    #[serde(default = "default_true")]
    pub graphical_desktop: bool,
    #[serde(default = "default_true")]
    pub autologin: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_shell")]
    pub shell: String,
}

fn default_hostname() -> String {
    "nox-os".to_string()
}

fn default_user() -> String {
    "nox".to_string()
}

fn default_true() -> bool {
    true
}

fn default_theme() -> String {
    "nox-midnight".to_string()
}

fn default_shell() -> String {
    "/usr/local/bin/nox-sh".to_string()
}

impl Default for NoxConfig {
    fn default() -> Self {
        Self {
            hostname: default_hostname(),
            default_user: default_user(),
            graphical_desktop: true,
            autologin: true,
            theme: default_theme(),
            shell: default_shell(),
        }
    }
}

impl NoxConfig {
    pub fn load_default() -> Self {
        Self::load_from(Path::new(NOX_CONFIG_PATH)).unwrap_or_default()
    }

    pub fn load_from(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        toml::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let raw = toml::to_string_pretty(self).map_err(|e| format!("serialize config: {e}"))?;
        fs::write(path, raw).map_err(|e| format!("write {}: {e}", path.display()))
    }
}
