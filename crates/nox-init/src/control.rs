#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::sync::mpsc::{self, Receiver, Sender};

#[cfg(unix)]
use nox_core::ipc::{IpcRequest, IpcResponse};

#[cfg(unix)]
pub struct ControlMessage {
    pub req: IpcRequest,
    pub reply_tx: Sender<IpcResponse>,
}

#[cfg(unix)]
pub fn start_ipc_server(socket_path: &str) -> Result<Receiver<ControlMessage>, String> {
    if let Some(parent) = Path::new(socket_path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::remove_file(socket_path);
    let listener = UnixListener::bind(socket_path)
        .map_err(|e| format!("bind IPC socket {socket_path}: {e}"))?;
    let _ = fs::set_permissions(socket_path, fs::Permissions::from_mode(0o666));

    let (tx, rx) = mpsc::channel::<ControlMessage>();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let tx_clone = tx.clone();
            std::thread::spawn(move || handle_client(stream, tx_clone));
        }
    });
    Ok(rx)
}

#[cfg(unix)]
fn handle_client(mut stream: UnixStream, tx: Sender<ControlMessage>) {
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
        return;
    }

    let response = match serde_json::from_str::<IpcRequest>(&line) {
        Ok(req) => {
            let (reply_tx, reply_rx) = mpsc::channel();
            if tx.send(ControlMessage { req, reply_tx }).is_ok() {
                reply_rx.recv().unwrap_or(IpcResponse::Error {
                    message: "supervisor unavailable".into(),
                })
            } else {
                IpcResponse::Error {
                    message: "supervisor channel closed".into(),
                }
            }
        }
        Err(e) => IpcResponse::Error {
            message: format!("invalid request: {e}"),
        },
    };

    if let Ok(mut out) = serde_json::to_string(&response) {
        out.push('\n');
        let _ = stream.write_all(out.as_bytes());
        let _ = stream.flush();
    }
}
