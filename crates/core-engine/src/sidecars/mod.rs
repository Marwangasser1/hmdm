pub mod fast_video;
pub mod ffmpeg_tools;
pub mod m3u8dl;
pub mod yt_dlp;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::job_object::JobError;
use crate::proxy::ProxyError;
use crate::security::SecurityError;
use crate::tools::ToolError;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SidecarProgress {
    pub percent: f64,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bytes_per_sec: Option<f64>,
    pub eta_seconds: Option<u64>,
}

#[derive(Debug, Error)]
pub enum SidecarError {
    #[error("Security check failed: {0}")]
    Security(#[from] SecurityError),
    #[error("Proxy configuration failed: {0}")]
    Proxy(#[from] ProxyError),
    #[error("Job Object error: {0}")]
    Job(#[from] JobError),
    #[error("Tool verification failed: {0}")]
    Tools(#[from] ToolError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Video probe failed: {0}")]
    ProbeFailed(String),
    #[error("Invalid HTTP header rejected: {0}")]
    InvalidHeader(String),
    #[error("Missing required sidecar binary: {0}")]
    MissingBinary(String),
    #[error("Sidecar process cancelled")]
    Cancelled,
    #[error("Sidecar process failed: {0}")]
    ProcessFailed(String),
}

pub fn strip_ansi_codes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn validate_http_header(name: &str, value: &str) -> Result<(String, String), SidecarError> {
    let clean_name = name.trim();
    if clean_name.is_empty()
        || clean_name.contains([':', '\r', '\n', '\0'])
        || clean_name.chars().any(char::is_control)
    {
        return Err(SidecarError::InvalidHeader(name.to_string()));
    }
    if value.contains(['\r', '\n', '\0']) || value.chars().any(char::is_control) {
        return Err(SidecarError::InvalidHeader(clean_name.to_string()));
    }
    Ok((clean_name.to_string(), value.trim().to_string()))
}
