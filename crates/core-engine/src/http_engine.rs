use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use percent_encoding::percent_decode_str;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, RANGE};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use crate::content_safety::{check_masquerading_filename, check_url_safety, ContentSafetyDecision};
use crate::db::{
    merge_intervals, total_interval_bytes, Database, DbError, DownloadSourceKind, DownloadStatus,
    SegmentInput, SegmentRecord, SegmentState,
};
use crate::motw::apply_mark_of_the_web;
use crate::mp4_check::is_mp4_fragment_only;
use crate::preflight::{
    check_disk_preflight, disable_ntfs_sparse, enable_ntfs_sparse, PreflightError,
    SleepInhibitorGuard,
};
use crate::proxy::ProxyConfig;
use crate::sanitize::{parse_content_disposition_filename, sanitize_filename, MAX_FULL_PATH_UTF16};
use crate::security::{validate_download_url, SecurityError};
use crate::tools::{build_platform_http_client_with_options, HttpClientOptions, ToolError};

pub const DEFAULT_STATIC_SEGMENTS: usize = 16;
pub const MAX_STATIC_SEGMENTS: usize = 32;
pub const INITIAL_RAMP_WORKERS: usize = 4;
/// Per-worker throughput threshold above which we require a longer ETA before opening extra connections.
pub const FAST_WORKER_BPS_THRESHOLD: f64 = 350.0 * 1024.0;
pub const MIN_SPLIT_BYTES: u64 = 256 * 1024;
/// A live segment is only split in half when at least this many bytes remain unclaimed.
pub const MIN_DYNAMIC_SPLIT_REMAINING: u64 = 512 * 1024;
/// Lower floor used for ETA-gated splitting of measured slow/lossy segments.
pub const MIN_ETA_SPLIT_REMAINING: u64 = 128 * 1024;
/// Tails smaller than this are never taken over (not worth a new connection).
pub const TAIL_TAKEOVER_MIN_REMAINING: u64 = 64 * 1024;
/// A segment whose owner received no bytes for this long is considered stalled.
pub const TAIL_TAKEOVER_STALL: Duration = Duration::from_secs(2);
pub const TAIL_TAKEOVER_MIN_ETA_SECS: f64 = 4.0;
pub const WRITE_BATCH_BYTES: usize = 256 * 1024;
pub const WRITE_BATCH_FAST_BYTES: usize = 1024 * 1024;
pub const WRITE_BATCH_ULTRA_BYTES: usize = 2 * 1024 * 1024;
pub const WRITE_FLUSH_INTERVAL: Duration = Duration::from_millis(200);
pub const LEASE_TARGET_SECS: f64 = 10.0;
pub const DEFAULT_MIN_LEASE_BYTES: u64 = 1024 * 1024;
pub const DEFAULT_MAX_LEASE_BYTES: u64 = 256 * 1024 * 1024;
pub const GOOGLEVIDEO_MAX_LEASE_BYTES: u64 = 10 * 1024 * 1024;
pub const THROTTLED_HOST_MAX_LEASE_BYTES: u64 = 32 * 1024 * 1024;
pub const RESUME_REWIND_BYTES: u64 = 65_536;
pub const DEFAULT_CHECKPOINT_INTERVAL_MS: u64 = 2_500;
pub const PART_FILE_EXTENSION: &str = ".hmdm.part";
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
pub const DEFAULT_RESPONSE_HEADER_TIMEOUT: Duration = Duration::from_secs(120);
pub const APP_FALLBACK_USER_AGENT: &str = "HMDM/0.3.0 (Windows NT 10.0; Win64; x64)";

/// How often an idle (waiting-for-bytes) worker re-checks whether it still owns its segment.
const OWNERSHIP_POLL_INTERVAL: Duration = Duration::from_millis(250);
const SPEED_EMA_ALPHA: f64 = 0.3;
/// A peer counts as "actively succeeding" if it received bytes within this window.
const DEGRADE_PEER_RECENCY: Duration = Duration::from_secs(5);
const PROBE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone)]
pub struct HttpEngineConfig {
    pub segment_count: usize,
    pub checkpoint_interval: Duration,
    pub max_retries: usize,
    pub initial_backoff: Duration,
    pub max_retry_after: Duration,
    pub request_timeout: Duration,
    /// Timeout waiting for response headers on `send()` (default 120s for Debrid / slow cloud prep).
    pub response_header_timeout: Duration,
    pub allow_insecure_loopback: bool,
    /// When `Some(chunk)`, every ranged GET asks for at most `chunk` bytes and the worker
    /// loops to the next chunk (defeats per-request throttling, e.g. `googlevideo.com`).
    pub max_request_chunk_bytes: Option<u64>,
    /// Shared token-bucket limit across all connections of this download (`None`/`0` = off).
    pub speed_limit_bps: Option<u64>,
    /// When `true`, an initial request with custom headers returning 403/406/400 retries once
    /// with the HMDM desktop User-Agent and without `Sec-Fetch-*` headers.
    pub ua_fallback_retry: bool,
    /// When `true`, forces 64 KB byte-overlap verification when resuming from a refreshed URL.
    pub refresh_resume: bool,
    /// When `false` (default), a normal resume mismatch or HTTP 416 preserves `.hmdm.part`
    /// and sets `NeedsRefresh` (`SERVER_CHANGED`) instead of truncating partial progress.
    pub allow_restart_on_validator_change: bool,
    /// Optional proxy configuration for this download (`None` uses default system resolution).
    pub proxy: Option<ProxyConfig>,
    /// Optional HTTP/2 multiplexing (`false` by default to preserve HTTP/1.1 multi-connection throughput).
    pub enable_http2: bool,
}

impl Default for HttpEngineConfig {
    fn default() -> Self {
        Self {
            segment_count: DEFAULT_STATIC_SEGMENTS,
            checkpoint_interval: Duration::from_millis(DEFAULT_CHECKPOINT_INTERVAL_MS),
            max_retries: 4,
            initial_backoff: Duration::from_millis(500),
            max_retry_after: Duration::from_secs(30),
            request_timeout: Duration::from_secs(60),
            response_header_timeout: DEFAULT_RESPONSE_HEADER_TIMEOUT,
            allow_insecure_loopback: false,
            max_request_chunk_bytes: None,
            speed_limit_bps: None,
            ua_fallback_retry: true,
            refresh_resume: false,
            allow_restart_on_validator_change: false,
            proxy: None,
            enable_http2: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HttpDownloadRequest {
    pub download_id: i64,
    pub url: String,
    pub referrer_url: Option<String>,
    pub save_path: PathBuf,
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeInfo {
    pub final_url: String,
    pub total_bytes: Option<u64>,
    pub supports_range: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HttpProgressEvent {
    pub download_id: i64,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bytes_per_sec: f64,
    pub eta_seconds: Option<u64>,
    pub segments: Vec<SegmentInput>,
    /// Live per-connection speed (bytes/s), ordered exactly like `segments`.
    pub segment_speeds: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpDownloadOutcome {
    pub final_path: PathBuf,
    pub final_url: String,
    pub total_bytes: u64,
    pub supports_range: bool,
    pub restarted_due_to_validator_change: bool,
    pub peak_workers_used: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DirectProbeResult {
    pub final_url: String,
    pub filename: String,
    pub total_bytes: Option<u64>,
    pub supports_range: bool,
    pub content_type: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Debug, Error)]
pub enum HttpEngineError {
    #[error("Content safety shield blocked download: {0}")]
    ContentSafetyBlocked(String),
    #[error("Download blocked or link expired (HTTP {status}): {reason}")]
    BlockedOrExpired { status: u16, reason: String },
    #[error("Permanent HTTP failure (HTTP {status}): {reason}")]
    PermanentHttp {
        status: u16,
        reason: String,
        downloaded_zero: bool,
    },
    #[error("Refreshed link content mismatch: {reason}")]
    RefreshContentMismatch { reason: String },
    #[error("Server file or range capability changed: {reason}")]
    ServerChanged { reason: String },
    #[error("Transient HTTP error: {reason}")]
    TransientHttp { status: Option<u16>, reason: String },
    #[error("Download paused")]
    Paused,
    #[error("Preflight check failed: {0}")]
    Preflight(#[from] PreflightError),
    #[error("Security error: {0}")]
    Security(#[from] SecurityError),
    #[error("Database error: {0}")]
    Db(#[from] DbError),
    #[error("HTTP client initialization error: {0}")]
    Tools(#[from] ToolError),
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
}

/// Parses `bytes <start>-<end>/<total|*>`, returning `(start, end, total)`.
pub fn parse_content_range(header_val: &str) -> Option<(u64, u64, Option<u64>)> {
    let rest = header_val
        .trim()
        .strip_prefix("bytes ")
        .or_else(|| header_val.trim().strip_prefix("BYTES "))?;
    let (range_part, total_part) = rest.trim().rsplit_once('/')?;
    let (start_str, end_str) = range_part.trim().split_once('-')?;
    let start = start_str.trim().parse::<u64>().ok()?;
    let end = end_str.trim().parse::<u64>().ok()?;
    if end < start {
        return None;
    }
    let total_str = total_part.trim();
    let total = if total_str == "*" || total_str.is_empty() {
        None
    } else {
        Some(total_str.parse::<u64>().ok()?)
    };
    Some((start, end, total))
}

pub fn parse_content_range_total(header_val: &str) -> Option<u64> {
    if let Some((_, _, total)) = parse_content_range(header_val) {
        return total;
    }
    let (_range_part, total_part) = header_val.trim().rsplit_once('/')?;
    let total_str = total_part.trim();
    if total_str == "*" || total_str.is_empty() {
        return None;
    }
    total_str.parse::<u64>().ok()
}

fn has_non_identity_content_encoding(resp: &reqwest::Response) -> Option<String> {
    let val = header_str(resp.headers(), "content-encoding")?;
    let trimmed = val.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("identity") {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn verify_partial_content_start(
    resp: &reqwest::Response,
    expected_start: u64,
) -> Result<(), HttpEngineError> {
    if resp.status() == StatusCode::PARTIAL_CONTENT {
        if let Some(enc) = has_non_identity_content_encoding(resp) {
            return Err(HttpEngineError::ServerChanged {
                reason: format!(
                    "server returned non-identity Content-Encoding ({enc}) on 206 Partial Content"
                ),
            });
        }
    }
    if expected_start == 0 {
        return Ok(());
    }
    if resp.status() != StatusCode::PARTIAL_CONTENT {
        return Err(HttpEngineError::TransientHttp {
            status: Some(resp.status().as_u16()),
            reason: "server ignored Range request".to_string(),
        });
    }
    if let Some(cr) = header_str(resp.headers(), "content-range") {
        let Some((actual_start, _, _)) = parse_content_range(cr) else {
            return Err(HttpEngineError::TransientHttp {
                status: Some(206),
                reason: "server returned malformed Content-Range header".to_string(),
            });
        };
        if actual_start != expected_start {
            return Err(HttpEngineError::TransientHttp {
                status: Some(206),
                reason: format!(
                    "server returned mismatched Content-Range start offset (expected {expected_start}, got {actual_start})"
                ),
            });
        }
    }
    Ok(())
}

pub fn validators_match(
    saved_etag: Option<&str>,
    saved_last_mod: Option<&str>,
    live_etag: Option<&str>,
    live_last_mod: Option<&str>,
) -> bool {
    if let Some(s_etag) = saved_etag {
        if live_etag != Some(s_etag) {
            return false;
        }
    } else if live_etag.is_some() && saved_last_mod.is_none() {
        return false;
    }

    if let Some(s_lm) = saved_last_mod {
        if live_last_mod != Some(s_lm) {
            return false;
        }
    }

    true
}

pub fn apply_resume_rewind(start_byte: u64, downloaded_bytes: u64) -> u64 {
    start_byte
        .saturating_add(downloaded_bytes)
        .saturating_sub(RESUME_REWIND_BYTES)
        .max(start_byte)
}

pub fn part_path_for(save_path: &Path) -> Result<PathBuf, HttpEngineError> {
    let mut os = save_path.as_os_str().to_os_string();
    os.push(PART_FILE_EXTENSION);
    let candidate = PathBuf::from(os);
    if candidate.to_string_lossy().encode_utf16().count() <= MAX_FULL_PATH_UTF16 {
        return Ok(candidate);
    }

    let parent = save_path.parent().unwrap_or_else(|| Path::new(""));
    let stem = save_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let parent_utf16 = parent.to_string_lossy().encode_utf16().count() + 1;
    let ext_utf16 = PART_FILE_EXTENSION.encode_utf16().count();
    let needed = parent_utf16 + ext_utf16 + 1;
    if needed > MAX_FULL_PATH_UTF16 {
        return Err(SecurityError::PathTooLong(save_path.display().to_string()).into());
    }
    let budget = MAX_FULL_PATH_UTF16 - parent_utf16 - ext_utf16;
    let mut short_stem = String::new();
    let mut used = 0usize;
    for ch in stem.chars() {
        let w = ch.len_utf16();
        if used + w > budget {
            break;
        }
        short_stem.push(ch);
        used += w;
    }
    let mut file_name = OsString::from(if short_stem.is_empty() {
        "dl"
    } else {
        &short_stem
    });
    file_name.push(PART_FILE_EXTENSION);
    Ok(parent.join(file_name))
}

pub fn resolve_unique_final_path(save_path: &Path) -> PathBuf {
    if !save_path.exists() {
        return save_path.to_path_buf();
    }
    let parent = save_path.parent().unwrap_or_else(|| Path::new(""));
    let stem = save_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let ext = save_path.extension().and_then(|e| e.to_str());
    for idx in 1..=10_000u32 {
        let candidate_name = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({idx}).{e}"),
            _ => format!("{stem} ({idx})"),
        };
        let candidate = parent.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    save_path.to_path_buf()
}

/// Returns host-aware upper bound for a single HTTP Range lease.
pub fn max_chunk_for_host(host: Option<&str>, cfg_cap: Option<u64>) -> u64 {
    if let Some(cap) = cfg_cap.filter(|&c| c > 0) {
        return cap;
    }
    let Some(h) = host.map(|s| s.trim().to_ascii_lowercase()) else {
        return DEFAULT_MAX_LEASE_BYTES;
    };
    if h == "googlevideo.com" || h.ends_with(".googlevideo.com") {
        GOOGLEVIDEO_MAX_LEASE_BYTES
    } else if h.ends_with(".fbcdn.net") || h.ends_with(".cdninstagram.com") {
        THROTTLED_HOST_MAX_LEASE_BYTES
    } else {
        DEFAULT_MAX_LEASE_BYTES
    }
}

/// Computes time-bounded lease size so TTFB overhead stays below ~3% while keeping sockets warm.
pub fn compute_lease_bytes(
    lane_ema_bps: f64,
    ttfb_secs: f64,
    total_bytes: u64,
    max_workers: usize,
    max_chunk: u64,
) -> u64 {
    let cap = max_chunk.max(MIN_SPLIT_BYTES);
    let min_chunk = if total_bytes < 8 * 1024 * 1024 {
        MIN_SPLIT_BYTES
    } else {
        ((30.0 * ttfb_secs.max(0.01) * lane_ema_bps.max(0.0)) as u64)
            .max(DEFAULT_MIN_LEASE_BYTES)
            .min(cap)
    };
    if lane_ema_bps > 1.0 {
        ((lane_ema_bps * LEASE_TARGET_SECS) as u64).clamp(min_chunk, cap)
    } else if total_bytes <= 8 * 1024 * 1024 {
        let w = max_workers.max(1) as u64;
        (total_bytes / w).max(MIN_SPLIT_BYTES).min(cap)
    } else {
        let denom = (4 * max_workers.max(1)) as u64;
        (total_bytes / denom)
            .clamp(DEFAULT_MIN_LEASE_BYTES, 64 * 1024 * 1024)
            .min(cap)
    }
}

/// Adaptive per-lane write batch size to minimize NTFS fragmentation and syscalls at high speed.
pub fn adaptive_write_batch_bytes(lane_ema_bps: f64) -> usize {
    if lane_ema_bps >= 8.0 * 1024.0 * 1024.0 {
        WRITE_BATCH_ULTRA_BYTES
    } else if lane_ema_bps >= 2.0 * 1024.0 * 1024.0 {
        WRITE_BATCH_FAST_BYTES
    } else {
        WRITE_BATCH_BYTES
    }
}

/// Universal initial worker count: 1 for <=512 KiB, up to 4 for <16 MiB, and 8 for >=16 MiB.
pub fn initial_workers_for_size(
    total_bytes: Option<u64>,
    supports_range: bool,
    max_workers: usize,
) -> usize {
    if !supports_range || max_workers <= 1 {
        return 1;
    }
    let Some(total) = total_bytes else {
        return 1;
    };
    if total <= 2 * MIN_SPLIT_BYTES {
        return 1;
    }
    let cap = if total >= 16 * 1024 * 1024 {
        8
    } else {
        INITIAL_RAMP_WORKERS
    };
    let by_slice = (total / MIN_SPLIT_BYTES).clamp(1, cap as u64) as usize;
    by_slice.min(max_workers).max(1)
}

/// Subtracts sorted or unsorted inclusive `excluded` ranges from inclusive `base`.
pub fn subtract_intervals(base: (u64, u64), excluded: &[(u64, u64)]) -> Vec<(u64, u64)> {
    if base.0 > base.1 {
        return Vec::new();
    }
    let merged = merge_intervals(excluded.to_vec());
    let mut out = Vec::new();
    let mut cursor = base.0;
    for (s, e) in merged {
        if e < cursor {
            continue;
        }
        if s > base.1 {
            break;
        }
        if s > cursor {
            out.push((cursor, s - 1));
        }
        if e >= base.1 {
            return out;
        }
        cursor = e.saturating_add(1);
    }
    if cursor <= base.1 {
        out.push((cursor, base.1));
    }
    out
}

type PlannedSegment = (i64, u64, Option<u64>);
type InitialLeasePlan = (Vec<PlannedSegment>, Vec<(u64, u64)>);

fn plan_initial_leases(
    total_bytes: Option<u64>,
    supports_range: bool,
    initial_workers: usize,
    max_workers: usize,
    max_lease_bytes: u64,
    ttfb_secs: f64,
) -> InitialLeasePlan {
    let Some(total) = total_bytes else {
        return (vec![(0, 0, None)], Vec::new());
    };
    if total == 0 {
        return (vec![(0, 0, None)], Vec::new());
    }
    if !supports_range || total < MIN_SPLIT_BYTES || initial_workers <= 1 {
        if total <= max_lease_bytes || !supports_range {
            return (vec![(0, 0, Some(total - 1))], Vec::new());
        }
        let first_end = max_lease_bytes - 1;
        return (
            vec![(0, 0, Some(first_end))],
            vec![(first_end + 1, total - 1)],
        );
    }

    // Small files get crisp balanced static slices with zero gap overhead.
    if total <= 8 * 1024 * 1024
        || total <= max_lease_bytes.saturating_mul(initial_workers as u64)
            && total <= 64 * 1024 * 1024
    {
        return (
            plan_static_segments(Some(total), true, initial_workers),
            Vec::new(),
        );
    }

    let lease_sz = compute_lease_bytes(0.0, ttfb_secs, total, max_workers, max_lease_bytes);
    let mut leases = Vec::with_capacity(initial_workers);
    let mut cursor = 0u64;
    for idx in 0..initial_workers {
        if cursor >= total {
            break;
        }
        let end = cursor.saturating_add(lease_sz - 1).min(total - 1);
        leases.push((idx as i64, cursor, Some(end)));
        cursor = end.saturating_add(1);
    }
    let gaps = if cursor < total {
        vec![(cursor, total - 1)]
    } else {
        Vec::new()
    };
    (leases, gaps)
}

fn plan_static_segments(
    total_bytes: Option<u64>,
    supports_range: bool,
    requested_segments: usize,
) -> Vec<(i64, u64, Option<u64>)> {
    let clamped = requested_segments.clamp(1, MAX_STATIC_SEGMENTS);
    let Some(total) = total_bytes else {
        return vec![(0, 0, None)];
    };
    if total == 0 {
        // Empty body: stream until EOF (writes nothing).
        return vec![(0, 0, None)];
    }
    if !supports_range || total < MIN_SPLIT_BYTES || clamped <= 1 {
        return vec![(0, 0, Some(total - 1))];
    }

    let n = (clamped as u64).min(total / MIN_SPLIT_BYTES).max(1);
    let base_len = total / n;
    let rem = total % n;
    let mut out = Vec::with_capacity(n as usize);
    let mut cursor = 0u64;
    for idx in 0..n {
        let len = base_len + u64::from(idx < rem);
        let end = cursor + len - 1;
        out.push((idx as i64, cursor, Some(end)));
        cursor = end + 1;
    }
    out
}

fn build_header_map(headers: &BTreeMap<String, String>, range_header: Option<&str>) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (k, v) in headers {
        let lower = k.trim().to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "range" | "host" | "content-length" | "accept-encoding"
        ) {
            continue;
        }
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.trim().as_bytes()),
            HeaderValue::from_str(v.trim()),
        ) {
            map.insert(name, val);
        }
    }
    map.insert(
        reqwest::header::ACCEPT_ENCODING,
        HeaderValue::from_static("identity"),
    );
    if let Some(r) = range_header {
        if let Ok(val) = HeaderValue::from_str(r) {
            map.insert(RANGE, val);
        }
    }
    map
}

fn header_str<'a>(headers: &'a HeaderMap, key: &str) -> Option<&'a str> {
    headers.get(key).and_then(|v| v.to_str().ok())
}

fn parse_retry_after(headers: &HeaderMap, max_cap: Duration) -> Option<Duration> {
    let raw = header_str(headers, "retry-after")?.trim();
    let secs = raw.parse::<u64>().ok()?;
    Some(Duration::from_secs(secs).min(max_cap))
}

async fn wait_for_cancel(cancel_rx: &mut watch::Receiver<bool>) {
    while !*cancel_rx.borrow_and_update() {
        if cancel_rx.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

async fn sleep_with_cancel(dur: Duration, cancel_rx: &mut watch::Receiver<bool>) -> bool {
    if dur.is_zero() {
        return *cancel_rx.borrow();
    }
    tokio::select! {
        biased;
        _ = wait_for_cancel(cancel_rx) => true,
        _ = tokio::time::sleep(dur) => *cancel_rx.borrow(),
    }
}

fn backoff_for_attempt(cfg: &HttpEngineConfig, attempt: usize) -> Duration {
    let shift = u32::try_from(attempt.min(10)).unwrap_or(10);
    cfg.initial_backoff
        .saturating_mul(1u32 << shift)
        .min(cfg.max_retry_after)
}

fn build_ua_fallback_headers(headers: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (k, v) in headers {
        let lower = k.trim().to_ascii_lowercase();
        if lower == "user-agent" || lower.starts_with("sec-fetch-") {
            continue;
        }
        out.insert(k.clone(), v.clone());
    }
    out.insert(
        "User-Agent".to_string(),
        APP_FALLBACK_USER_AGENT.to_string(),
    );
    out
}

fn attach_downloaded_zero(err: HttpEngineError, downloaded_bytes: u64) -> HttpEngineError {
    match err {
        HttpEngineError::PermanentHttp { status, reason, .. } => HttpEngineError::PermanentHttp {
            status,
            reason,
            downloaded_zero: downloaded_bytes == 0,
        },
        other => other,
    }
}

fn host_from_url(url: &str) -> Option<String> {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
}

fn format_safety_block_error(decision: &ContentSafetyDecision) -> HttpEngineError {
    let en = decision
        .user_message_en
        .as_deref()
        .unwrap_or("Blocked by HMDM Content Safety Shield.");
    let ar = decision
        .user_message_ar
        .as_deref()
        .unwrap_or("تم الحظر بواسطة درع الأمان المدمج في HMDM.");
    HttpEngineError::ContentSafetyBlocked(format!("{en} | {ar}"))
}

fn check_http_safety_url(url: &str, referrer_url: Option<&str>) -> Result<(), HttpEngineError> {
    let decision = check_url_safety(url, None, referrer_url);
    if decision.blocked {
        return Err(format_safety_block_error(&decision));
    }
    Ok(())
}

async fn send_get_with_retry(
    client: &reqwest::Client,
    url: &str,
    headers: &BTreeMap<String, String>,
    range_header: Option<&str>,
    cfg: &HttpEngineConfig,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<reqwest::Response, HttpEngineError> {
    let mut attempt = 0usize;
    let mut used_ua_fallback = false;
    let mut fallback_headers: Option<BTreeMap<String, String>> = None;

    loop {
        if *cancel_rx.borrow() {
            return Err(HttpEngineError::Paused);
        }

        let active_headers = fallback_headers.as_ref().unwrap_or(headers);
        let header_map = build_header_map(active_headers, range_header);
        let send_fut = client.get(url).headers(header_map).send();
        let resp_res = tokio::select! {
            biased;
            _ = wait_for_cancel(cancel_rx) => return Err(HttpEngineError::Paused),
            r = tokio::time::timeout(cfg.response_header_timeout, send_fut) => r,
        };

        match resp_res {
            Ok(Ok(resp)) => {
                check_http_safety_url(resp.url().as_str(), None)?;
                let status = resp.status();
                if status.is_success() || status == StatusCode::PARTIAL_CONTENT {
                    return Ok(resp);
                }
                let code = status.as_u16();
                if matches!(code, 400 | 403 | 406)
                    && cfg.ua_fallback_retry
                    && !used_ua_fallback
                    && !headers.is_empty()
                {
                    used_ua_fallback = true;
                    fallback_headers = Some(build_ua_fallback_headers(headers));
                    continue;
                }
                if matches!(code, 401 | 403) || (used_ua_fallback && matches!(code, 400 | 406)) {
                    let cf_note = header_str(resp.headers(), "cf-mitigated")
                        .map(|v| format!(" (cf-mitigated: {v})"))
                        .unwrap_or_default();
                    return Err(HttpEngineError::BlockedOrExpired {
                        status: code,
                        reason: format!("{status}{cf_note}"),
                    });
                }
                if matches!(code, 404 | 410) {
                    return Err(HttpEngineError::PermanentHttp {
                        status: code,
                        reason: status.to_string(),
                        downloaded_zero: true,
                    });
                }
                if matches!(code, 429 | 503) && attempt < cfg.max_retries {
                    let wait = parse_retry_after(resp.headers(), cfg.max_retry_after)
                        .unwrap_or_else(|| backoff_for_attempt(cfg, attempt));
                    attempt += 1;
                    if sleep_with_cancel(wait, cancel_rx).await {
                        return Err(HttpEngineError::Paused);
                    }
                    continue;
                }
                return Err(HttpEngineError::TransientHttp {
                    status: Some(code),
                    reason: format!("HTTP {status}"),
                });
            }
            Ok(Err(err)) => {
                if attempt < cfg.max_retries {
                    let wait = backoff_for_attempt(cfg, attempt);
                    attempt += 1;
                    if sleep_with_cancel(wait, cancel_rx).await {
                        return Err(HttpEngineError::Paused);
                    }
                    continue;
                }
                return Err(HttpEngineError::TransientHttp {
                    status: err.status().map(|s| s.as_u16()),
                    reason: err.to_string(),
                });
            }
            Err(_elapsed) => {
                if attempt < cfg.max_retries {
                    let wait = backoff_for_attempt(cfg, attempt);
                    attempt += 1;
                    if sleep_with_cancel(wait, cancel_rx).await {
                        return Err(HttpEngineError::Paused);
                    }
                    continue;
                }
                return Err(HttpEngineError::TransientHttp {
                    status: None,
                    reason: format!(
                        "response header timed out after {}s",
                        cfg.response_header_timeout.as_secs()
                    ),
                });
            }
        }
    }
}

fn validate_url_with_config(raw: &str, cfg: &HttpEngineConfig) -> Result<String, HttpEngineError> {
    let parsed = validate_download_url(raw)?;
    if parsed.scheme() == "http" && !cfg.allow_insecure_loopback {
        // Still allow valid public http URLs when user explicitly downloads them,
        // matching ADR security filter (only http/https accepted).
    }
    Ok(parsed.as_str().to_string())
}

fn seek_write_all(file: &File, mut offset: u64, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        let written = file.seek_write(bytes, offset)?;
        if written == 0 {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "seek_write returned 0 bytes",
            ));
        }
        offset += written as u64;
        bytes = &bytes[written..];
    }
    Ok(())
}

fn seek_read_exact(file: &File, mut offset: u64, mut buf: &mut [u8]) -> io::Result<()> {
    while !buf.is_empty() {
        let read = file.seek_read(buf, offset)?;
        if read == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "partial file shorter than expected overlap window",
            ));
        }
        offset += read as u64;
        buf = &mut buf[read..];
    }
    Ok(())
}

async fn read_response_prefix(
    resp: &mut reqwest::Response,
    min_bytes: usize,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<Vec<u8>, HttpEngineError> {
    let mut out = Vec::with_capacity(min_bytes);
    while out.len() < min_bytes {
        let next = tokio::select! {
            biased;
            _ = wait_for_cancel(cancel_rx) => return Err(HttpEngineError::Paused),
            res = resp.chunk() => res,
        };
        match next {
            Ok(Some(chunk)) => out.extend_from_slice(&chunk),
            Ok(None) => break,
            Err(e) => {
                return Err(HttpEngineError::TransientHttp {
                    status: e.status().map(|s| s.as_u16()),
                    reason: e.to_string(),
                });
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Shared token-bucket rate limiter
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct RateLimiter {
    bps: f64,
    burst: f64,
    state: Mutex<(f64, Instant)>,
}

impl RateLimiter {
    fn new(bps: u64) -> Self {
        let bps = bps.max(1) as f64;
        Self {
            bps,
            burst: (bps / 4.0).max(16.0 * 1024.0),
            state: Mutex::new((0.0, Instant::now())),
        }
    }

    /// Reserves `n` bytes and returns how long the caller must wait before using them.
    fn reserve(&self, n: usize) -> Duration {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        let elapsed = now.duration_since(g.1).as_secs_f64();
        g.0 = (g.0 + elapsed * self.bps).min(self.burst);
        g.1 = now;
        g.0 -= n as f64;
        if g.0 >= 0.0 {
            Duration::ZERO
        } else {
            Duration::from_secs_f64(-g.0 / self.bps)
        }
    }

    /// Returns unused tokens when a reserved chunk is truncated or taken over before use.
    fn refund(&self, n: usize) {
        if n == 0 {
            return;
        }
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        let elapsed = now.duration_since(g.1).as_secs_f64();
        g.0 = (g.0 + elapsed * self.bps + n as f64).min(self.burst);
        g.1 = now;
    }
}

// ---------------------------------------------------------------------------
// Segment coordination (dynamic in-half splitting + slow-tail takeover)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct SegmentWork {
    index: i64,
    start_byte: u64,
    end_byte: Option<u64>,
    downloaded_bytes: u64,
    state: SegmentState,
}

impl SegmentWork {
    fn to_input(&self) -> SegmentInput {
        SegmentInput {
            segment_index: self.index,
            start_byte: self.start_byte as i64,
            end_byte: self.end_byte.map(|e| e as i64),
            downloaded_bytes: self.downloaded_bytes as i64,
            state: self.state,
        }
    }

    fn committed_offset(&self) -> u64 {
        self.start_byte.saturating_add(self.downloaded_bytes)
    }

    fn is_done(&self) -> bool {
        self.state == SegmentState::Completed
            || self
                .end_byte
                .is_some_and(|end| self.committed_offset() > end)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WorkerTask {
    vec_idx: usize,
    generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RampPhase {
    Ramping,
    Hold,
}

#[derive(Debug, Clone, Copy)]
struct RampDecisionInput {
    degraded: bool,
    active_workers: usize,
    max_workers: usize,
    rate_bps: f64,
    prev_sample: Option<(usize, f64)>,
    remaining_bytes: u64,
    eta_gate_secs: f64,
    probe_ttfb_secs: f64,
    speed_limit_bps: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RampAction {
    Wait,
    Grow { next_workers: usize },
    Hold { soft_cap: usize },
}

fn decide_ramp_action(input: RampDecisionInput) -> RampAction {
    if input.degraded || input.active_workers == 0 || input.active_workers >= input.max_workers {
        return RampAction::Hold {
            soft_cap: input.active_workers.max(1).min(input.max_workers.max(1)),
        };
    }
    if input
        .speed_limit_bps
        .is_some_and(|lim| lim > 0 && input.rate_bps >= 0.85 * lim as f64)
    {
        return RampAction::Hold {
            soft_cap: input.active_workers,
        };
    }
    if input.rate_bps <= 1.0 {
        return RampAction::Wait;
    }
    let per_worker_bps = input.rate_bps / input.active_workers.max(1) as f64;
    let effective_eta_gate = if per_worker_bps >= FAST_WORKER_BPS_THRESHOLD {
        (input.eta_gate_secs * 2.0).max(3.5)
    } else {
        input.eta_gate_secs
    };
    if input.remaining_bytes < MIN_ETA_SPLIT_REMAINING * 2
        || (input.remaining_bytes as f64 / input.rate_bps) <= effective_eta_gate
    {
        return RampAction::Hold {
            soft_cap: input.active_workers,
        };
    }
    let Some((prev_n, prev_rate)) = input.prev_sample else {
        return RampAction::Grow {
            next_workers: (input.active_workers * 2).min(input.max_workers),
        };
    };
    if input.active_workers <= prev_n {
        return RampAction::Hold {
            soft_cap: input.active_workers,
        };
    }
    let worker_growth = (input.active_workers - prev_n) as f64 / prev_n.max(1) as f64;
    let rate_gain = (input.rate_bps - prev_rate) / prev_rate.max(1.0);
    let marginal_eff = rate_gain / worker_growth;

    if marginal_eff >= 0.65 {
        let factor = if input.probe_ttfb_secs < 0.05 { 4 } else { 2 };
        RampAction::Grow {
            next_workers: (input.active_workers * factor).min(input.max_workers),
        }
    } else if marginal_eff >= 0.25 {
        let bump = (input.active_workers / 2).max(1);
        RampAction::Grow {
            next_workers: (input.active_workers + bump).min(input.max_workers),
        }
    } else {
        RampAction::Hold {
            soft_cap: prev_n.max(2).min(input.max_workers),
        }
    }
}

#[derive(Debug)]
struct SegmentCoordinator {
    segments: Vec<SegmentWork>,
    /// Coalesced completed byte ranges (inclusive `[start, end]`) for compact SQLite checkpoints.
    done_ranges: Vec<(u64, u64)>,
    /// Unclaimed free byte ranges (inclusive `[start, end]`) leased out dynamically to idle lanes.
    free_gaps: Vec<(u64, u64)>,
    total_bytes: Option<u64>,
    ttfb_secs: f64,
    max_lease_bytes: u64,
    /// Bumped whenever ownership of a segment changes; stale workers must stop writing.
    worker_generation: Vec<u64>,
    last_byte_at: Vec<Instant>,
    speed_ema_bps: Vec<f64>,
    /// Exclusive offset up to which the owner has accepted bytes into its write buffer.
    /// Splits never cut below this, so buffered bytes are always in-bounds.
    reserved_until: Vec<u64>,
    active_workers: usize,
    peak_workers_used: usize,
    max_workers: usize,
    soft_worker_cap: Option<usize>,
    split_eta_gate_secs: f64,
    dynamic: bool,
    degraded: bool,
    next_index: i64,
}

impl SegmentCoordinator {
    #[allow(clippy::too_many_arguments)]
    fn new(
        segments: Vec<SegmentWork>,
        done_ranges: Vec<(u64, u64)>,
        free_gaps: Vec<(u64, u64)>,
        total_bytes: Option<u64>,
        ttfb_secs: f64,
        max_lease_bytes: u64,
        max_workers: usize,
        dynamic: bool,
        split_eta_gate_secs: f64,
    ) -> Self {
        let n = segments.len();
        let now = Instant::now();
        let reserved_until = segments.iter().map(SegmentWork::committed_offset).collect();
        let next_index = segments.iter().map(|s| s.index).max().unwrap_or(-1) + 1;
        Self {
            segments,
            done_ranges: merge_intervals(done_ranges),
            free_gaps: merge_intervals(free_gaps),
            total_bytes,
            ttfb_secs: ttfb_secs.max(0.001),
            max_lease_bytes: max_lease_bytes.max(MIN_SPLIT_BYTES),
            worker_generation: vec![0; n],
            last_byte_at: vec![now; n],
            speed_ema_bps: vec![0.0; n],
            reserved_until,
            active_workers: 0,
            peak_workers_used: 0,
            max_workers: max_workers.max(1),
            soft_worker_cap: None,
            split_eta_gate_secs: split_eta_gate_secs.clamp(0.35, 4.0),
            dynamic,
            degraded: false,
            next_index,
        }
    }

    fn record_active_workers(&mut self, count: usize) {
        self.active_workers = count;
        if count > self.peak_workers_used {
            self.peak_workers_used = count;
        }
    }

    fn lease_from_free_gaps(
        &mut self,
        preferred_start: Option<u64>,
        lane_ema_bps: f64,
    ) -> Option<WorkerTask> {
        if self.free_gaps.is_empty() {
            return None;
        }
        let total = self.total_bytes.unwrap_or(0);
        let lease_sz = compute_lease_bytes(
            lane_ema_bps,
            self.ttfb_secs,
            total,
            self.max_workers,
            self.max_lease_bytes,
        );

        // Prefer a gap contiguous to `preferred_start` to keep writes sequential on NTFS.
        let chosen_idx = preferred_start
            .and_then(|ps| {
                self.free_gaps
                    .iter()
                    .position(|&(s, e)| ps >= s && ps <= e)
                    .or_else(|| self.free_gaps.iter().position(|&(s, _)| s == ps))
            })
            .unwrap_or_else(|| {
                self.free_gaps
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, (s, e))| e.saturating_sub(*s))
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            });

        let (gs, ge) = self.free_gaps[chosen_idx];
        let lease_start = if let Some(ps) = preferred_start.filter(|&p| p > gs && p <= ge) {
            ps
        } else {
            gs
        };
        let lease_end = lease_start.saturating_add(lease_sz - 1).min(ge);

        // Replace `free_gaps[chosen_idx]` with leftover prefix/suffix if any.
        let mut leftovers = Vec::with_capacity(2);
        if lease_start > gs {
            leftovers.push((gs, lease_start - 1));
        }
        if lease_end < ge {
            leftovers.push((lease_end + 1, ge));
        }
        self.free_gaps.remove(chosen_idx);
        for (idx, item) in leftovers.into_iter().enumerate() {
            self.free_gaps.insert(chosen_idx + idx, item);
        }

        // Reuse an already-completed slot if available so `segments.len()` stays bounded (`<= max_workers`).
        let new_idx = if let Some(reused) = self
            .segments
            .iter()
            .position(|s| s.state == SegmentState::Completed)
        {
            self.segments[reused] = SegmentWork {
                index: reused as i64,
                start_byte: lease_start,
                end_byte: Some(lease_end),
                downloaded_bytes: 0,
                state: SegmentState::Pending,
            };
            reused
        } else {
            let idx = self.next_index;
            self.next_index += 1;
            self.segments.push(SegmentWork {
                index: idx,
                start_byte: lease_start,
                end_byte: Some(lease_end),
                downloaded_bytes: 0,
                state: SegmentState::Pending,
            });
            self.worker_generation.push(0);
            self.last_byte_at.push(Instant::now());
            self.speed_ema_bps.push(0.0);
            self.reserved_until.push(lease_start);
            self.segments.len() - 1
        };
        Some(self.assign(new_idx))
    }

    fn record_lease_completed(&mut self, task: WorkerTask) -> Option<u64> {
        if !self.is_owner(task) {
            return None;
        }
        let seg = &mut self.segments[task.vec_idx];
        seg.state = SegmentState::Completed;
        self.speed_ema_bps[task.vec_idx] = 0.0;
        if let Some(end) = seg.end_byte {
            self.done_ranges.push((seg.start_byte, end));
            self.done_ranges = merge_intervals(std::mem::take(&mut self.done_ranges));
            return Some(end);
        }
        None
    }

    fn is_owner(&self, task: WorkerTask) -> bool {
        self.worker_generation.get(task.vec_idx) == Some(&task.generation)
            && self.segments[task.vec_idx].state == SegmentState::Active
    }

    /// Hands segment `i` to a (new) worker starting at its committed offset.
    fn assign(&mut self, i: usize) -> WorkerTask {
        self.worker_generation[i] += 1;
        let seg = &mut self.segments[i];
        seg.state = SegmentState::Active;
        self.reserved_until[i] = seg.committed_offset();
        self.last_byte_at[i] = Instant::now();
        self.speed_ema_bps[i] = 0.0;
        WorkerTask {
            vec_idx: i,
            generation: self.worker_generation[i],
        }
    }

    fn mark_completed(&mut self, task: WorkerTask) {
        let _ = self.record_lease_completed(task);
    }

    fn first_pending(&self) -> Option<usize> {
        self.segments
            .iter()
            .position(|s| s.state == SegmentState::Pending && !s.is_done())
    }

    fn all_completed(&self) -> bool {
        self.free_gaps.is_empty() && self.segments.iter().all(SegmentWork::is_done)
    }

    /// Called by an idle worker. Returns its next task, or retires the worker (decrementing
    /// `active_workers` atomically under the same lock) when nothing worth doing remains.
    fn claim_next_or_retire(
        &mut self,
        last_end: Option<u64>,
        lane_ema_bps: f64,
    ) -> Option<WorkerTask> {
        let next = self.claim_next(last_end, lane_ema_bps);
        if next.is_none() {
            self.active_workers = self.active_workers.saturating_sub(1);
        }
        next
    }

    fn split_segment_in_half(&mut self, i: usize) -> WorkerTask {
        let seg = &self.segments[i];
        let cur = self.reserved_until[i].max(seg.committed_offset());
        let old_end = seg.end_byte.unwrap_or(cur);
        let remaining = old_end + 1 - cur;
        let mid = cur + (remaining / 2) - 1;
        self.segments[i].end_byte = Some(mid);
        let new_seg = SegmentWork {
            index: self.next_index,
            start_byte: mid + 1,
            end_byte: Some(old_end),
            downloaded_bytes: 0,
            state: SegmentState::Pending,
        };
        self.next_index += 1;
        self.segments.push(new_seg);
        self.worker_generation.push(0);
        self.last_byte_at.push(Instant::now());
        self.speed_ema_bps.push(0.0);
        self.reserved_until.push(mid + 1);
        let new_idx = self.segments.len() - 1;
        self.assign(new_idx)
    }

    fn claim_for_ramp(&mut self) -> Option<WorkerTask> {
        if !self.dynamic || self.degraded || self.active_workers >= self.max_workers {
            return None;
        }
        if let Some(i) = self.first_pending() {
            let next_active = self.active_workers + 1;
            self.record_active_workers(next_active);
            return Some(self.assign(i));
        }
        if let Some(task) = self.lease_from_free_gaps(None, 0.0) {
            let next_active = self.active_workers + 1;
            self.record_active_workers(next_active);
            return Some(task);
        }
        let mut best_split: Option<(usize, f64, u64)> = None;
        for (i, seg) in self.segments.iter().enumerate() {
            if seg.state != SegmentState::Active {
                continue;
            }
            let Some(end) = seg.end_byte else { continue };
            let cur = self.reserved_until[i].max(seg.committed_offset());
            if cur > end {
                continue;
            }
            let remaining = end + 1 - cur;
            if remaining < MIN_ETA_SPLIT_REMAINING * 2 {
                continue;
            }
            let speed = self.speed_ema_bps[i];
            let eta = if speed > 1.0 {
                remaining as f64 / speed
            } else {
                f64::INFINITY
            };
            let better = match best_split {
                None => true,
                Some((_, best_eta, best_rem)) => {
                    eta > best_eta || (eta == best_eta && remaining > best_rem)
                }
            };
            if better {
                best_split = Some((i, eta, remaining));
            }
        }
        best_split.map(|(i, _, _)| {
            let next_active = self.active_workers + 1;
            self.record_active_workers(next_active);
            self.split_segment_in_half(i)
        })
    }

    fn claim_next(&mut self, last_end: Option<u64>, lane_ema_bps: f64) -> Option<WorkerTask> {
        let effective_limit = self
            .soft_worker_cap
            .unwrap_or(self.max_workers)
            .min(self.max_workers);
        if self.active_workers > effective_limit {
            return None;
        }

        // a) Pending segments first.
        if let Some(i) = self.first_pending() {
            return Some(self.assign(i));
        }
        if !self.dynamic {
            return None;
        }

        // b) Renew from unclaimed free gaps (contiguous to `last_end + 1` first for zero fragmentation).
        let preferred = last_end.map(|e| e.saturating_add(1));
        if let Some(task) = self.lease_from_free_gaps(preferred, lane_ema_bps) {
            return Some(task);
        }

        let now = Instant::now();
        let eta_gate = self.split_eta_gate_secs;
        let stall_dur = Duration::from_secs_f64((eta_gate * 0.65).clamp(0.35, 2.5));

        // b) ETA-aware dynamic split of the slowest active segment.
        let mut best_split: Option<(usize, f64, u64)> = None;
        for (i, seg) in self.segments.iter().enumerate() {
            if seg.state != SegmentState::Active {
                continue;
            }
            let Some(end) = seg.end_byte else { continue };
            let cur = self.reserved_until[i].max(seg.committed_offset());
            if cur > end {
                continue;
            }
            let remaining = end + 1 - cur;
            if remaining < MIN_ETA_SPLIT_REMAINING {
                continue;
            }
            let speed = self.speed_ema_bps[i];
            let stalled = now.duration_since(self.last_byte_at[i]) >= stall_dur;
            let eta = if stalled {
                f64::INFINITY
            } else if speed > 1.0 {
                remaining as f64 / speed
            } else {
                f64::INFINITY
            };
            let eligible = if remaining >= MIN_DYNAMIC_SPLIT_REMAINING {
                speed <= 1.0 || eta > eta_gate
            } else {
                (speed > 1.0 && eta > eta_gate) || stalled
            };
            if !eligible {
                continue;
            }
            let better = match best_split {
                None => true,
                Some((_, best_eta, best_rem)) => {
                    eta > best_eta || (eta == best_eta && remaining > best_rem)
                }
            };
            if better {
                best_split = Some((i, eta, remaining));
            }
        }
        if let Some((i, _, _)) = best_split {
            return Some(self.split_segment_in_half(i));
        }

        // c) Slow-tail takeover of a stalled / slow small remainder.
        let mut best_takeover: Option<(usize, f64)> = None;
        for (i, seg) in self.segments.iter().enumerate() {
            if seg.state != SegmentState::Active {
                continue;
            }
            let Some(end) = seg.end_byte else { continue };
            let committed = seg.committed_offset();
            if committed > end {
                continue;
            }
            let remaining = end + 1 - committed;
            if remaining <= TAIL_TAKEOVER_MIN_REMAINING || remaining >= MIN_ETA_SPLIT_REMAINING {
                continue;
            }
            let stalled = now.duration_since(self.last_byte_at[i]) > TAIL_TAKEOVER_STALL;
            let speed = self.speed_ema_bps[i];
            let eta = if stalled {
                f64::INFINITY
            } else if speed > 1.0 {
                remaining as f64 / speed
            } else {
                continue;
            };
            if !stalled && eta <= TAIL_TAKEOVER_MIN_ETA_SECS {
                continue;
            }
            if best_takeover.is_none_or(|(_, best)| eta > best) {
                best_takeover = Some((i, eta));
            }
        }
        best_takeover.map(|(i, _)| self.assign(i))
    }

    /// Graceful degradation after HTTP 429/503/403 on a secondary connection: if at least one
    /// other connection is healthy (or already completed a segment while `max_workers > 1`),
    /// return the segment to `Pending`, lower the concurrency target and retire this worker.
    /// Returns `None` when the error must abort the job, `Some(None)` if already taken over,
    /// or `Some(Some(new_max))` when degraded to a new concurrency cap.
    fn try_degrade(&mut self, task: WorkerTask) -> Option<Option<usize>> {
        if !self.is_owner(task) {
            // Already taken over by someone else: this worker simply retires.
            self.active_workers = self.active_workers.saturating_sub(1);
            return Some(None);
        }
        let now = Instant::now();
        let healthy_peers = self
            .segments
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                *i != task.vec_idx
                    && s.state == SegmentState::Active
                    && now.duration_since(self.last_byte_at[*i]) < DEGRADE_PEER_RECENCY
            })
            .count();
        let completed_peers = self
            .segments
            .iter()
            .enumerate()
            .filter(|(i, s)| *i != task.vec_idx && s.is_done())
            .count();

        let new_max = if healthy_peers > 0 && self.active_workers > 1 {
            (self.active_workers - 1)
                .min(self.max_workers.saturating_sub(1))
                .max(1)
        } else if completed_peers > 0 && self.max_workers > 1 {
            (self.max_workers - 1).max(1)
        } else {
            return None;
        };

        let i = task.vec_idx;
        self.worker_generation[i] += 1;
        self.segments[i].state = SegmentState::Pending;
        self.reserved_until[i] = self.segments[i].committed_offset();
        self.speed_ema_bps[i] = 0.0;
        self.max_workers = new_max;
        self.soft_worker_cap = None;
        self.degraded = true;
        self.active_workers = self.active_workers.saturating_sub(1);
        Some(Some(new_max))
    }

    fn snapshot(&self) -> (Vec<SegmentInput>, Vec<f64>, u64) {
        let segs = self.segments.iter().map(SegmentWork::to_input).collect();
        let speeds = self
            .segments
            .iter()
            .zip(&self.speed_ema_bps)
            .map(|(s, v)| {
                if s.state == SegmentState::Active {
                    *v
                } else {
                    0.0
                }
            })
            .collect();
        (segs, speeds, self.total_downloaded())
    }

    fn checkpoint_state(&self) -> (Vec<(u64, u64)>, Vec<SegmentInput>) {
        let active: Vec<SegmentInput> = self
            .segments
            .iter()
            .filter(|s| s.state != SegmentState::Completed)
            .map(SegmentWork::to_input)
            .collect();
        (self.done_ranges.clone(), active)
    }

    fn total_downloaded(&self) -> u64 {
        if self.done_ranges.is_empty() {
            return self.segments.iter().map(|s| s.downloaded_bytes).sum();
        }
        let done_bytes = total_interval_bytes(&self.done_ranges);
        let active_bytes: u64 = self
            .segments
            .iter()
            .filter(|s| s.state != SegmentState::Completed)
            .map(|s| s.downloaded_bytes)
            .sum();
        done_bytes.saturating_add(active_bytes)
    }

    /// Monotonic count of all bytes accepted into RAM buffers or flushed to disk.
    /// Used by the adaptive ramp controller so write batching cannot skew rate windows.
    fn total_received(&self) -> u64 {
        if self.done_ranges.is_empty() {
            return self
                .segments
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    self.reserved_until[i]
                        .max(s.committed_offset())
                        .saturating_sub(s.start_byte)
                })
                .sum();
        }
        let done_bytes = total_interval_bytes(&self.done_ranges);
        let active_bytes: u64 = self
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| s.state != SegmentState::Completed)
            .map(|(i, s)| {
                self.reserved_until[i]
                    .max(s.committed_offset())
                    .saturating_sub(s.start_byte)
            })
            .sum();
        done_bytes.saturating_add(active_bytes)
    }
}

fn lock_coord(coord: &Mutex<SegmentCoordinator>) -> MutexGuard<'_, SegmentCoordinator> {
    coord.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Clone)]
struct WorkerCtx {
    client: reqwest::Client,
    url: String,
    headers: BTreeMap<String, String>,
    cfg: HttpEngineConfig,
    file: Arc<File>,
    coord: Arc<Mutex<SegmentCoordinator>>,
    db: Arc<Mutex<Database>>,
    site_host: Option<String>,
    limiter: Option<Arc<RateLimiter>>,
    supports_range: bool,
}

enum StreamEnd {
    /// Reached the (live) end of the segment or the per-request chunk cap.
    ReachedLimit,
    Eof,
    TakenOver,
}

enum TaskEnd {
    Completed,
    TakenOver,
}

fn is_degradable(err: &HttpEngineError) -> bool {
    matches!(
        err,
        HttpEngineError::BlockedOrExpired { status: 403, .. }
            | HttpEngineError::TransientHttp {
                status: Some(429 | 503),
                ..
            }
    )
}

/// Writes the buffered bytes at `write_offset` after re-validating ownership and the live
/// segment end. Returns `Ok(false)` if the segment was taken over (buffer discarded).
async fn flush_buffer(
    ctx: &WorkerCtx,
    task: WorkerTask,
    buf: &mut Vec<u8>,
    write_offset: &mut u64,
    last_flush: &mut Instant,
) -> Result<bool, HttpEngineError> {
    if buf.is_empty() {
        *last_flush = Instant::now();
        return Ok(lock_coord(&ctx.coord).is_owner(task));
    }
    {
        let guard = lock_coord(&ctx.coord);
        if !guard.is_owner(task) {
            buf.clear();
            return Ok(false);
        }
        if let Some(end) = guard.segments[task.vec_idx].end_byte {
            let allowed = if *write_offset > end {
                0
            } else {
                usize::try_from(end + 1 - *write_offset).unwrap_or(usize::MAX)
            };
            buf.truncate(allowed.min(buf.len()));
        }
    }
    if buf.is_empty() {
        return Ok(true);
    }

    let data = std::mem::take(buf);
    let len = data.len();
    let file = ctx.file.clone();
    let offset = *write_offset;
    let mut returned =
        tokio::task::spawn_blocking(move || seek_write_all(&file, offset, &data).map(|()| data))
            .await
            .map_err(|e| HttpEngineError::Io(io::Error::other(e.to_string())))??;
    returned.clear();
    *buf = returned;

    *write_offset += len as u64;
    let elapsed = last_flush.elapsed().as_secs_f64().max(0.001);
    *last_flush = Instant::now();

    let mut guard = lock_coord(&ctx.coord);
    if !guard.is_owner(task) {
        return Ok(false);
    }
    let i = task.vec_idx;
    let seg = &mut guard.segments[i];
    let new_downloaded = write_offset.saturating_sub(seg.start_byte);
    if new_downloaded > seg.downloaded_bytes {
        seg.downloaded_bytes = new_downloaded;
    }
    let inst = len as f64 / elapsed;
    let prev = guard.speed_ema_bps[i];
    guard.speed_ema_bps[i] = if prev <= 0.0 {
        inst
    } else {
        SPEED_EMA_ALPHA * inst + (1.0 - SPEED_EMA_ALPHA) * prev
    };
    Ok(true)
}

/// Streams one HTTP response into the part file with 256 KB batched positional writes.
async fn stream_response_into_segment(
    mut resp: reqwest::Response,
    ctx: &WorkerCtx,
    task: WorkerTask,
    start_offset: u64,
    cap_end: Option<u64>,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<StreamEnd, HttpEngineError> {
    enum Next<T> {
        Cancelled,
        Tick,
        Data(reqwest::Result<Option<T>>),
    }

    let mut write_offset = start_offset;
    let mut buf: Vec<u8> = Vec::with_capacity(WRITE_BATCH_BYTES);
    let mut last_flush = Instant::now();
    let mut last_data_at = Instant::now();

    loop {
        let next = tokio::select! {
            biased;
            _ = wait_for_cancel(cancel_rx) => Next::Cancelled,
            res = resp.chunk() => Next::Data(res),
            _ = tokio::time::sleep(OWNERSHIP_POLL_INTERVAL) => Next::Tick,
        };

        match next {
            Next::Cancelled => {
                flush_buffer(ctx, task, &mut buf, &mut write_offset, &mut last_flush).await?;
                return Err(HttpEngineError::Paused);
            }
            Next::Tick => {
                if !lock_coord(&ctx.coord).is_owner(task) {
                    return Ok(StreamEnd::TakenOver);
                }
                if !buf.is_empty()
                    && last_flush.elapsed() >= WRITE_FLUSH_INTERVAL
                    && !flush_buffer(ctx, task, &mut buf, &mut write_offset, &mut last_flush)
                        .await?
                {
                    return Ok(StreamEnd::TakenOver);
                }
                if last_data_at.elapsed() >= ctx.cfg.request_timeout {
                    flush_buffer(ctx, task, &mut buf, &mut write_offset, &mut last_flush).await?;
                    return Err(HttpEngineError::TransientHttp {
                        status: None,
                        reason: format!(
                            "stream stalled without data for {}s",
                            ctx.cfg.request_timeout.as_secs()
                        ),
                    });
                }
            }
            Next::Data(Err(e)) => {
                flush_buffer(ctx, task, &mut buf, &mut write_offset, &mut last_flush).await?;
                return Err(HttpEngineError::TransientHttp {
                    status: e.status().map(|s| s.as_u16()),
                    reason: e.to_string(),
                });
            }
            Next::Data(Ok(None)) => {
                if !flush_buffer(ctx, task, &mut buf, &mut write_offset, &mut last_flush).await? {
                    return Ok(StreamEnd::TakenOver);
                }
                return Ok(StreamEnd::Eof);
            }
            Next::Data(Ok(Some(chunk))) => {
                if chunk.is_empty() {
                    continue;
                }
                last_data_at = Instant::now();
                let pre_allowed = {
                    let mut guard = lock_coord(&ctx.coord);
                    if !guard.is_owner(task) {
                        return Ok(StreamEnd::TakenOver);
                    }
                    guard.last_byte_at[task.vec_idx] = last_data_at;
                    let pending_end = write_offset + buf.len() as u64;
                    let live_end = guard.segments[task.vec_idx].end_byte;
                    let limit = match (live_end, cap_end) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, b) => a.or(b),
                    };
                    match limit {
                        Some(l) if pending_end > l => 0,
                        Some(l) => usize::try_from(l + 1 - pending_end)
                            .unwrap_or(usize::MAX)
                            .min(chunk.len()),
                        None => chunk.len(),
                    }
                };
                if let Some(limiter) = &ctx.limiter {
                    if pre_allowed > 0 {
                        let wait = limiter.reserve(pre_allowed);
                        if !wait.is_zero() && sleep_with_cancel(wait, cancel_rx).await {
                            limiter.refund(pre_allowed);
                            flush_buffer(ctx, task, &mut buf, &mut write_offset, &mut last_flush)
                                .await?;
                            return Err(HttpEngineError::Paused);
                        }
                    }
                }

                let pending_end = write_offset + buf.len() as u64;
                let (allowed, limit) = {
                    let mut guard = lock_coord(&ctx.coord);
                    if !guard.is_owner(task) {
                        if let Some(limiter) = &ctx.limiter {
                            limiter.refund(pre_allowed);
                        }
                        return Ok(StreamEnd::TakenOver);
                    }
                    let live_end = guard.segments[task.vec_idx].end_byte;
                    let limit = match (live_end, cap_end) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, b) => a.or(b),
                    };
                    let allowed = match limit {
                        Some(l) if pending_end > l => 0,
                        Some(l) => usize::try_from(l + 1 - pending_end)
                            .unwrap_or(usize::MAX)
                            .min(chunk.len()),
                        None => chunk.len(),
                    };
                    if pre_allowed > allowed {
                        if let Some(limiter) = &ctx.limiter {
                            limiter.refund(pre_allowed - allowed);
                        }
                    }
                    guard.reserved_until[task.vec_idx] = pending_end + allowed as u64;
                    guard.last_byte_at[task.vec_idx] = Instant::now();
                    (allowed, limit)
                };
                buf.extend_from_slice(&chunk[..allowed]);

                let reached = limit.is_some_and(|l| write_offset + buf.len() as u64 > l);
                let lane_bps = lock_coord(&ctx.coord)
                    .speed_ema_bps
                    .get(task.vec_idx)
                    .copied()
                    .unwrap_or(0.0);
                let batch_limit = adaptive_write_batch_bytes(lane_bps);
                if (reached
                    || buf.len() >= batch_limit
                    || last_flush.elapsed() >= WRITE_FLUSH_INTERVAL)
                    && !flush_buffer(ctx, task, &mut buf, &mut write_offset, &mut last_flush)
                        .await?
                {
                    return Ok(StreamEnd::TakenOver);
                }
                if reached {
                    return Ok(StreamEnd::ReachedLimit);
                }
            }
        }
    }
}

/// Downloads one segment task (possibly over several chunked range requests) until the
/// live segment end is reached, ownership is lost, or an unrecoverable error occurs.
async fn run_segment_task(
    ctx: &WorkerCtx,
    task: WorkerTask,
    mut pre_resp: Option<reqwest::Response>,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<TaskEnd, HttpEngineError> {
    let mut failures = 0usize;
    loop {
        if *cancel_rx.borrow() {
            return Err(HttpEngineError::Paused);
        }
        let (offset, live_end) = {
            let mut guard = lock_coord(&ctx.coord);
            if !guard.is_owner(task) {
                return Ok(TaskEnd::TakenOver);
            }
            let seg = &guard.segments[task.vec_idx];
            let offset = seg.committed_offset();
            let live_end = seg.end_byte;
            if live_end.is_some_and(|end| offset > end) {
                guard.mark_completed(task);
                return Ok(TaskEnd::Completed);
            }
            guard.reserved_until[task.vec_idx] = offset;
            (offset, live_end)
        };

        let chunk_cap = ctx
            .cfg
            .max_request_chunk_bytes
            .filter(|c| *c > 0 && ctx.supports_range);
        let cap_end = match (live_end, chunk_cap) {
            (Some(end), Some(chunk)) => Some(end.min(offset.saturating_add(chunk - 1))),
            (Some(end), None) => Some(end),
            (None, _) => None,
        };

        let resp = match pre_resp.take() {
            Some(r) => r,
            None => {
                if offset > 0 && !ctx.supports_range {
                    return Err(HttpEngineError::TransientHttp {
                        status: None,
                        reason: "connection dropped and server does not support resuming"
                            .to_string(),
                    });
                }
                let range = match cap_end {
                    Some(e) => format!("bytes={offset}-{e}"),
                    None => format!("bytes={offset}-"),
                };
                let r = send_get_with_retry(
                    &ctx.client,
                    &ctx.url,
                    &ctx.headers,
                    Some(&range),
                    &ctx.cfg,
                    cancel_rx,
                )
                .await?;
                if offset > 0 {
                    verify_partial_content_start(&r, offset)?;
                }
                r
            }
        };

        let result =
            stream_response_into_segment(resp, ctx, task, offset, cap_end, cancel_rx).await;
        let progressed = {
            let guard = lock_coord(&ctx.coord);
            guard.segments[task.vec_idx].committed_offset() > offset
        };
        if progressed {
            failures = 0;
        }

        match result {
            Ok(StreamEnd::TakenOver) => return Ok(TaskEnd::TakenOver),
            Ok(StreamEnd::ReachedLimit) => continue,
            Ok(StreamEnd::Eof) => {
                let mut guard = lock_coord(&ctx.coord);
                if !guard.is_owner(task) {
                    return Ok(TaskEnd::TakenOver);
                }
                let seg = &guard.segments[task.vec_idx];
                match seg.end_byte {
                    None => {
                        guard.mark_completed(task);
                        return Ok(TaskEnd::Completed);
                    }
                    Some(end) if seg.committed_offset() > end => continue,
                    Some(_) if cap_end.is_some_and(|c| seg.committed_offset() > c) => continue,
                    Some(_) => {
                        drop(guard);
                        failures += 1;
                        if !ctx.supports_range || failures > ctx.cfg.max_retries {
                            return Err(HttpEngineError::TransientHttp {
                                status: None,
                                reason: "connection closed before the expected end of data"
                                    .to_string(),
                            });
                        }
                    }
                }
            }
            Err(HttpEngineError::TransientHttp { status, reason })
                if status.is_none() && ctx.supports_range =>
            {
                // Mid-stream network error: resume this segment from its committed offset.
                failures += 1;
                if failures > ctx.cfg.max_retries {
                    return Err(HttpEngineError::TransientHttp { status, reason });
                }
            }
            Err(other) => return Err(other),
        }

        let wait = backoff_for_attempt(&ctx.cfg, failures.saturating_sub(1));
        if sleep_with_cancel(wait, cancel_rx).await {
            return Err(HttpEngineError::Paused);
        }
    }
}

/// One connection worker: runs its task, then keeps claiming pending / split / takeover
/// work until nothing worthwhile remains.
async fn segment_worker(
    ctx: WorkerCtx,
    mut task: WorkerTask,
    mut pre_resp: Option<reqwest::Response>,
    mut cancel_rx: watch::Receiver<bool>,
) -> Result<(), HttpEngineError> {
    loop {
        let mut last_end = None;
        let mut lane_bps = 0.0;
        match run_segment_task(&ctx, task, pre_resp.take(), &mut cancel_rx).await {
            Ok(TaskEnd::Completed) => {
                let guard = lock_coord(&ctx.coord);
                last_end = guard.segments.get(task.vec_idx).and_then(|s| s.end_byte);
                lane_bps = guard
                    .speed_ema_bps
                    .get(task.vec_idx)
                    .copied()
                    .unwrap_or(0.0);
            }
            Ok(TaskEnd::TakenOver) => {}
            Err(err) => {
                let degrade_res = {
                    let mut guard = lock_coord(&ctx.coord);
                    if !matches!(err, HttpEngineError::Paused) && is_degradable(&err) {
                        guard.try_degrade(task)
                    } else {
                        None
                    }
                };
                if let Some(new_max_opt) = degrade_res {
                    if let (Some(new_max), Some(ref host)) = (new_max_opt, &ctx.site_host) {
                        if let Ok(db_guard) = ctx.db.lock() {
                            let _ = db_guard.record_site_degrade(host, new_max);
                        }
                    }
                    return Ok(());
                }
                let mut guard = lock_coord(&ctx.coord);
                guard.active_workers = guard.active_workers.saturating_sub(1);
                return Err(err);
            }
        }
        let next = {
            let mut guard = lock_coord(&ctx.coord);
            if guard.all_completed() {
                guard.active_workers = guard.active_workers.saturating_sub(1);
                return Ok(());
            }
            if *cancel_rx.borrow() {
                guard.active_workers = guard.active_workers.saturating_sub(1);
                return Err(HttpEngineError::Paused);
            }
            guard.claim_next_or_retire(last_end, lane_bps)
        };
        match next {
            Some(t) => task = t,
            None => return Ok(()),
        }
    }
}

fn merge_request_headers(
    db: &Arc<Mutex<Database>>,
    download_id: i64,
    override_headers: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut merged = BTreeMap::new();
    if let Ok(guard) = db.lock() {
        if let Ok(Some(json_str)) = guard.decrypt_download_headers(download_id) {
            if let Ok(map) = serde_json::from_str::<BTreeMap<String, String>>(&json_str) {
                merged.extend(map);
            }
        }
    }
    for (k, v) in override_headers {
        merged.insert(k.clone(), v.clone());
    }
    merged
}

fn extract_probe_info(resp: &reqwest::Response) -> ProbeInfo {
    let status = resp.status();
    let final_url = resp.url().as_str().to_string();
    let etag = header_str(resp.headers(), "etag").map(ToString::to_string);
    let last_modified = header_str(resp.headers(), "last-modified").map(ToString::to_string);

    let (supports_range, total_bytes) = if status == StatusCode::PARTIAL_CONTENT {
        let total = header_str(resp.headers(), "content-range")
            .and_then(parse_content_range_total)
            .or_else(|| resp.content_length());
        (total.is_some(), total)
    } else {
        (false, resp.content_length())
    };

    ProbeInfo {
        final_url,
        total_bytes,
        supports_range,
        etag,
        last_modified,
    }
}

fn filename_from_url(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let last = parsed
        .path_segments()?
        .rev()
        .find(|s| !s.trim().is_empty())?
        .to_string();
    let decoded = percent_decode_str(&last).decode_utf8_lossy().into_owned();
    if decoded.trim().is_empty() {
        None
    } else {
        Some(decoded)
    }
}

/// Lightweight metadata probe for the "new download" dialog: a single
/// `GET Range: bytes=0-0` whose body is never read.
pub async fn probe_direct_url(
    url: &str,
    headers: &BTreeMap<String, String>,
    allow_insecure_loopback: bool,
) -> Result<DirectProbeResult, HttpEngineError> {
    probe_direct_url_with_options(
        url,
        headers,
        allow_insecure_loopback,
        &HttpClientOptions {
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            ..Default::default()
        },
    )
    .await
}

/// Lightweight metadata probe with custom proxy and HTTP/2 client options.
pub async fn probe_direct_url_with_options(
    url: &str,
    headers: &BTreeMap<String, String>,
    allow_insecure_loopback: bool,
    client_opts: &HttpClientOptions,
) -> Result<DirectProbeResult, HttpEngineError> {
    let referrer = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
        .map(|(_, v)| v.as_str());
    check_http_safety_url(url, referrer)?;
    let cfg = HttpEngineConfig {
        allow_insecure_loopback,
        max_retries: 1,
        initial_backoff: Duration::from_millis(250),
        max_retry_after: Duration::from_secs(5),
        request_timeout: PROBE_TIMEOUT,
        response_header_timeout: PROBE_TIMEOUT,
        proxy: client_opts.proxy.clone(),
        enable_http2: client_opts.enable_http2,
        ..Default::default()
    };
    let target = validate_url_with_config(url, &cfg)?;
    let client = build_platform_http_client_with_options(client_opts)?;
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let resp = send_get_with_retry(
        &client,
        &target,
        headers,
        Some("bytes=0-0"),
        &cfg,
        &mut cancel_rx,
    )
    .await?;

    let status = resp.status();
    let final_url = resp.url().as_str().to_string();
    check_http_safety_url(&final_url, referrer)?;
    let hdrs = resp.headers();
    let (supports_range, total_bytes) = if status == StatusCode::PARTIAL_CONTENT {
        let total = header_str(hdrs, "content-range").and_then(parse_content_range_total);
        (total.is_some(), total)
    } else {
        (false, resp.content_length())
    };
    let content_type = header_str(hdrs, "content-type")
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let etag = header_str(hdrs, "etag").map(ToString::to_string);
    let last_modified = header_str(hdrs, "last-modified").map(ToString::to_string);
    let raw_name = header_str(hdrs, "content-disposition")
        .and_then(parse_content_disposition_filename)
        .or_else(|| filename_from_url(&final_url))
        .unwrap_or_else(|| "download".to_string());
    let masq = check_masquerading_filename(&raw_name);
    if masq.blocked {
        drop(resp);
        return Err(format_safety_block_error(&masq));
    }
    // Drop without reading the body: closes the connection immediately.
    drop(resp);

    Ok(DirectProbeResult {
        final_url,
        filename: sanitize_filename(&raw_name),
        total_bytes,
        supports_range,
        content_type,
        etag,
        last_modified,
    })
}

fn db_lock(db: &Arc<Mutex<Database>>) -> Result<MutexGuard<'_, Database>, HttpEngineError> {
    db.lock()
        .map_err(|_| DbError::Io(io::Error::other("db mutex poisoned")).into())
}

pub async fn run_http_download(
    db: Arc<Mutex<Database>>,
    req: HttpDownloadRequest,
    cfg: HttpEngineConfig,
    mut cancel_rx: watch::Receiver<bool>,
    progress_tx: Option<mpsc::UnboundedSender<HttpProgressEvent>>,
) -> Result<HttpDownloadOutcome, HttpEngineError> {
    check_http_safety_url(&req.url, req.referrer_url.as_deref())?;
    if let Some(fname) = req.save_path.file_name().and_then(|s| s.to_str()) {
        let masq = check_masquerading_filename(fname);
        if masq.blocked {
            return Err(format_safety_block_error(&masq));
        }
    }
    let _sleep_guard = SleepInhibitorGuard::acquire()?;
    let target_url = validate_url_with_config(&req.url, &cfg)?;
    let part_path = part_path_for(&req.save_path)?;
    let save_dir = req.save_path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(save_dir)?;

    let headers = merge_request_headers(&db, req.download_id, &req.headers);
    let client = build_platform_http_client_with_options(&HttpClientOptions {
        connect_timeout: DEFAULT_CONNECT_TIMEOUT,
        proxy: cfg.proxy.clone(),
        enable_http2: cfg.enable_http2,
    })?;

    let (saved_rec, saved_segs, saved_done_ranges) = {
        let guard = db_lock(&db)?;
        (
            guard.get_download(req.download_id)?,
            guard.list_segments(req.download_id)?,
            guard.get_done_ranges(req.download_id).unwrap_or_default(),
        )
    };

    let mut restarted_due_to_validator_change = false;
    let mut resumed_from_existing = false;
    let mut probe_resp: Option<reqwest::Response> = None;
    let mut probe_info: Option<ProbeInfo> = None;
    let mut work_segments: Vec<SegmentWork> = Vec::new();
    let mut initial_done_ranges: Vec<(u64, u64)> = Vec::new();
    let mut initial_free_gaps: Vec<(u64, u64)> = Vec::new();
    // vec index of the segment that receives the already-open probe response.
    let mut probe_vec_idx: Option<usize> = None;
    // Verified overlap + any trailing leftover bytes read from `probe_resp` during Refresh Link.
    let mut verified_prefix: Option<(u64, Vec<u8>)> = None;
    let mut probe_ttfb_secs = 0.1_f64;

    // Attempt resume only if we have recorded segments or done_ranges and an intact .hmdm.part file.
    if (!saved_segs.is_empty() || !saved_done_ranges.is_empty()) && part_path.is_file() {
        let already_saved_bytes: u64 = saved_segs
            .iter()
            .map(|s| s.downloaded_bytes.max(0) as u64)
            .sum();
        let is_refresh_resume = cfg.refresh_resume
            || saved_rec
                .as_ref()
                .is_some_and(|r| r.final_url.is_none() || r.url != target_url);

        let mut all_segments_already_done = false;
        let first_incomplete: Option<&SegmentRecord> = saved_segs.iter().find(|s| {
            if s.state == SegmentState::Completed {
                return false;
            }
            match s.end_byte {
                Some(end) => (s.start_byte + s.downloaded_bytes) <= end,
                None => true,
            }
        });
        if first_incomplete.is_none() {
            all_segments_already_done = true;
        }

        if all_segments_already_done {
            // H1b: Every segment already finished before an earlier crash/rename error —
            // recover straight to finalize without truncating `.hmdm.part`.
            let total_saved = saved_rec
                .as_ref()
                .and_then(|r| r.total_bytes)
                .and_then(|v| u64::try_from(v).ok())
                .or(Some(already_saved_bytes));
            resumed_from_existing = true;
            for seg in &saved_segs {
                work_segments.push(SegmentWork {
                    index: seg.segment_index,
                    start_byte: seg.start_byte as u64,
                    end_byte: seg.end_byte.map(|v| v as u64),
                    downloaded_bytes: seg.downloaded_bytes.max(0) as u64,
                    state: SegmentState::Completed,
                });
            }
            probe_info = Some(ProbeInfo {
                final_url: saved_rec
                    .as_ref()
                    .and_then(|r| r.final_url.clone())
                    .unwrap_or_else(|| target_url.clone()),
                total_bytes: total_saved,
                supports_range: true,
                etag: saved_rec.as_ref().and_then(|r| r.etag.clone()),
                last_modified: saved_rec.as_ref().and_then(|r| r.last_modified.clone()),
            });
        } else if let Some(first_seg) = first_incomplete {
            let first_seg_start = first_seg.start_byte as u64;
            let first_seg_dl = first_seg.downloaded_bytes.max(0) as u64;
            let rewind_start = apply_resume_rewind(first_seg_start, first_seg_dl);
            let range_hdr = match first_seg.end_byte {
                Some(end) => format!("bytes={rewind_start}-{end}"),
                None => format!("bytes={rewind_start}-"),
            };

            let probe_started = Instant::now();
            match send_get_with_retry(
                &client,
                &target_url,
                &headers,
                Some(&range_hdr),
                &cfg,
                &mut cancel_rx,
            )
            .await
            {
                Ok(mut resp) => {
                    probe_ttfb_secs = probe_started.elapsed().as_secs_f64().clamp(0.001, 2.0);
                    let info = extract_probe_info(&resp);
                    // M3 / P2.4: Verify Content-Range start offset and reject non-identity
                    // Content-Encoding (e.g. gzip) on 206 Partial Content responses.
                    let start_offset_err = if resp.status() == StatusCode::PARTIAL_CONTENT {
                        verify_partial_content_start(&resp, rewind_start).err()
                    } else {
                        None
                    };

                    let saved_total = saved_rec
                        .as_ref()
                        .and_then(|r| r.total_bytes)
                        .and_then(|v| u64::try_from(v).ok());
                    let saved_etag = saved_rec.as_ref().and_then(|r| r.etag.as_deref());
                    let saved_lm = saved_rec.as_ref().and_then(|r| r.last_modified.as_deref());

                    let total_matches = match (saved_total, info.total_bytes) {
                        (Some(a), Some(b)) => a == b,
                        (None, None) => true,
                        _ => false,
                    };
                    let url_changed = saved_rec.as_ref().is_some_and(|r| {
                        r.url != target_url
                            || r.final_url
                                .as_deref()
                                .is_some_and(|f| f != info.final_url.as_str())
                    });
                    let no_validators_at_all = saved_etag.is_none()
                        && saved_lm.is_none()
                        && info.etag.is_none()
                        && info.last_modified.is_none();
                    // M4: If URL changed and neither side sent ETag/Last-Modified, do NOT assume match!
                    let validators_ok = if url_changed && no_validators_at_all {
                        false
                    } else {
                        validators_match(
                            saved_etag,
                            saved_lm,
                            info.etag.as_deref(),
                            info.last_modified.as_deref(),
                        )
                    };
                    let needs_overlap_verify = (is_refresh_resume || url_changed)
                        && (!validators_ok
                            || cfg.refresh_resume
                            || saved_rec.as_ref().is_some_and(|r| r.final_url.is_none()));

                    if let Some(err) = start_offset_err {
                        let reason = err.to_string();
                        if let Ok(db_guard) = db.lock() {
                            let _ = db_guard.update_download_status(
                                req.download_id,
                                DownloadStatus::NeedsRefresh,
                                Some("SERVER_CHANGED"),
                                Some(&reason),
                            );
                        }
                        return Err(match err {
                            HttpEngineError::ServerChanged { .. } => err,
                            _ => HttpEngineError::TransientHttp {
                                status: Some(206),
                                reason,
                            },
                        });
                    }

                    if info.supports_range
                        && total_matches
                        && (validators_ok || is_refresh_resume || url_changed)
                    {
                        let mut first_seg_prefix_len: Option<u64> = None;

                        if needs_overlap_verify {
                            let overlap_len = first_seg_dl.min(RESUME_REWIND_BYTES) as usize;
                            if overlap_len > 0 {
                                let part_for_read = part_path.clone();
                                let disk_res = tokio::task::spawn_blocking(move || {
                                    let f = File::open(&part_for_read)?;
                                    let mut disk_buf = vec![0u8; overlap_len];
                                    seek_read_exact(&f, rewind_start, &mut disk_buf)?;
                                    Ok::<Vec<u8>, io::Error>(disk_buf)
                                })
                                .await
                                .map_err(|e| {
                                    HttpEngineError::Io(io::Error::other(e.to_string()))
                                })?;

                                let Ok(disk_buf) = disk_res else {
                                    let reason =
                                        "Refreshed link bytes did not match existing partial file"
                                            .to_string();
                                    if let Ok(db_guard) = db.lock() {
                                        let _ = db_guard.update_download_status(
                                            req.download_id,
                                            DownloadStatus::NeedsRefresh,
                                            Some("REFRESH_MISMATCH"),
                                            Some(&reason),
                                        );
                                    }
                                    return Err(HttpEngineError::RefreshContentMismatch { reason });
                                };

                                let mut net_buf =
                                    read_response_prefix(&mut resp, overlap_len, &mut cancel_rx)
                                        .await?;
                                if net_buf.len() < overlap_len
                                    || net_buf[..overlap_len] != disk_buf[..]
                                {
                                    let reason =
                                        "Refreshed link bytes did not match existing partial file"
                                            .to_string();
                                    if let Ok(db_guard) = db.lock() {
                                        let _ = db_guard.update_download_status(
                                            req.download_id,
                                            DownloadStatus::NeedsRefresh,
                                            Some("REFRESH_MISMATCH"),
                                            Some(&reason),
                                        );
                                    }
                                    return Err(HttpEngineError::RefreshContentMismatch { reason });
                                }

                                if let Some(end) = first_seg.end_byte.map(|v| v as u64) {
                                    let max_len = usize::try_from(
                                        end.saturating_add(1).saturating_sub(rewind_start),
                                    )
                                    .unwrap_or(usize::MAX);
                                    net_buf.truncate(max_len);
                                }
                                first_seg_prefix_len = Some(net_buf.len() as u64);
                                verified_prefix = Some((rewind_start, net_buf));
                            } else if let Some(verify_seg) =
                                saved_segs.iter().find(|s| s.downloaded_bytes > 0)
                            {
                                let v_dl = verify_seg.downloaded_bytes as u64;
                                let v_overlap = v_dl.min(RESUME_REWIND_BYTES) as usize;
                                let v_rewind =
                                    apply_resume_rewind(verify_seg.start_byte as u64, v_dl);
                                let v_end = v_rewind + v_overlap as u64 - 1;
                                let part_for_read = part_path.clone();
                                let disk_res = tokio::task::spawn_blocking(move || {
                                    let f = File::open(&part_for_read)?;
                                    let mut disk_buf = vec![0u8; v_overlap];
                                    seek_read_exact(&f, v_rewind, &mut disk_buf)?;
                                    Ok::<Vec<u8>, io::Error>(disk_buf)
                                })
                                .await
                                .map_err(|e| {
                                    HttpEngineError::Io(io::Error::other(e.to_string()))
                                })?;

                                let Ok(disk_buf) = disk_res else {
                                    let reason =
                                        "Refreshed link bytes did not match existing partial file"
                                            .to_string();
                                    if let Ok(db_guard) = db.lock() {
                                        let _ = db_guard.update_download_status(
                                            req.download_id,
                                            DownloadStatus::NeedsRefresh,
                                            Some("REFRESH_MISMATCH"),
                                            Some(&reason),
                                        );
                                    }
                                    return Err(HttpEngineError::RefreshContentMismatch { reason });
                                };

                                let v_range = format!("bytes={v_rewind}-{v_end}");
                                let mut v_resp = send_get_with_retry(
                                    &client,
                                    &target_url,
                                    &headers,
                                    Some(&v_range),
                                    &cfg,
                                    &mut cancel_rx,
                                )
                                .await
                                .map_err(|e| attach_downloaded_zero(e, already_saved_bytes))?;
                                verify_partial_content_start(&v_resp, v_rewind)?;
                                let v_net =
                                    read_response_prefix(&mut v_resp, v_overlap, &mut cancel_rx)
                                        .await?;
                                if v_net.len() < v_overlap || v_net[..v_overlap] != disk_buf[..] {
                                    let reason =
                                        "Refreshed link bytes did not match existing partial file"
                                            .to_string();
                                    if let Ok(db_guard) = db.lock() {
                                        let _ = db_guard.update_download_status(
                                            req.download_id,
                                            DownloadStatus::NeedsRefresh,
                                            Some("REFRESH_MISMATCH"),
                                            Some(&reason),
                                        );
                                    }
                                    return Err(HttpEngineError::RefreshContentMismatch { reason });
                                }
                            }
                        }

                        resumed_from_existing = true;
                        for seg in &saved_segs {
                            let s_start = seg.start_byte as u64;
                            let s_end = seg.end_byte.map(|v| v as u64);
                            let seg_dl = seg.downloaded_bytes as u64;
                            let is_done = seg.state == SegmentState::Completed
                                || s_end.is_some_and(|e| s_start + seg_dl > e);
                            if is_done {
                                work_segments.push(SegmentWork {
                                    index: seg.segment_index,
                                    start_byte: s_start,
                                    end_byte: s_end,
                                    downloaded_bytes: seg_dl,
                                    state: SegmentState::Completed,
                                });
                            } else if seg.id == first_seg.id {
                                let r_start = apply_resume_rewind(s_start, seg_dl);
                                let new_dl = match first_seg_prefix_len {
                                    Some(prefix_len) => (r_start + prefix_len) - s_start,
                                    None => r_start - s_start,
                                };
                                let seg_done_now = s_end.is_some_and(|e| s_start + new_dl > e);
                                if !seg_done_now && probe_vec_idx.is_none() {
                                    probe_vec_idx = Some(work_segments.len());
                                }
                                work_segments.push(SegmentWork {
                                    index: seg.segment_index,
                                    start_byte: s_start,
                                    end_byte: s_end,
                                    downloaded_bytes: new_dl,
                                    state: if seg_done_now {
                                        SegmentState::Completed
                                    } else {
                                        SegmentState::Pending
                                    },
                                });
                            } else {
                                let r_start = apply_resume_rewind(s_start, seg_dl);
                                work_segments.push(SegmentWork {
                                    index: seg.segment_index,
                                    start_byte: s_start,
                                    end_byte: s_end,
                                    downloaded_bytes: r_start - s_start,
                                    state: SegmentState::Pending,
                                });
                            }
                        }
                        let mut excluded = saved_done_ranges.clone();
                        for s in &work_segments {
                            if let Some(e) = s.end_byte {
                                excluded.push((s.start_byte, e));
                            }
                        }
                        initial_done_ranges = saved_done_ranges.clone();
                        if let Some(total) =
                            info.total_bytes.filter(|&t| t > 0 && info.supports_range)
                        {
                            if !initial_done_ranges.is_empty() {
                                initial_free_gaps = subtract_intervals((0, total - 1), &excluded);
                            }
                        }
                        probe_resp = Some(resp);
                        probe_info = Some(info);
                    } else if !cfg.allow_restart_on_validator_change {
                        let reason = if is_refresh_resume {
                            "Refreshed link size or range capability did not match existing partial file"
                        } else {
                            "Server response changed (size, validator, or range support); partial file preserved"
                        }
                        .to_string();
                        let code = if is_refresh_resume {
                            "REFRESH_MISMATCH"
                        } else {
                            "SERVER_CHANGED"
                        };
                        if let Ok(db_guard) = db.lock() {
                            let _ = db_guard.update_download_status(
                                req.download_id,
                                DownloadStatus::NeedsRefresh,
                                Some(code),
                                Some(&reason),
                            );
                        }
                        return Err(if is_refresh_resume {
                            HttpEngineError::RefreshContentMismatch { reason }
                        } else {
                            HttpEngineError::ServerChanged { reason }
                        });
                    } else {
                        restarted_due_to_validator_change = true;
                        if let Ok(guard) = db.lock() {
                            let _ = guard.clear_segments(req.download_id);
                        }
                        // If server sent a 200 OK from byte 0 (non-range fallback), keep it as Segment 0.
                        if !info.supports_range {
                            probe_resp = Some(resp);
                            probe_info = Some(info);
                        }
                    }
                }
                Err(HttpEngineError::TransientHttp {
                    status: Some(416), ..
                }) => {
                    if !cfg.allow_restart_on_validator_change {
                        let reason = if is_refresh_resume {
                            "Refreshed link rejected byte range (HTTP 416)"
                        } else {
                            "Server rejected byte range (HTTP 416); partial file preserved"
                        }
                        .to_string();
                        let code = if is_refresh_resume {
                            "REFRESH_MISMATCH"
                        } else {
                            "SERVER_CHANGED"
                        };
                        if let Ok(db_guard) = db.lock() {
                            let _ = db_guard.update_download_status(
                                req.download_id,
                                DownloadStatus::NeedsRefresh,
                                Some(code),
                                Some(&reason),
                            );
                        }
                        return Err(if is_refresh_resume {
                            HttpEngineError::RefreshContentMismatch { reason }
                        } else {
                            HttpEngineError::ServerChanged { reason }
                        });
                    }
                    restarted_due_to_validator_change = true;
                    if let Ok(guard) = db.lock() {
                        let _ = guard.clear_segments(req.download_id);
                    }
                }
                Err(err) => return Err(attach_downloaded_zero(err, already_saved_bytes)),
            }
        }
    }

    if !resumed_from_existing {
        let resp = match probe_resp.take() {
            Some(existing) => existing,
            None => {
                let probe_started = Instant::now();
                let r = send_get_with_retry(
                    &client,
                    &target_url,
                    &headers,
                    Some("bytes=0-"),
                    &cfg,
                    &mut cancel_rx,
                )
                .await
                .map_err(|e| attach_downloaded_zero(e, 0))?;
                probe_ttfb_secs = probe_started.elapsed().as_secs_f64().clamp(0.001, 2.0);
                r
            }
        };
        let info = probe_info
            .take()
            .unwrap_or_else(|| extract_probe_info(&resp));

        check_disk_preflight(save_dir, info.total_bytes, DownloadSourceKind::Direct)?;

        let learned_cap = host_from_url(&info.final_url).and_then(|h| {
            db.lock()
                .ok()
                .and_then(|g| g.get_site_max_connections(&h).ok().flatten())
        });
        let requested_segments = if cfg.segment_count == 0 {
            MAX_STATIC_SEGMENTS
        } else {
            cfg.segment_count.clamp(1, MAX_STATIC_SEGMENTS)
        };
        let effective_segments = match learned_cap {
            Some(cap) => requested_segments.min(cap).max(1),
            None => requested_segments,
        };
        let initial_workers =
            initial_workers_for_size(info.total_bytes, info.supports_range, effective_segments);
        let max_lease_bytes = max_chunk_for_host(
            host_from_url(&info.final_url).as_deref(),
            cfg.max_request_chunk_bytes,
        );

        let (planned, gaps) = plan_initial_leases(
            info.total_bytes,
            info.supports_range,
            initial_workers,
            effective_segments,
            max_lease_bytes,
            probe_ttfb_secs,
        );
        work_segments = planned
            .iter()
            .map(|&(index, start_byte, end_byte)| SegmentWork {
                index,
                start_byte,
                end_byte,
                downloaded_bytes: 0,
                state: SegmentState::Pending,
            })
            .collect();
        initial_done_ranges = Vec::new();
        initial_free_gaps = gaps;
        probe_vec_idx = Some(0);
        probe_resp = Some(resp);
        probe_info = Some(info);
    } else if let Some(ref info) = probe_info {
        let already: u64 = work_segments.iter().map(|s| s.downloaded_bytes).sum();
        let remaining = info.total_bytes.map(|t| t.saturating_sub(already));
        check_disk_preflight(save_dir, remaining, DownloadSourceKind::Direct)?;
    }

    let info = probe_info.expect("probe_info must be populated");
    let site_host = host_from_url(&info.final_url);
    let learned_cap = site_host.as_deref().and_then(|h| {
        db.lock()
            .ok()
            .and_then(|g| g.get_site_max_connections(h).ok().flatten())
    });

    let truncate_part = !resumed_from_existing;
    let file = Arc::new(
        OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(truncate_part)
            .open(&part_path)?,
    );
    if truncate_part && info.total_bytes.is_some() {
        let _ = enable_ntfs_sparse(&file);
    }
    if let Some((offset, bytes)) = verified_prefix {
        if !bytes.is_empty() {
            let f_write = file.clone();
            tokio::task::spawn_blocking(move || seek_write_all(&f_write, offset, &bytes))
                .await
                .map_err(|e| HttpEngineError::Io(io::Error::other(e.to_string())))??;
        }
    }

    {
        let mut guard = db_lock(&db)?;
        let fname = req
            .save_path
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| "download.bin".to_string());
        guard.update_download_metadata(
            req.download_id,
            Some(&info.final_url),
            &fname,
            &req.save_path.display().to_string(),
            info.total_bytes.and_then(|v| i64::try_from(v).ok()),
            false,
            info.etag.as_deref(),
            info.last_modified.as_deref(),
            info.supports_range,
        )?;
        let initial_snap: Vec<SegmentInput> =
            work_segments.iter().map(SegmentWork::to_input).collect();
        guard.upsert_segments(req.download_id, &initial_snap)?;
        guard.update_download_status(req.download_id, DownloadStatus::Downloading, None, None)?;
    }

    let dynamic = info.supports_range && info.total_bytes.is_some();
    let max_workers = if info.supports_range {
        let requested = if cfg.segment_count == 0 {
            MAX_STATIC_SEGMENTS
        } else {
            cfg.segment_count.clamp(1, MAX_STATIC_SEGMENTS)
        };
        match learned_cap {
            Some(cap) => requested.min(cap).max(1),
            None => requested,
        }
    } else {
        1
    };
    let max_lease_bytes = max_chunk_for_host(site_host.as_deref(), cfg.max_request_chunk_bytes);
    let split_eta_gate_secs = if probe_ttfb_secs < 0.05 {
        (4.0 * probe_ttfb_secs + 0.25).clamp(0.35, 3.0)
    } else {
        (6.0 * probe_ttfb_secs + 0.50).clamp(0.35, 4.0)
    };
    let ramp_window = Duration::from_secs_f64((2.0 * probe_ttfb_secs).clamp(0.20, 0.75));
    let ramp_eta_gate_secs = (4.0 * probe_ttfb_secs + ramp_window.as_secs_f64()).max(1.0);
    let coord = Arc::new(Mutex::new(SegmentCoordinator::new(
        work_segments,
        initial_done_ranges,
        initial_free_gaps,
        info.total_bytes,
        probe_ttfb_secs,
        max_lease_bytes,
        max_workers,
        dynamic,
        split_eta_gate_secs,
    )));
    let limiter = cfg
        .speed_limit_bps
        .filter(|bps| *bps > 0)
        .map(|bps| Arc::new(RateLimiter::new(bps)));
    let ctx = WorkerCtx {
        client: client.clone(),
        url: info.final_url.clone(),
        headers: headers.clone(),
        cfg: cfg.clone(),
        file: file.clone(),
        coord: coord.clone(),
        db: db.clone(),
        site_host: site_host.clone(),
        limiter,
        supports_range: info.supports_range,
    };

    let mut join_set: JoinSet<Result<(), HttpEngineError>> = JoinSet::new();

    // Initial workers: the probe segment first (reusing the open response), then the rest
    // of the incomplete segments up to `max_workers`; any remainder stays Pending.
    {
        let mut initial: Vec<(WorkerTask, Option<reqwest::Response>)> = Vec::new();
        let mut guard = lock_coord(&coord);
        if let Some(pi) = probe_vec_idx {
            if guard.segments.get(pi).is_some_and(|s| !s.is_done()) {
                let t = guard.assign(pi);
                initial.push((t, probe_resp.take()));
            }
        }
        while initial.len() < guard.max_workers {
            let Some(i) = guard.first_pending() else {
                break;
            };
            let t = guard.assign(i);
            initial.push((t, None));
        }
        guard.record_active_workers(initial.len());
        drop(guard);
        for (task, pre) in initial {
            join_set.spawn(segment_worker(ctx.clone(), task, pre, cancel_rx.clone()));
        }
    }
    drop(probe_resp);

    let start_instant = Instant::now();
    let baseline_bytes = lock_coord(&coord).total_downloaded();
    let initial_active = lock_coord(&coord).active_workers;
    let mut ramp_phase = if dynamic && initial_active < max_workers {
        RampPhase::Ramping
    } else {
        RampPhase::Hold
    };
    let mut ramp_prev_bytes = baseline_bytes;
    let mut ramp_prev_at = start_instant;
    let mut ramp_prev_sample: Option<(usize, f64)> = None;
    let ramp_settle = Duration::from_secs_f64(probe_ttfb_secs.clamp(0.05, 0.30));
    let mut ramp_warmed_up = false;
    let mut ramp_tick =
        tokio::time::interval_at(tokio::time::Instant::now() + ramp_settle, ramp_window);
    ramp_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut tick = tokio::time::interval(cfg.checkpoint_interval);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    tick.tick().await;

    let mut terminal_err: Option<HttpEngineError> = None;

    loop {
        if join_set.is_empty() {
            if terminal_err.is_some() || *cancel_rx.borrow() {
                break;
            }
            // Safety net: respawn workers for any segment left Pending (e.g. after a
            // degraded 429/403 when the surviving peers already retired).
            let respawn: Vec<WorkerTask> = {
                let mut guard = lock_coord(&coord);
                let mut tasks = Vec::new();
                while tasks.len() < guard.max_workers {
                    let Some(i) = guard.first_pending() else {
                        break;
                    };
                    tasks.push(guard.assign(i));
                }
                guard.active_workers = tasks.len();
                tasks
            };
            if respawn.is_empty() {
                break;
            }
            for task in respawn {
                join_set.spawn(segment_worker(ctx.clone(), task, None, cancel_rx.clone()));
            }
        }

        tokio::select! {
            res = join_set.join_next() => {
                match res {
                    Some(Ok(Ok(()))) | None => {}
                    Some(Ok(Err(err))) => {
                        if matches!(err, HttpEngineError::Paused) {
                            if terminal_err.is_none() {
                                terminal_err = Some(HttpEngineError::Paused);
                            }
                        } else {
                            terminal_err = Some(err);
                            join_set.abort_all();
                            while join_set.join_next().await.is_some() {}
                            break;
                        }
                    }
                    Some(Err(join_err)) => {
                        if !join_err.is_cancelled() && terminal_err.is_none() {
                            terminal_err = Some(HttpEngineError::Io(io::Error::other(join_err.to_string())));
                            join_set.abort_all();
                            while join_set.join_next().await.is_some() {}
                            break;
                        }
                    }
                }
            }
            _ = ramp_tick.tick(), if ramp_phase == RampPhase::Ramping && info.total_bytes.is_some() => {
                let total_bytes = info.total_bytes.unwrap_or(0);
                let dt = ramp_prev_at.elapsed().as_secs_f64().max(0.001);
                let (degraded, active_workers, coord_max, dl_bytes) = {
                    let guard = lock_coord(&coord);
                    (
                        guard.degraded,
                        guard.active_workers,
                        guard.max_workers,
                        guard.total_received(),
                    )
                };
                if !ramp_warmed_up {
                    ramp_warmed_up = true;
                    ramp_prev_bytes = dl_bytes;
                    ramp_prev_at = Instant::now();
                    continue;
                }
                let delta = dl_bytes.saturating_sub(ramp_prev_bytes);
                let rate_bps = delta as f64 / dt;
                let remaining_bytes = total_bytes.saturating_sub(dl_bytes);
                let action = decide_ramp_action(RampDecisionInput {
                    degraded,
                    active_workers,
                    max_workers: coord_max,
                    rate_bps,
                    prev_sample: ramp_prev_sample,
                    remaining_bytes,
                    eta_gate_secs: ramp_eta_gate_secs,
                    probe_ttfb_secs,
                    speed_limit_bps: cfg.speed_limit_bps,
                });
                match action {
                    RampAction::Wait => {}
                    RampAction::Hold { soft_cap } => {
                        ramp_phase = RampPhase::Hold;
                        let mut guard = lock_coord(&coord);
                        if !guard.degraded {
                            guard.soft_worker_cap = Some(soft_cap);
                        }
                    }
                    RampAction::Grow { next_workers } => {
                        ramp_prev_bytes = dl_bytes;
                        ramp_prev_at = Instant::now();
                        ramp_prev_sample = Some((active_workers, rate_bps));
                        let spawned_tasks: Vec<WorkerTask> = {
                            let mut guard = lock_coord(&coord);
                            let mut out = Vec::new();
                            while guard.active_workers < next_workers {
                                let Some(task) = guard.claim_for_ramp() else {
                                    ramp_phase = RampPhase::Hold;
                                    break;
                                };
                                out.push(task);
                            }
                            out
                        };
                        for task in spawned_tasks {
                            join_set.spawn(segment_worker(
                                ctx.clone(),
                                task,
                                None,
                                cancel_rx.clone(),
                            ));
                        }
                    }
                }
            }
            _ = tick.tick() => {
                let f_sync = file.clone();
                let _ = tokio::task::spawn_blocking(move || f_sync.sync_data()).await;

                let (snap, speeds, dl_bytes) = {
                    let guard = lock_coord(&coord);
                    guard.snapshot()
                };
                if let Ok(mut db_guard) = db.lock() {
                    let (done_r, active_leases) = lock_coord(&coord).checkpoint_state();
                    if done_r.is_empty() {
                        let _ = db_guard.upsert_segments(req.download_id, &snap);
                    } else {
                        let _ =
                            db_guard.save_lease_checkpoint(req.download_id, &done_r, &active_leases);
                    }
                }

                if let Some(tx) = &progress_tx {
                    let elapsed = start_instant.elapsed().as_secs_f64().max(0.001);
                    let delta = dl_bytes.saturating_sub(baseline_bytes);
                    let speed = delta as f64 / elapsed;
                    let eta_seconds = info.total_bytes.and_then(|tot| {
                        if speed > 1.0 && tot > dl_bytes {
                            Some(((tot - dl_bytes) as f64 / speed).ceil() as u64)
                        } else {
                            None
                        }
                    });
                    let _ = tx.send(HttpProgressEvent {
                        download_id: req.download_id,
                        downloaded_bytes: dl_bytes,
                        total_bytes: info.total_bytes,
                        speed_bytes_per_sec: speed,
                        eta_seconds,
                        segments: snap,
                        segment_speeds: speeds,
                    });
                }
            }
        }
    }

    // Flush OS buffers before persisting final state to SQLite, and clear sparse flag.
    {
        let f_sync = file.clone();
        let should_clear_sparse = terminal_err.is_none();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = f_sync.sync_data();
            if should_clear_sparse {
                let _ = disable_ntfs_sparse(&f_sync);
            }
        })
        .await;
    }

    if matches!(terminal_err, Some(HttpEngineError::Paused)) && lock_coord(&coord).all_completed() {
        terminal_err = None;
    }

    if terminal_err.is_none() {
        let guard = lock_coord(&coord);
        if guard
            .segments
            .iter()
            .any(|s| !s.is_done() && s.end_byte.is_some())
        {
            terminal_err = Some(if *cancel_rx.borrow() {
                HttpEngineError::Paused
            } else {
                HttpEngineError::TransientHttp {
                    status: None,
                    reason: "download ended with incomplete segments".to_string(),
                }
            });
        }
    }

    drop(ctx);

    if let Some(err) = terminal_err {
        let (mut snap, _, total_dl) = lock_coord(&coord).snapshot();
        let err = attach_downloaded_zero(err, total_dl);
        let is_paused = matches!(err, HttpEngineError::Paused);
        for seg in &mut snap {
            if seg.state == SegmentState::Active {
                seg.state = if is_paused {
                    SegmentState::Pending
                } else {
                    SegmentState::Failed
                };
            }
        }

        if let Ok(mut db_guard) = db.lock() {
            let _ = db_guard.upsert_segments(req.download_id, &snap);
            match &err {
                HttpEngineError::ContentSafetyBlocked(reason) => {
                    let _ = db_guard.update_download_status(
                        req.download_id,
                        DownloadStatus::Failed,
                        Some("CONTENT_SAFETY_BLOCKED"),
                        Some(reason),
                    );
                }
                HttpEngineError::Paused => {
                    let _ = db_guard.update_download_status(
                        req.download_id,
                        DownloadStatus::Paused,
                        None,
                        None,
                    );
                }
                HttpEngineError::BlockedOrExpired { status, reason } => {
                    let code = format!("HTTP_{status}");
                    let _ = db_guard.update_download_status(
                        req.download_id,
                        DownloadStatus::NeedsRefresh,
                        Some(&code),
                        Some(reason),
                    );
                }
                HttpEngineError::RefreshContentMismatch { reason } => {
                    let _ = db_guard.update_download_status(
                        req.download_id,
                        DownloadStatus::NeedsRefresh,
                        Some("REFRESH_MISMATCH"),
                        Some(reason),
                    );
                }
                HttpEngineError::PermanentHttp { status, reason, .. } => {
                    let code = format!("HTTP_{status}");
                    let _ = db_guard.update_download_status(
                        req.download_id,
                        DownloadStatus::Failed,
                        Some(&code),
                        Some(reason),
                    );
                }
                other => {
                    let _ = db_guard.update_download_status(
                        req.download_id,
                        DownloadStatus::Failed,
                        Some("HTTP_ENGINE_ERROR"),
                        Some(&other.to_string()),
                    );
                }
            }
        }
        drop(file);
        return Err(err);
    }

    // Release file lock on Windows before atomic rename.
    drop(file);

    let (final_snap, final_dl_bytes, was_degraded, peak_workers_used) = {
        let mut guard = lock_coord(&coord);
        for seg in guard.segments.iter_mut() {
            seg.state = SegmentState::Completed;
        }
        let (snap, _, total) = guard.snapshot();
        (snap, total, guard.degraded, guard.peak_workers_used)
    };
    let final_speeds = vec![0.0; final_snap.len()];

    // Defense-in-depth: never rename a bare DASH/MP4 fragment (`moof`/`sidx`/`styp`) to `.mp4`.
    let is_mp4_target = req
        .save_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("mp4"));
    if is_mp4_target && is_mp4_fragment_only(&part_path) {
        let reason =
            "Downloaded MP4 is a media fragment only (moof/sidx without ftyp/moov)".to_string();
        if let Ok(db_guard) = db.lock() {
            let _ = db_guard.update_download_status(
                req.download_id,
                DownloadStatus::Failed,
                Some("MP4_FRAGMENT_ONLY"),
                Some(&reason),
            );
        }
        return Err(HttpEngineError::ServerChanged { reason });
    }

    let final_path = resolve_unique_final_path(&req.save_path);
    std::fs::rename(&part_path, &final_path)?;

    apply_mark_of_the_web(&final_path, &info.final_url, req.referrer_url.as_deref())?;

    let final_total = info.total_bytes.unwrap_or(final_dl_bytes);
    {
        let mut db_guard = db_lock(&db)?;
        let final_name = final_path
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| "download.bin".to_string());
        db_guard.update_download_metadata(
            req.download_id,
            Some(&info.final_url),
            &final_name,
            &final_path.display().to_string(),
            i64::try_from(final_total).ok(),
            false,
            info.etag.as_deref(),
            info.last_modified.as_deref(),
            info.supports_range,
        )?;
        db_guard.upsert_segments(req.download_id, &final_snap)?;
        if final_total > 0 {
            let _ = db_guard.update_done_ranges(req.download_id, &[(0, final_total - 1)]);
        }
        db_guard.update_download_status(req.download_id, DownloadStatus::Completed, None, None)?;
        if !was_degraded {
            if let Some(ref host) = site_host {
                let _ = db_guard.record_site_success(host);
            }
        }
    }

    if let Some(tx) = &progress_tx {
        let _ = tx.send(HttpProgressEvent {
            download_id: req.download_id,
            downloaded_bytes: final_dl_bytes,
            total_bytes: Some(final_total),
            speed_bytes_per_sec: 0.0,
            eta_seconds: Some(0),
            segments: final_snap,
            segment_speeds: final_speeds,
        });
    }

    Ok(HttpDownloadOutcome {
        final_path,
        final_url: info.final_url,
        total_bytes: final_total,
        supports_range: info.supports_range,
        restarted_due_to_validator_change,
        peak_workers_used,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_first_window_doubles_when_eta_exceeds_gate() {
        let action = decide_ramp_action(RampDecisionInput {
            degraded: false,
            active_workers: INITIAL_RAMP_WORKERS,
            max_workers: 16,
            rate_bps: 1_000_000.0,
            prev_sample: None,
            remaining_bytes: 8 * 1024 * 1024,
            eta_gate_secs: 1.0,
            probe_ttfb_secs: 0.2,
            speed_limit_bps: None,
        });
        assert_eq!(action, RampAction::Grow { next_workers: 8 });
    }

    #[test]
    fn ramp_linear_scaling_low_latency_jumps_4x_clamped() {
        let action = decide_ramp_action(RampDecisionInput {
            degraded: false,
            active_workers: 8,
            max_workers: 16,
            rate_bps: 2_000_000.0,
            prev_sample: Some((4, 1_000_000.0)),
            remaining_bytes: 10 * 1024 * 1024,
            eta_gate_secs: 1.0,
            probe_ttfb_secs: 0.005,
            speed_limit_bps: None,
        });
        assert_eq!(action, RampAction::Grow { next_workers: 16 });
    }

    #[test]
    fn ramp_linear_scaling_high_latency_doubles() {
        let action = decide_ramp_action(RampDecisionInput {
            degraded: false,
            active_workers: 4,
            max_workers: 16,
            rate_bps: 2_000_000.0,
            prev_sample: Some((2, 1_000_000.0)),
            remaining_bytes: 20 * 1024 * 1024,
            eta_gate_secs: 1.5,
            probe_ttfb_secs: 0.25,
            speed_limit_bps: None,
        });
        assert_eq!(action, RampAction::Grow { next_workers: 8 });
    }

    #[test]
    fn ramp_moderate_scaling_grows_by_half() {
        // active doubled (4 -> 8, worker_growth = 1.0), rate grew +40% (marginal_eff = 0.40)
        let action = decide_ramp_action(RampDecisionInput {
            degraded: false,
            active_workers: 8,
            max_workers: 16,
            rate_bps: 1_400_000.0,
            prev_sample: Some((4, 1_000_000.0)),
            remaining_bytes: 20 * 1024 * 1024,
            eta_gate_secs: 1.0,
            probe_ttfb_secs: 0.2,
            speed_limit_bps: None,
        });
        assert_eq!(action, RampAction::Grow { next_workers: 12 });
    }

    #[test]
    fn ramp_saturated_link_holds_at_prev_workers() {
        let action = decide_ramp_action(RampDecisionInput {
            degraded: false,
            active_workers: 8,
            max_workers: 16,
            rate_bps: 2_700_000.0,
            prev_sample: Some((4, 2_700_000.0)),
            remaining_bytes: 8 * 1024 * 1024,
            eta_gate_secs: 1.0,
            probe_ttfb_secs: 0.2,
            speed_limit_bps: None,
        });
        assert_eq!(action, RampAction::Hold { soft_cap: 4 });
    }

    #[test]
    fn ramp_binding_speed_limiter_holds_at_active_workers() {
        let action = decide_ramp_action(RampDecisionInput {
            degraded: false,
            active_workers: 4,
            max_workers: 16,
            rate_bps: 480_000.0,
            prev_sample: None,
            remaining_bytes: 10 * 1024 * 1024,
            eta_gate_secs: 1.0,
            probe_ttfb_secs: 0.1,
            speed_limit_bps: Some(512_000),
        });
        assert_eq!(action, RampAction::Hold { soft_cap: 4 });
    }

    #[test]
    fn ramp_short_remaining_eta_holds_at_active_workers() {
        let action = decide_ramp_action(RampDecisionInput {
            degraded: false,
            active_workers: 4,
            max_workers: 16,
            rate_bps: 5_000_000.0,
            prev_sample: None,
            remaining_bytes: 2 * 1024 * 1024,
            eta_gate_secs: 1.0,
            probe_ttfb_secs: 0.1,
            speed_limit_bps: None,
        });
        assert_eq!(action, RampAction::Hold { soft_cap: 4 });
    }

    #[test]
    fn ramp_zero_rate_waits_without_adding_workers() {
        let action = decide_ramp_action(RampDecisionInput {
            degraded: false,
            active_workers: 4,
            max_workers: 16,
            rate_bps: 0.0,
            prev_sample: None,
            remaining_bytes: 10 * 1024 * 1024,
            eta_gate_secs: 1.0,
            probe_ttfb_secs: 0.2,
            speed_limit_bps: None,
        });
        assert_eq!(action, RampAction::Wait);
    }

    #[test]
    fn build_header_map_forces_identity_accept_encoding() {
        let mut h = BTreeMap::new();
        h.insert(
            "Accept-Encoding".to_string(),
            "gzip, deflate, br".to_string(),
        );
        h.insert("Referer".to_string(), "https://example.com".to_string());
        let map = build_header_map(&h, None);
        assert_eq!(
            map.get(reqwest::header::ACCEPT_ENCODING)
                .and_then(|v| v.to_str().ok()),
            Some("identity")
        );
        assert_eq!(
            map.get("referer").and_then(|v| v.to_str().ok()),
            Some("https://example.com")
        );
    }

    #[test]
    fn ramp_fast_workers_hold_on_short_download_while_slow_workers_grow() {
        let fast_action = decide_ramp_action(RampDecisionInput {
            degraded: false,
            active_workers: 4,
            max_workers: 16,
            rate_bps: 3_000_000.0,
            prev_sample: None,
            remaining_bytes: 7 * 1024 * 1024,
            eta_gate_secs: 1.68,
            probe_ttfb_secs: 0.28,
            speed_limit_bps: None,
        });
        assert_eq!(fast_action, RampAction::Hold { soft_cap: 4 });

        let slow_action = decide_ramp_action(RampDecisionInput {
            degraded: false,
            active_workers: 4,
            max_workers: 16,
            rate_bps: 1_024_000.0,
            prev_sample: None,
            remaining_bytes: 2_560 * 1024,
            eta_gate_secs: 1.68,
            probe_ttfb_secs: 0.28,
            speed_limit_bps: None,
        });
        assert_eq!(slow_action, RampAction::Grow { next_workers: 8 });
    }

    #[test]
    fn host_lease_sizing_and_initial_workers_scale_universally() {
        assert_eq!(
            max_chunk_for_host(Some("rr1---sn-abcd.googlevideo.com"), None),
            GOOGLEVIDEO_MAX_LEASE_BYTES
        );
        assert_eq!(
            max_chunk_for_host(Some("instagram.fcai19-7.fna.fbcdn.net"), None),
            THROTTLED_HOST_MAX_LEASE_BYTES
        );
        assert_eq!(
            max_chunk_for_host(Some("cdn.example.com"), None),
            DEFAULT_MAX_LEASE_BYTES
        );

        assert_eq!(initial_workers_for_size(Some(512 * 1024), true, 32), 1);
        assert_eq!(initial_workers_for_size(Some(1024 * 1024), true, 32), 4);
        assert_eq!(initial_workers_for_size(Some(4 * 1024 * 1024), true, 32), 4);
        assert_eq!(
            initial_workers_for_size(Some(100 * 1024 * 1024), true, 32),
            8
        );

        // 50 GB file with 5 MB/s lane -> ~50 MiB lease (10s target)
        let lease_50gb = compute_lease_bytes(
            5.0 * 1024.0 * 1024.0,
            0.1,
            50u64 * 1024 * 1024 * 1024,
            32,
            DEFAULT_MAX_LEASE_BYTES,
        );
        assert_eq!(lease_50gb, 50 * 1024 * 1024);

        // googlevideo caps at 10 MiB even on fast lanes
        let lease_gv = compute_lease_bytes(
            20.0 * 1024.0 * 1024.0,
            0.05,
            2u64 * 1024 * 1024 * 1024,
            16,
            GOOGLEVIDEO_MAX_LEASE_BYTES,
        );
        assert_eq!(lease_gv, GOOGLEVIDEO_MAX_LEASE_BYTES);

        assert_eq!(adaptive_write_batch_bytes(500_000.0), WRITE_BATCH_BYTES);
        assert_eq!(
            adaptive_write_batch_bytes(3.0 * 1024.0 * 1024.0),
            WRITE_BATCH_FAST_BYTES
        );
        assert_eq!(
            adaptive_write_batch_bytes(10.0 * 1024.0 * 1024.0),
            WRITE_BATCH_ULTRA_BYTES
        );
    }

    #[test]
    fn coordinator_renews_contiguous_leases_and_keeps_segments_bounded() {
        let total = 200u64 * 1024 * 1024;
        let (planned, gaps) = plan_initial_leases(total.into(), true, 2, 4, 16 * 1024 * 1024, 0.1);
        assert_eq!(planned.len(), 2);
        assert_eq!(gaps.len(), 1);

        let works: Vec<SegmentWork> = planned
            .iter()
            .map(|&(idx, s, e)| SegmentWork {
                index: idx,
                start_byte: s,
                end_byte: e,
                downloaded_bytes: 0,
                state: SegmentState::Pending,
            })
            .collect();
        let mut coord = SegmentCoordinator::new(
            works,
            vec![],
            gaps,
            Some(total),
            0.1,
            16 * 1024 * 1024,
            4,
            true,
            1.0,
        );
        let t0 = coord.assign(0);
        let _t1 = coord.assign(1);
        coord.record_active_workers(2);
        let end0 = coord.segments[t0.vec_idx].end_byte.unwrap();
        coord.segments[t0.vec_idx].downloaded_bytes =
            end0 - coord.segments[t0.vec_idx].start_byte + 1;
        coord.record_lease_completed(t0);
        let next = coord
            .claim_next_or_retire(Some(end0), 1024.0 * 1024.0)
            .expect("next lease");
        assert!(
            coord.segments[next.vec_idx].start_byte > end0,
            "lease should advance into remaining gap"
        );
        assert!(
            coord.segments.len() <= 4,
            "completed slot must be reused so segments stay bounded"
        );
        assert!(!coord.done_ranges.is_empty());
    }

    #[test]
    fn rate_limiter_refund_restores_unused_tokens_clamped_to_burst() {
        let limiter = RateLimiter::new(512 * 1024);
        let wait1 = limiter.reserve(64 * 1024);
        assert!(
            wait1 >= Duration::from_millis(100),
            "reserving 64 KiB at 512 KiB/s from empty bucket should wait ~125ms, got {wait1:?}"
        );

        // Refund the unused 64 KiB (e.g., TakenOver / shrunk split while sleeping).
        limiter.refund(64 * 1024);
        let wait2 = limiter.reserve(32 * 1024);
        assert!(
            wait2 < Duration::from_millis(100),
            "after refund, 32 KiB should only wait ~62.5ms (not ~187.5ms), got {wait2:?}"
        );

        // Over-refunding must clamp to burst (bps / 4 = 128 KiB), never allowing unbounded burst.
        limiter.refund(10 * 1024 * 1024);
        let wait3 = limiter.reserve(256 * 1024);
        assert!(
            wait3 >= Duration::from_millis(200),
            "clamped 128 KiB burst minus 256 KiB should still wait ~250ms, got {wait3:?}"
        );
    }
}
