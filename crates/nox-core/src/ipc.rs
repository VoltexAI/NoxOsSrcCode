use serde::{Deserialize, Serialize};

use crate::service::ServiceStatus;
use crate::NOX_SOCKET_PATH;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
pub enum IpcRequest {
    Ping,
    ListServices,
    StartService { name: String },
    StopService { name: String },
    RestartService { name: String },
    ServiceLogs { name: String, lines: usize },
    Poweroff,
    Reboot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum IpcResponse {
    Pong {
        pid: u32,
        uptime_secs: u64,
        version: String,
    },
    Services {
        services: Vec<ServiceStatus>,
    },
    Ok {
        message: String,
    },
    Logs {
        name: String,
        lines: Vec<String>,
    },
    Error {
        message: String,
    },
}

#[cfg(unix)]
pub fn send_request(req: &IpcRequest) -> Result<IpcResponse, String> {
    send_request_to(NOX_SOCKET_PATH, req)
}

#[cfg(unix)]
pub fn send_request_to(socket_path: &str, req: &IpcRequest) -> Result<IpcResponse, String> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    let mut stream = UnixStream::connect(socket_path)
        .map_err(|e| format!("cannot connect to nox-init at {socket_path}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let mut payload = serde_json::to_string(req).map_err(|e| format!("encode request: {e}"))?;
    payload.push('\n');
    stream
        .write_all(payload.as_bytes())
        .map_err(|e| format!("write socket: {e}"))?;
    let _ = stream.flush();

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("read response: {e}"))?;
    if line.trim().is_empty() {
        return Err("empty response from nox-init".into());
    }
    serde_json::from_str(&line).map_err(|e| format!("decode response: {e}"))
}

#[cfg(not(unix))]
pub fn send_request(_req: &IpcRequest) -> Result<IpcResponse, String> {
    Err(format!("IPC socket {NOX_SOCKET_PATH} is only available inside Linux / Nox OS"))
}
