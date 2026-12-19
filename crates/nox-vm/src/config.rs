use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VmEngine {
    Auto,
    Qemu,
    Native,
}

impl Default for VmEngine {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayMode {
    Desktop,
    Headless,
}

impl Default for DisplayMode {
    fn default() -> Self {
        Self::Desktop
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VmProfile {
    pub name: String,
    pub memory_mb: u32,
    pub vcpus: u32,
    #[serde(default)]
    pub engine: VmEngine,
    #[serde(default)]
    pub display: DisplayMode,
    #[serde(default)]
    pub iso_path: Option<String>,
    #[serde(default)]
    pub disk_path: Option<String>,
    #[serde(default)]
    pub kernel_path: Option<String>,
    #[serde(default)]
    pub initrd_path: Option<String>,
    #[serde(default = "default_cmdline")]
    pub cmdline: String,
    #[serde(default = "default_ssh_port")]
    pub ssh_port: u16,
    #[serde(default)]
    pub shared_dir: Option<String>,
}

fn default_cmdline() -> String {
    "root=/dev/vda rw init=/sbin/nox-init console=ttyS0,115200 console=tty0 quiet".to_string()
}

fn default_ssh_port() -> u16 {
    2222
}

impl VmProfile {
    pub fn default_nox() -> Self {
        let mut profile = Self {
            name: "nox-os-desktop".into(),
            memory_mb: 1536,
            vcpus: 2,
            engine: VmEngine::Auto,
            display: DisplayMode::Desktop,
            iso_path: None,
            disk_path: None,
            kernel_path: None,
            initrd_path: None,
            cmdline: default_cmdline(),
            ssh_port: 2222,
            shared_dir: None,
        };
        profile.auto_discover_images();
        profile
    }

    /// Searches common relative and user directories for Nox OS boot images.
    pub fn auto_discover_images(&mut self) {
        let mut roots = vec![
            PathBuf::from("."),
            PathBuf::from("dist"),
            PathBuf::from("../dist"),
            nox_vm_home().join("images"),
        ];
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                roots.push(dir.to_path_buf());
                roots.push(dir.join("images"));
                roots.push(dir.join("dist"));
            }
        }

        for dir in &roots {
            if self.iso_path.is_none() {
                let p = dir.join("nox-os.iso");
                if p.exists() {
                    self.iso_path = Some(p.display().to_string());
                }
            }
            if self.disk_path.is_none() {
                for cand in ["nox-os.img", "nox-os.qcow2", "nox-rootfs.img"] {
                    let p = dir.join(cand);
                    if p.exists() {
                        self.disk_path = Some(p.display().to_string());
                        break;
                    }
                }
            }
            if self.kernel_path.is_none() {
                let p = dir.join("vmlinuz-nox");
                if p.exists() {
                    self.kernel_path = Some(p.display().to_string());
                }
            }
            if self.initrd_path.is_none() {
                let p = dir.join("initrd-nox.img");
                if p.exists() {
                    self.initrd_path = Some(p.display().to_string());
                }
            }
        }
    }

    pub fn has_boot_media(&self) -> bool {
        self.iso_path.as_deref().map(Path::new).is_some_and(Path::exists)
            || self.disk_path.as_deref().map(Path::new).is_some_and(Path::exists)
            || self.kernel_path.as_deref().map(Path::new).is_some_and(Path::exists)
    }
}

pub fn nox_vm_home() -> PathBuf {
    let base = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join(".nox-vm")
}

pub fn profiles_dir() -> PathBuf {
    nox_vm_home().join("vms")
}

pub fn load_all_profiles() -> Vec<VmProfile> {
    let dir = profiles_dir();
    let mut list = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("toml") {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(mut prof) = toml::from_str::<VmProfile>(&raw) {
                        prof.auto_discover_images();
                        list.push(prof);
                    }
                }
            }
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    if list.is_empty() {
        list.push(VmProfile::default_nox());
    }
    list
}

pub fn save_profile(profile: &VmProfile) -> Result<PathBuf, String> {
    let dir = profiles_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    let path = dir.join(format!("{}.toml", profile.name));
    let raw = toml::to_string_pretty(profile).map_err(|e| format!("encode profile: {e}"))?;
    fs::write(&path, raw).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(path)
}
