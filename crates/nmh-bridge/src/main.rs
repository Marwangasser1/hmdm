use std::io::{self, ErrorKind};
use std::time::Duration;

use core_engine::ipc::{read_frame, resolve_pipe_name, write_frame, IpcRequest, IpcResponse};
use core_engine::pipe::{send_pipe_request_with_timeout, DEFAULT_PIPE_READ_TIMEOUT};
use nmh_bridge::{resolve_app_exe, spawn_detached_breakaway};

async fn forward_with_auto_wake(pipe_name: &str, req: &IpcRequest) -> IpcResponse {
    match send_pipe_request_with_timeout(pipe_name, req, DEFAULT_PIPE_READ_TIMEOUT).await {
        Ok(resp) => return resp,
        Err(core_engine::ipc::IpcError::Io(e)) if e.kind() == ErrorKind::NotFound => {}
        Err(err) => {
            return IpcResponse::Error {
                message: format!("IPC connection failed: {err}"),
            };
        }
    }

    let current_exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            return IpcResponse::Error {
                message: format!("Cannot resolve current exe: {e}"),
            };
        }
    };
    let app_exe = resolve_app_exe(&current_exe);
    let wake_args: &[&str] = match req {
        IpcRequest::Ping
        | IpcRequest::ProbeMedia { .. }
        | IpcRequest::SaveBlobChunk { .. }
        | IpcRequest::EnqueueDownload {
            one_click: Some(true),
            ..
        } => &["--minimized"],
        _ => &[],
    };
    if let Err(err) = spawn_detached_breakaway(&app_exe, wake_args) {
        return IpcResponse::Error {
            message: format!("Failed to launch {}: {err}", app_exe.display()),
        };
    }

    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        match send_pipe_request_with_timeout(pipe_name, req, DEFAULT_PIPE_READ_TIMEOUT).await {
            Ok(resp) => return resp,
            Err(core_engine::ipc::IpcError::Io(e)) if e.kind() == ErrorKind::NotFound => continue,
            Err(err) => {
                return IpcResponse::Error {
                    message: format!("IPC connection failed after wake: {err}"),
                };
            }
        }
    }

    IpcResponse::Error {
        message: "Timed out waiting for hmdm.exe Named Pipe".to_string(),
    }
}

#[tokio::main]
async fn main() {
    let pipe_name = match resolve_pipe_name() {
        Ok(name) => name,
        Err(err) => {
            eprintln!("hmdm-nmh: failed to compute pipe name: {err}");
            return;
        }
    };

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut stdin_lock = stdin.lock();
    let mut stdout_lock = stdout.lock();

    loop {
        match read_frame::<_, IpcRequest>(&mut stdin_lock) {
            Ok(Some(req)) => {
                let resp = forward_with_auto_wake(&pipe_name, &req).await;
                if let Err(err) = write_frame(&mut stdout_lock, &resp) {
                    eprintln!("hmdm-nmh: failed to write stdout frame: {err}");
                    break;
                }
            }
            Ok(None) => break,
            Err(err) => {
                let err_resp = IpcResponse::Error {
                    message: err.to_string(),
                };
                let _ = write_frame(&mut stdout_lock, &err_resp);
                break;
            }
        }
    }
}
