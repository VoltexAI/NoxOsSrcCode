#[cfg(unix)]
use std::collections::HashMap;
#[cfg(unix)]
use std::fs::{self, OpenOptions};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::process::{Child, Command, Stdio};
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
use nox_core::service::{RestartPolicy, ServiceKind, ServiceSpec, ServiceState, ServiceStatus};
#[cfg(unix)]
use nox_core::NOX_LOG_DIR;

#[cfg(unix)]
pub struct ManagedService {
    pub spec: ServiceSpec,
    pub state: ServiceState,
    pub child: Option<Child>,
    pub pid: Option<u32>,
    pub restarts: u32,
    pub last_exit_code: Option<i32>,
    pub started_at: Option<Instant>,
    pub next_restart_at: Option<Instant>,
    pub manual_stop: bool,
}

#[cfg(unix)]
impl ManagedService {
    pub fn new(spec: ServiceSpec) -> Self {
        let initial = if spec.enabled {
            ServiceState::Stopped
        } else {
            ServiceState::Disabled
        };
        Self {
            spec,
            state: initial,
            child: None,
            pid: None,
            restarts: 0,
            last_exit_code: None,
            started_at: None,
            next_restart_at: None,
            manual_stop: false,
        }
    }

    pub fn to_status(&self) -> ServiceStatus {
        let uptime_secs = if self.state == ServiceState::Running {
            self.started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0)
        } else {
            0
        };
        ServiceStatus {
            name: self.spec.name.clone(),
            description: self.spec.description.clone(),
            kind: self.spec.kind,
            state: self.state,
            pid: self.pid,
            restarts: self.restarts,
            last_exit_code: self.last_exit_code,
            uptime_secs,
            enabled: self.spec.enabled,
        }
    }
}

#[cfg(unix)]
pub struct Supervisor {
    pub services: Vec<ManagedService>,
    pub pid_to_index: HashMap<u32, usize>,
    pub headless: bool,
    pub log_dir: String,
}

#[cfg(unix)]
impl Supervisor {
    pub fn new(specs: Vec<ServiceSpec>, headless: bool, log_dir: String) -> Self {
        let _ = fs::create_dir_all(&log_dir);
        let services = specs.into_iter().map(ManagedService::new).collect();
        Self {
            services,
            pid_to_index: HashMap::new(),
            headless,
            log_dir,
        }
    }

    pub fn start_all_enabled(&mut self) {
        for idx in 0..self.services.len() {
            if !self.services[idx].spec.enabled {
                continue;
            }
            if self.headless && self.services[idx].spec.kind == ServiceKind::Graphical {
                self.services[idx].state = ServiceState::Disabled;
                continue;
            }
            let name = self.services[idx].spec.name.clone();
            let kind = self.services[idx].spec.kind;
            match self.spawn_index(idx) {
                Ok(pid) => {
                    println!("\x1b[32m[  OK  ]\x1b[0m Started {name} (pid {pid})");
                    if kind == ServiceKind::Oneshot {
                        self.wait_oneshot(idx, Duration::from_secs(12));
                    }
                }
                Err(e) => {
                    eprintln!("\x1b[31m[ FAIL ]\x1b[0m Could not start {name}: {e}");
                }
            }
        }
    }

    fn wait_oneshot(&mut self, idx: usize, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Some(child) = self.services[idx].child.as_mut() {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        let code = status.code().unwrap_or(-1);
                        let pid = child.id();
                        self.pid_to_index.remove(&pid);
                        self.services[idx].child = None;
                        self.services[idx].pid = None;
                        self.services[idx].last_exit_code = Some(code);
                        self.services[idx].state = if code == 0 {
                            ServiceState::Completed
                        } else {
                            ServiceState::Failed
                        };
                        return;
                    }
                    Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                    Err(_) => return,
                }
            } else {
                return;
            }
        }
    }

    pub fn spawn_index(&mut self, idx: usize) -> Result<u32, String> {
        let svc = &mut self.services[idx];
        if svc.child.is_some() {
            return Ok(svc.pid.unwrap_or(0));
        }
        if !Path::new(&svc.spec.exec).exists() {
            svc.state = ServiceState::Failed;
            return Err(format!("binary not found: {}", svc.spec.exec));
        }

        let mut cmd = Command::new(&svc.spec.exec);
        cmd.args(&svc.spec.args);
        cmd.env("PATH", "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin");
        cmd.env("NOX_OS", "1");
        for (k, v) in &svc.spec.env {
            cmd.env(k, v);
        }
        if let Some(wd) = &svc.spec.workdir {
            cmd.current_dir(wd);
        }

        if svc.spec.kind == ServiceKind::Tty {
            let tty_path = svc
                .spec
                .tty
                .clone()
                .unwrap_or_else(|| "/dev/console".to_string());
            if !Path::new(&tty_path).exists() {
                svc.state = ServiceState::Disabled;
                return Err(format!("tty device missing: {tty_path}"));
            }
            let tty_clone = tty_path.clone();
            unsafe {
                cmd.pre_exec(move || {
                    libc::setsid();
                    let c_tty = std::ffi::CString::new(tty_clone.as_str()).unwrap();
                    let fd = libc::open(c_tty.as_ptr(), libc::O_RDWR);
                    if fd >= 0 {
                        libc::ioctl(fd, libc::TIOCSCTTY as _, 0);
                        libc::dup2(fd, 0);
                        libc::dup2(fd, 1);
                        libc::dup2(fd, 2);
                        if fd > 2 {
                            libc::close(fd);
                        }
                    }
                    Ok(())
                });
            }
        } else {
            let log_path = format!("{}/{}.log", self.log_dir, svc.spec.name);
            let _ = fs::create_dir_all(&self.log_dir);
            if let Ok(log_file) = OpenOptions::new().create(true).append(true).open(&log_path) {
                if let Ok(err_file) = log_file.try_clone() {
                    cmd.stdin(Stdio::null());
                    cmd.stdout(Stdio::from(log_file));
                    cmd.stderr(Stdio::from(err_file));
                }
            }
            unsafe {
                cmd.pre_exec(|| {
                    libc::setsid();
                    Ok(())
                });
            }
        }

        svc.state = ServiceState::Starting;
        svc.manual_stop = false;
        let child = cmd.spawn().map_err(|e| format!("spawn {}: {e}", svc.spec.exec))?;
        let pid = child.id();
        svc.pid = Some(pid);
        svc.child = Some(child);
        svc.state = ServiceState::Running;
        svc.started_at = Some(Instant::now());
        svc.next_restart_at = None;
        self.pid_to_index.insert(pid, idx);
        Ok(pid)
    }

    pub fn start_by_name(&mut self, name: &str) -> Result<String, String> {
        let Some(idx) = self.services.iter().position(|s| s.spec.name == name) else {
            return Err(format!("unknown service: {name}"));
        };
        let pid = self.spawn_index(idx)?;
        Ok(format!("started {name} (pid {pid})"))
    }

    pub fn stop_by_name(&mut self, name: &str) -> Result<String, String> {
        let Some(idx) = self.services.iter().position(|s| s.spec.name == name) else {
            return Err(format!("unknown service: {name}"));
        };
        self.stop_index(idx);
        Ok(format!("stopped {name}"))
    }

    pub fn restart_by_name(&mut self, name: &str) -> Result<String, String> {
        let Some(idx) = self.services.iter().position(|s| s.spec.name == name) else {
            return Err(format!("unknown service: {name}"));
        };
        self.stop_index(idx);
        let pid = self.spawn_index(idx)?;
        Ok(format!("restarted {name} (pid {pid})"))
    }

    pub fn stop_index(&mut self, idx: usize) {
        let svc = &mut self.services[idx];
        svc.manual_stop = true;
        svc.next_restart_at = None;
        if let Some(mut child) = svc.child.take() {
            let pid = child.id();
            self.pid_to_index.remove(&pid);
            unsafe {
                libc::kill(-(pid as i32), libc::SIGTERM);
                libc::kill(pid as i32, libc::SIGTERM);
            }
            for _ in 0..20 {
                if let Ok(Some(_)) = child.try_wait() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        svc.pid = None;
        svc.state = ServiceState::Stopped;
    }

    pub fn stop_all(&mut self) {
        for idx in (0..self.services.len()).rev() {
            self.stop_index(idx);
        }
    }

    /// Reaps both managed children and any orphaned zombie processes adopted by PID 1.
    pub fn tick(&mut self) {
        // 1. Check managed children via try_wait()
        let now = Instant::now();
        for idx in 0..self.services.len() {
            let exited = if let Some(child) = self.services[idx].child.as_mut() {
                match child.try_wait() {
                    Ok(Some(status)) => Some(status.code().unwrap_or(-1)),
                    _ => None,
                }
            } else {
                None
            };

            if let Some(code) = exited {
                if let Some(pid) = self.services[idx].pid.take() {
                    self.pid_to_index.remove(&pid);
                }
                self.services[idx].child = None;
                self.services[idx].last_exit_code = Some(code);

                let svc = &mut self.services[idx];
                if svc.manual_stop {
                    svc.state = ServiceState::Stopped;
                } else if svc.spec.kind == ServiceKind::Oneshot {
                    svc.state = if code == 0 {
                        ServiceState::Completed
                    } else {
                        ServiceState::Failed
                    };
                } else {
                    let should_restart = match svc.spec.restart {
                        RestartPolicy::Always => true,
                        RestartPolicy::OnFailure => code != 0,
                        RestartPolicy::No => false,
                    };
                    if should_restart {
                        svc.restarts += 1;
                        svc.state = ServiceState::Failed;
                        svc.next_restart_at =
                            Some(now + Duration::from_millis(svc.spec.restart_delay_ms));
                    } else {
                        svc.state = if code == 0 {
                            ServiceState::Stopped
                        } else {
                            ServiceState::Failed
                        };
                    }
                }
            }
        }

        // 2. Reap any orphaned zombie processes adopted by PID 1
        unsafe {
            let mut status: libc::c_int = 0;
            loop {
                let reaped = libc::waitpid(-1, &mut status, libc::WNOHANG);
                if reaped <= 0 {
                    break;
                }
            }
        }

        // 3. Process scheduled restarts
        for idx in 0..self.services.len() {
            if let Some(when) = self.services[idx].next_restart_at {
                if now >= when && !self.services[idx].manual_stop {
                    self.services[idx].next_restart_at = None;
                    let _ = self.spawn_index(idx);
                }
            }
        }
    }

    pub fn statuses(&self) -> Vec<ServiceStatus> {
        self.services.iter().map(|s| s.to_status()).collect()
    }

    pub fn read_logs(&self, name: &str, lines: usize) -> Vec<String> {
        let log_path = format!("{}/{}.log", self.log_dir, name);
        let Ok(content) = fs::read_to_string(&log_path) else {
            return vec![format!("(no logs yet at {log_path})")];
        };
        let all: Vec<String> = content.lines().map(|l| l.to_string()).collect();
        let start = all.len().saturating_sub(lines);
        all[start..].to_vec()
    }
}

#[cfg(unix)]
pub fn default_log_dir() -> String {
    NOX_LOG_DIR.to_string()
}
