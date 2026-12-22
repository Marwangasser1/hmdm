use std::io::{self, ErrorKind};
use std::time::Duration;

use core_engine::ipc::{read_frame, resolve_pipe_name, write_frame, IpcRequest, IpcResponse};
use core_engine::pipe::{send_pipe_request_with_timeout, DEFAULT_PIPE_READ_TIMEOUT};
use nmh_bridge::{resolve_app_exe, spawn_detached_breakaway};

/// Extracts an optional `request_id` field from an incoming JSON frame while deserializing `IpcRequest`.
fn parse_incoming_frame(val: serde_json::Value) -> (Option<String>, Result<IpcRequest, String>) {
    let request_id = val
        .get("request_id")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let parsed = serde_json::from_value::<IpcRequest>(val).map_err(|e| e.to_string());
    (request_id, parsed)
}

/// Serializes `IpcResponse` and re-attaches `request_id` when present so concurrent callers correlate accurately.
fn serialize_outgoing_frame(resp: &IpcResponse, request_id: Option<&str>) -> serde_json::Value {
    let mut out = serde_json::to_value(resp).unwrap_or_else(|e| {
        serde_json::json!({
            "type": "error",
            "message": format!("response serialization failed: {e}")
        })
    });
    if let (Some(id), Some(obj)) = (request_id, out.as_object_mut()) {
        obj.insert(
            "request_id".to_string(),
            serde_json::Value::String(id.to_string()),
        );
    }
    out
}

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

    // 200 * 100ms = 20s wake budget so cold Tauri + WebView2 + Defender startup never drops uploads.
    for _ in 0..200 {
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
        match read_frame::<_, serde_json::Value>(&mut stdin_lock) {
            Ok(Some(raw_val)) => {
                let (request_id, parsed_req) = parse_incoming_frame(raw_val);
                let resp = match parsed_req {
                    Ok(req) => forward_with_auto_wake(&pipe_name, &req).await,
                    Err(err_msg) => IpcResponse::Error { message: err_msg },
                };
                let out_val = serialize_outgoing_frame(&resp, request_id.as_deref());
                if let Err(err) = write_frame(&mut stdout_lock, &out_val) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_id_round_trips_on_pong_and_error_and_is_optional() {
        let with_id = serde_json::json!({ "type": "ping", "request_id": "req_42" });
        let (rid, req) = parse_incoming_frame(with_id);
        assert_eq!(rid.as_deref(), Some("req_42"));
        assert!(matches!(req, Ok(IpcRequest::Ping)));

        let pong_out = serialize_outgoing_frame(&IpcResponse::Pong, rid.as_deref());
        assert_eq!(pong_out["type"], "pong");
        assert_eq!(pong_out["request_id"], "req_42");

        let err_out = serialize_outgoing_frame(
            &IpcResponse::Error {
                message: "boom".to_string(),
            },
            Some("req_99"),
        );
        assert_eq!(err_out["type"], "error");
        assert_eq!(err_out["request_id"], "req_99");

        let without_id = serde_json::json!({ "type": "ping" });
        let (rid2, req2) = parse_incoming_frame(without_id);
        assert_eq!(rid2, None);
        assert!(matches!(req2, Ok(IpcRequest::Ping)));
        let pong_no_id = serialize_outgoing_frame(&IpcResponse::Pong, None);
        assert!(pong_no_id.get("request_id").is_none());
    }
}
