use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use crate::db::DownloadSourceKind;

pub const MAX_FRAME_BYTES: usize = 1_048_576;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcCookie {
    pub domain: String,
    #[serde(default)]
    pub include_subdomains: bool,
    pub path: String,
    #[serde(default)]
    pub secure: bool,
    #[serde(default)]
    pub expires_at: u64,
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcSubtitle {
    pub url: String,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcMediaFormat {
    pub id: String,
    pub label: String,
    pub container: String,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<u32>,
    #[serde(default)]
    pub vcodec: Option<String>,
    #[serde(default)]
    pub acodec: Option<String>,
    #[serde(default)]
    pub filesize_bytes: Option<u64>,
    #[serde(default)]
    pub is_audio_only: bool,
    pub yt_dlp_selector: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcPageLink {
    pub url: String,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub ext: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcRequest {
    Ping,
    ShowMain,
    Hello {
        source: String,
        tab_url: Option<String>,
    },
    EnqueueDownload {
        url: String,
        #[serde(default)]
        page_url: Option<String>,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        filename: Option<String>,
        #[serde(default)]
        source_kind: Option<DownloadSourceKind>,
        #[serde(default)]
        format_preset: Option<String>,
        #[serde(default)]
        format_selector: Option<String>,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        #[serde(default)]
        cookies: Vec<IpcCookie>,
        #[serde(default)]
        subtitles: Vec<IpcSubtitle>,
        #[serde(default)]
        one_click: Option<bool>,
    },
    ProbeMedia {
        url: String,
        #[serde(default)]
        page_url: Option<String>,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        #[serde(default)]
        cookies: Vec<IpcCookie>,
    },
    OpenPageLinks {
        page_url: String,
        #[serde(default)]
        page_title: Option<String>,
        #[serde(default)]
        links: Vec<IpcPageLink>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcResponse {
    Pong,
    Ack {
        app: String,
        version: String,
        message: String,
    },
    DownloadAccepted {
        download_id: i64,
        filename: String,
        source_kind: DownloadSourceKind,
    },
    ProbeResult {
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        is_drm: bool,
        #[serde(default)]
        formats: Vec<IpcMediaFormat>,
        #[serde(default)]
        direct_size: Option<u64>,
        #[serde(default)]
        error: Option<String>,
    },
    PageLinksAccepted {
        count: usize,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Error)]
pub enum IpcError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("IPC frame exceeds max size ({0} bytes)")]
    FrameTooLarge(usize),
    #[error("Invalid UTF-8 frame: {0}")]
    InvalidUtf8(#[from] std::string::FromUtf8Error),
    #[error("Windows security error: {0}")]
    Windows(String),
}

fn serialize_frame_bytes<T: Serialize>(value: &T) -> Result<([u8; 4], Vec<u8>), IpcError> {
    let payload = serde_json::to_vec(value)?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(IpcError::FrameTooLarge(payload.len()));
    }
    let len = (payload.len() as u32).to_le_bytes();
    Ok((len, payload))
}

fn decode_frame_bytes<T: DeserializeOwned>(payload: Vec<u8>) -> Result<T, IpcError> {
    let text = String::from_utf8(payload)?;
    Ok(serde_json::from_str(&text)?)
}

pub fn write_frame<W: Write, T: Serialize>(writer: &mut W, value: &T) -> Result<(), IpcError> {
    let (len, payload) = serialize_frame_bytes(value)?;
    writer.write_all(&len)?;
    writer.write_all(&payload)?;
    writer.flush()?;
    Ok(())
}

pub fn read_frame<R: Read, T: DeserializeOwned>(reader: &mut R) -> Result<Option<T>, IpcError> {
    let mut len_buf = [0u8; 4];
    let mut read_so_far = 0usize;
    while read_so_far < 4 {
        let n = reader.read(&mut len_buf[read_so_far..])?;
        if n == 0 {
            if read_so_far == 0 {
                return Ok(None);
            }
            return Err(std::io::Error::new(
                ErrorKind::UnexpectedEof,
                "truncated frame length header",
            )
            .into());
        }
        read_so_far += n;
    }

    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(IpcError::FrameTooLarge(len));
    }

    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    decode_frame_bytes(payload).map(Some)
}

pub async fn write_frame_async<W: AsyncWrite + Unpin, T: Serialize>(
    writer: &mut W,
    value: &T,
) -> Result<(), IpcError> {
    let (len, payload) = serialize_frame_bytes(value)?;
    writer.write_all(&len).await?;
    writer.write_all(&payload).await?;
    writer.flush().await?;
    Ok(())
}

pub async fn read_frame_async<R: AsyncRead + Unpin, T: DeserializeOwned>(
    reader: &mut R,
) -> Result<Option<T>, IpcError> {
    let mut len_buf = [0u8; 4];
    let mut read_so_far = 0usize;
    while read_so_far < 4 {
        let n = reader.read(&mut len_buf[read_so_far..]).await?;
        if n == 0 {
            if read_so_far == 0 {
                return Ok(None);
            }
            return Err(std::io::Error::new(
                ErrorKind::UnexpectedEof,
                "truncated frame length header",
            )
            .into());
        }
        read_so_far += n;
    }

    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(IpcError::FrameTooLarge(len));
    }

    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;
    decode_frame_bytes(payload).map(Some)
}

pub fn pipe_name_for_sid(sid: &str) -> String {
    format!(r"\\.\pipe\hmdm-ipc-{sid}")
}

pub fn current_user_sid() -> Result<String, IpcError> {
    // SAFETY: Win32 token and SID APIs operate on valid owned handles and buffers.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
            .map_err(|e| IpcError::Windows(format!("OpenProcessToken failed: {e}")))?;

        let res = (|| {
            let mut needed = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
            if needed == 0 {
                return Err(IpcError::Windows(
                    "GetTokenInformation returned zero size".to_string(),
                ));
            }

            let mut buf = vec![0u8; needed as usize];
            GetTokenInformation(
                token,
                TokenUser,
                Some(buf.as_mut_ptr().cast()),
                needed,
                &mut needed,
            )
            .map_err(|e| IpcError::Windows(format!("GetTokenInformation failed: {e}")))?;

            let token_user = &*(buf.as_ptr().cast::<TOKEN_USER>());
            let mut sid_pwstr = PWSTR::null();
            ConvertSidToStringSidW(token_user.User.Sid, &mut sid_pwstr)
                .map_err(|e| IpcError::Windows(format!("ConvertSidToStringSidW failed: {e}")))?;

            let sid_str = sid_pwstr
                .to_string()
                .map_err(|e| IpcError::Windows(format!("SID UTF-16 decode failed: {e}")));
            let _ = LocalFree(HLOCAL(sid_pwstr.0.cast()));
            sid_str
        })();

        let _ = CloseHandle(token);
        res
    }
}

pub fn current_user_pipe_name() -> Result<String, IpcError> {
    let sid = current_user_sid()?;
    Ok(pipe_name_for_sid(&sid))
}

pub fn resolve_pipe_name() -> Result<String, IpcError> {
    #[cfg(debug_assertions)]
    if let Some(override_name) = std::env::var_os("HMDM_PIPE_NAME") {
        if !override_name.is_empty() {
            return Ok(override_name.to_string_lossy().into_owned());
        }
    }
    current_user_pipe_name()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn round_trip_hello_request_with_arabic_text() {
        let req = IpcRequest::Hello {
            source: "browser-mv3".to_string(),
            tab_url: Some("https://example.com/فيلم-هاني-منسي".to_string()),
        };
        let mut buf = Vec::new();
        write_frame(&mut buf, &req).expect("write_frame");
        let mut cursor = Cursor::new(buf);
        let decoded: Option<IpcRequest> = read_frame(&mut cursor).expect("read_frame");
        assert_eq!(decoded, Some(req));
    }

    #[test]
    fn round_trip_ack_response() {
        let resp = IpcResponse::Ack {
            app: "HMDM".to_string(),
            version: "0.1.0".to_string(),
            message: "أهلاً من هاني منسي داونلود مانجر".to_string(),
        };
        let mut buf = Vec::new();
        write_frame(&mut buf, &resp).expect("write_frame");
        let mut cursor = Cursor::new(buf);
        let decoded: Option<IpcResponse> = read_frame(&mut cursor).expect("read_frame");
        assert_eq!(decoded, Some(resp));
    }

    #[test]
    fn read_frame_returns_none_on_clean_eof() {
        let mut cursor = Cursor::new(Vec::<u8>::new());
        let decoded: Option<IpcRequest> = read_frame(&mut cursor).expect("clean eof");
        assert_eq!(decoded, None);
    }

    #[test]
    fn read_frame_rejects_oversized_length() {
        let oversized = ((MAX_FRAME_BYTES + 1) as u32).to_le_bytes();
        let mut cursor = Cursor::new(oversized.to_vec());
        let err = read_frame::<_, IpcRequest>(&mut cursor).expect_err("must reject > 1MB");
        assert!(matches!(err, IpcError::FrameTooLarge(_)));
    }

    #[test]
    fn pipe_name_formats_expected_prefix() {
        assert_eq!(
            pipe_name_for_sid("S-1-5-21-123"),
            r"\\.\pipe\hmdm-ipc-S-1-5-21-123"
        );
    }

    #[test]
    fn current_user_pipe_name_uses_windows_sid() {
        let name = current_user_pipe_name().expect("windows user pipe");
        assert!(
            name.starts_with(r"\\.\pipe\hmdm-ipc-S-1-"),
            "unexpected pipe name: {name}"
        );
    }

    #[test]
    fn round_trip_show_main_request() {
        let req = IpcRequest::ShowMain;
        let mut buf = Vec::new();
        write_frame(&mut buf, &req).expect("write_frame");
        let mut cursor = Cursor::new(buf);
        let decoded: Option<IpcRequest> = read_frame(&mut cursor).expect("read_frame");
        assert_eq!(decoded, Some(req));
    }

    #[test]
    fn resolve_pipe_name_uses_debug_override_when_set() {
        let custom = r"\\.\pipe\hmdm-ipc-unit-override";
        std::env::set_var("HMDM_PIPE_NAME", custom);
        let resolved = resolve_pipe_name().expect("resolve_pipe_name");
        std::env::remove_var("HMDM_PIPE_NAME");
        assert_eq!(resolved, custom);

        let fallback = resolve_pipe_name().expect("fallback resolve_pipe_name");
        assert!(fallback.starts_with(r"\\.\pipe\hmdm-ipc-S-1-"));
    }

    #[test]
    fn round_trip_probe_media_and_page_links_ipc_variants() {
        let probe_req = IpcRequest::ProbeMedia {
            url: "https://www.youtube.com/watch?v=abc".to_string(),
            page_url: Some("https://www.youtube.com/watch?v=abc".to_string()),
            headers: BTreeMap::from([("Referer".to_string(), "https://youtube.com".to_string())]),
            cookies: vec![],
        };
        let mut buf = Vec::new();
        write_frame(&mut buf, &probe_req).expect("write probe_req");
        let decoded: Option<IpcRequest> = read_frame(&mut Cursor::new(buf)).expect("read probe");
        assert_eq!(decoded, Some(probe_req));

        let probe_resp = IpcResponse::ProbeResult {
            title: Some("فيلم تجريبي".to_string()),
            is_drm: false,
            formats: vec![IpcMediaFormat {
                id: "299+140".to_string(),
                label: "1080p 60fps MP4 (H.264)".to_string(),
                container: "mp4".to_string(),
                height: Some(1080),
                fps: Some(60),
                vcodec: Some("avc1".to_string()),
                acodec: Some("mp4a".to_string()),
                filesize_bytes: Some(128_000_000),
                is_audio_only: false,
                yt_dlp_selector: "299+140/best".to_string(),
            }],
            direct_size: None,
            error: None,
        };
        let mut rbuf = Vec::new();
        write_frame(&mut rbuf, &probe_resp).expect("write probe_resp");
        let rdecoded: Option<IpcResponse> =
            read_frame(&mut Cursor::new(rbuf)).expect("read probe_resp");
        assert_eq!(rdecoded, Some(probe_resp));

        let links_req = IpcRequest::OpenPageLinks {
            page_url: "https://example.com/gallery".to_string(),
            page_title: Some("Gallery".to_string()),
            links: vec![IpcPageLink {
                url: "https://example.com/file.pdf".to_string(),
                filename: Some("file.pdf".to_string()),
                text: Some("Download PDF".to_string()),
                tag: Some("a".to_string()),
                ext: Some("pdf".to_string()),
            }],
        };
        let mut lbuf = Vec::new();
        write_frame(&mut lbuf, &links_req).expect("write links_req");
        let ldecoded: Option<IpcRequest> =
            read_frame(&mut Cursor::new(lbuf)).expect("read links_req");
        assert_eq!(ldecoded, Some(links_req));

        let links_resp = IpcResponse::PageLinksAccepted { count: 1 };
        let mut lrbuf = Vec::new();
        write_frame(&mut lrbuf, &links_resp).expect("write links_resp");
        let lrdecoded: Option<IpcResponse> =
            read_frame(&mut Cursor::new(lrbuf)).expect("read links_resp");
        assert_eq!(lrdecoded, Some(links_resp));

        // Legacy EnqueueDownload JSON without `format_selector` still deserializes.
        let legacy: IpcRequest = serde_json::from_str(
            r#"{"type":"enqueue_download","url":"https://cdn.example.com/a.zip"}"#,
        )
        .expect("legacy enqueue json");
        assert!(matches!(
            legacy,
            IpcRequest::EnqueueDownload {
                format_selector: None,
                ..
            }
        ));
    }
}
