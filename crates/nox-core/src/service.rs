use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RestartPolicy {
    Always,
    OnFailure,
    No,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self::OnFailure
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ServiceKind {
    Simple,
    Oneshot,
    Graphical,
    Tty,
}

impl Default for ServiceKind {
    fn default() -> Self {
        Self::Simple
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceSpec {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub exec: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub after: Vec<String>,
    #[serde(default)]
    pub kind: ServiceKind,
    #[serde(default)]
    pub restart: RestartPolicy,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub tty: Option<String>,
    #[serde(default)]
    pub workdir: Option<String>,
    #[serde(default = "default_restart_delay_ms")]
    pub restart_delay_ms: u64,
}

fn default_enabled() -> bool {
    true
}

fn default_restart_delay_ms() -> u64 {
    1500
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ServiceState {
    Stopped,
    Starting,
    Running,
    Completed,
    Failed,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceStatus {
    pub name: String,
    pub description: String,
    pub kind: ServiceKind,
    pub state: ServiceState,
    pub pid: Option<u32>,
    pub restarts: u32,
    pub last_exit_code: Option<i32>,
    pub uptime_secs: u64,
    pub enabled: bool,
}

/// Loads all `.toml` service manifests from `dir`, sorted topologically by `after`.
pub fn load_services_from_dir(dir: &Path) -> Result<Vec<ServiceSpec>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut specs = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("toml") {
            continue;
        }
        let raw = fs::read_to_string(&path)
            .map_err(|e| format!("read {}: {e}", path.display()))?;
        let spec: ServiceSpec = toml::from_str(&raw)
            .map_err(|e| format!("parse {}: {e}", path.display()))?;
        specs.push(spec);
    }
    specs.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(toposort_services(specs))
}

/// Deterministic topological sort so dependencies listed in `after` boot first.
pub fn toposort_services(specs: Vec<ServiceSpec>) -> Vec<ServiceSpec> {
    let mut remaining = specs;
    let mut ordered: Vec<ServiceSpec> = Vec::with_capacity(remaining.len());
    let mut placed: std::collections::HashSet<String> = std::collections::HashSet::new();

    while !remaining.is_empty() {
        let mut progressed = false;
        let mut next_remaining = Vec::new();
        for spec in remaining {
            let deps_met = spec.after.iter().all(|dep| placed.contains(dep));
            if deps_met {
                placed.insert(spec.name.clone());
                ordered.push(spec);
                progressed = true;
            } else {
                next_remaining.push(spec);
            }
        }
        if !progressed {
            // Break cycles or missing deps gracefully in deterministic order.
            if let Some(first) = next_remaining.first().cloned() {
                placed.insert(first.name.clone());
                ordered.push(first);
                next_remaining.remove(0);
            }
        }
        remaining = next_remaining;
    }
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_toposort_orders_dependencies() {
        let desktop = ServiceSpec {
            name: "desktop".into(),
            description: "Desktop".into(),
            exec: "/usr/local/bin/nox-session".into(),
            args: vec![],
            after: vec!["dbus".into(), "network".into()],
            kind: ServiceKind::Graphical,
            restart: RestartPolicy::Always,
            enabled: true,
            env: BTreeMap::new(),
            tty: None,
            workdir: None,
            restart_delay_ms: 1000,
        };
        let dbus = ServiceSpec {
            name: "dbus".into(),
            description: "DBus".into(),
            exec: "/usr/bin/dbus-daemon".into(),
            args: vec![],
            after: vec![],
            kind: ServiceKind::Simple,
            restart: RestartPolicy::Always,
            enabled: true,
            env: BTreeMap::new(),
            tty: None,
            workdir: None,
            restart_delay_ms: 1000,
        };
        let net = ServiceSpec {
            name: "network".into(),
            description: "Net".into(),
            exec: "/sbin/ip".into(),
            args: vec![],
            after: vec![],
            kind: ServiceKind::Oneshot,
            restart: RestartPolicy::No,
            enabled: true,
            env: BTreeMap::new(),
            tty: None,
            workdir: None,
            restart_delay_ms: 1000,
        };
        let sorted = toposort_services(vec![desktop, net, dbus]);
        let names: Vec<_> = sorted.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names.last().copied(), Some("desktop"));
    }
}
