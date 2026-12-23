use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
use tokio::sync::watch;
use windows::core::HSTRING;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};

use crate::ipc::{
    current_user_sid, read_frame_async, write_frame_async, IpcError, IpcRequest, IpcResponse,
};

/// Default client read timeout on the Windows Named Pipe (35s so `ProbeMedia` never times out
/// prematurely while `yt-dlp` probes formats).
pub const DEFAULT_PIPE_READ_TIMEOUT: Duration = Duration::from_secs(35);

struct PipeSecurity {
    sd: PSECURITY_DESCRIPTOR,
}

impl PipeSecurity {
    fn current_user_only() -> Result<Self, IpcError> {
        let sid = current_user_sid()?;
        let sddl = format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)");
        let wide = HSTRING::from(sddl);
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: wide is valid null-terminated UTF-16 and sd receives LocalAlloc buffer.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &wide,
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
            .map_err(|e| IpcError::Windows(format!("SDDL creation failed: {e}")))?;
        }
        Ok(Self { sd })
    }
}

impl Drop for PipeSecurity {
    fn drop(&mut self) {
        if !self.sd.0.is_null() {
            // SAFETY: sd was allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
            unsafe {
                let _ = LocalFree(HLOCAL(self.sd.0));
            }
        }
    }
}

fn create_pipe_instance(pipe_name: &str, first: bool) -> Result<NamedPipeServer, IpcError> {
    let sec = PipeSecurity::current_user_only()?;
    let mut sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sec.sd.0,
        bInheritHandle: false.into(),
    };

    let mut opts = ServerOptions::new();
    opts.first_pipe_instance(first)
        .reject_remote_clients(true)
        .access_inbound(true)
        .access_outbound(true);

    // SAFETY: sa points to a valid SECURITY_ATTRIBUTES with valid PSECURITY_DESCRIPTOR for this call.
    let server = unsafe {
        opts.create_with_security_attributes_raw(
            pipe_name,
            (&mut sa as *mut SECURITY_ATTRIBUTES).cast(),
        )?
    };
    Ok(server)
}

pub struct PipeServer {
    pipe_name: String,
    shutdown_tx: watch::Sender<bool>,
}

impl PipeServer {
    pub fn start<F>(pipe_name: String, handler: F) -> Result<Self, IpcError>
    where
        F: Fn(IpcRequest) -> IpcResponse + Send + Sync + 'static,
    {
        let handler = Arc::new(handler);
        Self::start_async(pipe_name, move |req| {
            let h = Arc::clone(&handler);
            async move { h(req) }
        })
    }

    pub fn start_async<F, Fut>(pipe_name: String, handler: F) -> Result<Self, IpcError>
    where
        F: Fn(IpcRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = IpcResponse> + Send + 'static,
    {
        let mut current_server = create_pipe_instance(&pipe_name, true)?;
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let handler = Arc::new(handler);
        let task_pipe_name = pipe_name.clone();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    res = current_server.connect() => {
                        match res {
                            Ok(()) => {
                                let conn = current_server;
                                match create_pipe_instance(&task_pipe_name, false) {
                                    Ok(next_server) => current_server = next_server,
                                    Err(err) => {
                                        eprintln!("HMDM pipe recreation failed: {err}");
                                        break;
                                    }
                                }
                                let h = Arc::clone(&handler);
                                tokio::spawn(async move {
                                    handle_connection_async(conn, h).await;
                                });
                            }
                            Err(err) => {
                                eprintln!("HMDM pipe connect error: {err}");
                                break;
                            }
                        }
                    }
                }
            }
        });

        Ok(Self {
            pipe_name,
            shutdown_tx,
        })
    }

    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }

    pub fn stop(&self) {
        let _ = self.shutdown_tx.send(true);
    }
}

async fn handle_connection_async<F, Fut>(mut conn: NamedPipeServer, handler: Arc<F>)
where
    F: Fn(IpcRequest) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = IpcResponse> + Send + 'static,
{
    loop {
        match read_frame_async::<_, IpcRequest>(&mut conn).await {
            Ok(Some(req)) => {
                let resp = handler(req).await;
                if let Err(err) = write_frame_async(&mut conn, &resp).await {
                    eprintln!("HMDM pipe write failed: {err}");
                    break;
                }
            }
            Ok(None) => break,
            Err(err) => {
                let err_resp = IpcResponse::Error {
                    message: err.to_string(),
                };
                let _ = write_frame_async(&mut conn, &err_resp).await;
                break;
            }
        }
    }
}

pub async fn send_pipe_request_with_timeout(
    pipe_name: &str,
    request: &IpcRequest,
    read_timeout: Duration,
) -> Result<IpcResponse, IpcError> {
    const ERROR_PIPE_BUSY: i32 = 231;
    let mut attempts = 0u32;
    let mut client = loop {
        match ClientOptions::new().open(pipe_name) {
            Ok(c) => break c,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempts < 20 => {
                attempts += 1;
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            Err(e) => return Err(e.into()),
        }
    };

    write_frame_async(&mut client, request).await?;
    let read_res = tokio::time::timeout(
        read_timeout,
        read_frame_async::<_, IpcResponse>(&mut client),
    )
    .await;
    match read_res {
        Ok(Ok(Some(resp))) => Ok(resp),
        Ok(Ok(None)) => Err(IpcError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "pipe closed before response",
        ))),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(IpcError::Io(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("pipe response timed out after {}s", read_timeout.as_secs()),
        ))),
    }
}

pub async fn send_pipe_request(
    pipe_name: &str,
    request: &IpcRequest,
) -> Result<IpcResponse, IpcError> {
    send_pipe_request_with_timeout(pipe_name, request, DEFAULT_PIPE_READ_TIMEOUT).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{IpcMediaFormat, IpcPageLink};

    #[tokio::test]
    async fn pipe_server_handles_ping_and_arabic_hello() {
        let pipe_name = format!(r"\\.\pipe\hmdm-ipc-test-{}", std::process::id());
        let server = PipeServer::start(pipe_name.clone(), |req| match req {
            IpcRequest::Ping | IpcRequest::ShowMain => IpcResponse::Pong,
            IpcRequest::Hello { source, .. } => IpcResponse::Ack {
                app: "HMDM".to_string(),
                version: "0.1.0".to_string(),
                message: format!("connected from {source}"),
            },
            _ => IpcResponse::Error {
                message: "unused in unit test".to_string(),
            },
        })
        .expect("start pipe server");

        let pong = send_pipe_request(&pipe_name, &IpcRequest::Ping)
            .await
            .expect("send ping");
        assert_eq!(pong, IpcResponse::Pong);

        let ack = send_pipe_request(
            &pipe_name,
            &IpcRequest::Hello {
                source: "browser-mv3".to_string(),
                tab_url: Some("https://example.com/فيلم".to_string()),
            },
        )
        .await
        .expect("send hello");

        assert_eq!(
            ack,
            IpcResponse::Ack {
                app: "HMDM".to_string(),
                version: "0.1.0".to_string(),
                message: "connected from browser-mv3".to_string(),
            }
        );

        server.stop();
    }

    #[tokio::test]
    async fn pipe_server_start_async_handles_probe_and_timeout() {
        let pipe_name = format!(r"\\.\pipe\hmdm-ipc-async-test-{}", std::process::id());
        let server = PipeServer::start_async(pipe_name.clone(), |req| async move {
            match req {
                IpcRequest::ProbeMedia { url, .. } => {
                    tokio::time::sleep(Duration::from_millis(40)).await;
                    IpcResponse::ProbeResult {
                        title: Some(format!("Probed {url}")),
                        is_drm: false,
                        formats: vec![IpcMediaFormat {
                            id: "22".to_string(),
                            label: "720p MP4".to_string(),
                            container: "mp4".to_string(),
                            height: Some(720),
                            fps: Some(30),
                            vcodec: Some("avc1".to_string()),
                            acodec: Some("mp4a".to_string()),
                            filesize_bytes: Some(10_000_000),
                            is_audio_only: false,
                            yt_dlp_selector: "22/best".to_string(),
                        }],
                        direct_size: None,
                        error: None,
                    }
                }
                IpcRequest::OpenPageLinks { links, .. } => {
                    IpcResponse::PageLinksAccepted { count: links.len() }
                }
                IpcRequest::Ping => {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    IpcResponse::Pong
                }
                _ => IpcResponse::Pong,
            }
        })
        .expect("start_async pipe server");

        let probe = send_pipe_request(
            &pipe_name,
            &IpcRequest::ProbeMedia {
                url: "https://example.com/watch".to_string(),
                page_url: None,
                headers: Default::default(),
                cookies: vec![],
            },
        )
        .await
        .expect("probe over async pipe");
        assert!(matches!(
            probe,
            IpcResponse::ProbeResult { ref formats, is_drm: false, .. } if formats.len() == 1
        ));

        let links_resp = send_pipe_request(
            &pipe_name,
            &IpcRequest::OpenPageLinks {
                page_url: "https://example.com".to_string(),
                page_title: None,
                links: vec![IpcPageLink {
                    url: "https://example.com/a.zip".to_string(),
                    filename: None,
                    text: None,
                    tag: None,
                    ext: Some("zip".to_string()),
                }],
            },
        )
        .await
        .expect("open page links");
        assert_eq!(links_resp, IpcResponse::PageLinksAccepted { count: 1 });

        // Verify read timeout triggers when handler exceeds client timeout.
        let timeout_err = send_pipe_request_with_timeout(
            &pipe_name,
            &IpcRequest::Ping,
            Duration::from_millis(50),
        )
        .await
        .expect_err("must time out");
        assert!(matches!(
            timeout_err,
            IpcError::Io(ref e) if e.kind() == std::io::ErrorKind::TimedOut
        ));

        server.stop();
    }
}
