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

use crate::db::{
    Database, DbError, DownloadSourceKind, DownloadStatus, SegmentInput, SegmentRecord,
    SegmentState,
};
use crate::motw::apply_mark_of_the_web;
use crate::preflight::{check_disk_preflight, PreflightError, SleepInhibitorGuard};
use crate::sanitize::{parse_content_disposition_filename, sanitize_filename, MAX_FULL_PATH_UTF16};
use crate::security::{validate_download_url, SecurityError};
use crate::tools::{build_platform_http_client, ToolError};

pub const DEFAULT_STATIC_SEGMENTS: usize = 16;
pub const MAX_STATIC_SEGMENTS: usize = 32;
pub const MIN_SPLIT_BYTES: u64 = 256 * 1024;
/// A live segment is only split in half when at least this many bytes remain unclaimed.
pub const MIN_DYNAMIC_SPLIT_REMAINING: u64 = 512 * 1024;
/// Tails smaller than this are never taken over (not worth a new connection).
pub const TAIL_TAKEOVER_MIN_REMAINING: u64 = 64 * 1024;
/// A segment whose owner received no bytes for this long is considered stalled.
pub const TAIL_TAKEOVER_STALL: Duration = Duration::from_secs(2);
pub const TAIL_TAKEOVER_MIN_ETA_SECS: f64 = 4.0;
pub const WRITE_BATCH_BYTES: usize = 256 * 1024;
pub const WRITE_FLUSH_INTERVAL: Duration = Duration::from_millis(200);
pub const RESUME_REWIND_BYTES: u64 = 65_536;
pub const DEFAULT_CHECKPOINT_INTERVAL_MS: u64 = 2_500;
pub const PART_FILE_EXTENSION: &str = ".hmdm.part";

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
    pub allow_insecure_loopback: bool,
    /// When `Some(chunk)`, every ranged GET asks for at most `chunk` bytes and the worker
    /// loops to the next chunk (defeats per-request throttling, e.g. `googlevideo.com`).
    pub max_request_chunk_bytes: Option<u64>,
    /// Shared token-bucket limit across all connections of this download (`None`/`0` = off).
    pub speed_limit_bps: Option<u64>,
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
            allow_insecure_loopback: false,
            max_request_chunk_bytes: None,
            speed_limit_bps: None,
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
    #[error("Download blocked or link expired (HTTP {status}): {reason}")]
    BlockedOrExpired { status: u16, reason: String },
    #[error("Permanent HTTP failure (HTTP {status}): {reason}")]
    PermanentHttp { status: u16, reason: String },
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

pub fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let (_range_part, total_part) = header_val.trim().rsplit_once('/')?;
    let total_str = total_part.trim();
    if total_str == "*" || total_str.is_empty() {
        return None;
    }
    total_str.parse::<u64>().ok()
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
        if matches!(lower.as_str(), "range" | "host" | "content-length") {
            continue;
        }
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.trim().as_bytes()),
            HeaderValue::from_str(v.trim()),
        ) {
            map.insert(name, val);
        }
    }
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

async fn send_get_with_retry(
    client: &reqwest::Client,
    url: &str,
    headers: &BTreeMap<String, String>,
    range_header: Option<&str>,
    cfg: &HttpEngineConfig,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<reqwest::Response, HttpEngineError> {
    let mut attempt = 0usize;
    loop {
        if *cancel_rx.borrow() {
            return Err(HttpEngineError::Paused);
        }

        let header_map = build_header_map(headers, range_header);
        let resp_res = tokio::select! {
            biased;
            _ = wait_for_cancel(cancel_rx) => return Err(HttpEngineError::Paused),
            r = client.get(url).headers(header_map).timeout(cfg.request_timeout).send() => r,
        };

        match resp_res {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() || status == StatusCode::PARTIAL_CONTENT {
                    return Ok(resp);
                }
                let code = status.as_u16();
                if matches!(code, 401 | 403) {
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
            Err(err) => {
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

#[derive(Debug)]
struct SegmentCoordinator {
    segments: Vec<SegmentWork>,
    /// Bumped whenever ownership of a segment changes; stale workers must stop writing.
    worker_generation: Vec<u64>,
    last_byte_at: Vec<Instant>,
    speed_ema_bps: Vec<f64>,
    /// Exclusive offset up to which the owner has accepted bytes into its write buffer.
    /// Splits never cut below this, so buffered bytes are always in-bounds.
    reserved_until: Vec<u64>,
    active_workers: usize,
    max_workers: usize,
    dynamic: bool,
    next_index: i64,
}

impl SegmentCoordinator {
    fn new(segments: Vec<SegmentWork>, max_workers: usize, dynamic: bool) -> Self {
        let n = segments.len();
        let now = Instant::now();
        let reserved_until = segments.iter().map(SegmentWork::committed_offset).collect();
        let next_index = segments.iter().map(|s| s.index).max().unwrap_or(-1) + 1;
        Self {
            segments,
            worker_generation: vec![0; n],
            last_byte_at: vec![now; n],
            speed_ema_bps: vec![0.0; n],
            reserved_until,
            active_workers: 0,
            max_workers: max_workers.max(1),
            dynamic,
            next_index,
        }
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
        if self.is_owner(task) {
            self.segments[task.vec_idx].state = SegmentState::Completed;
            self.speed_ema_bps[task.vec_idx] = 0.0;
        }
    }

    fn first_pending(&self) -> Option<usize> {
        self.segments
            .iter()
            .position(|s| s.state == SegmentState::Pending && !s.is_done())
    }

    fn all_completed(&self) -> bool {
        self.segments.iter().all(SegmentWork::is_done)
    }

    /// Called by an idle worker. Returns its next task, or retires the worker (decrementing
    /// `active_workers` atomically under the same lock) when nothing worth doing remains.
    fn claim_next_or_retire(&mut self) -> Option<WorkerTask> {
        let next = self.claim_next();
        if next.is_none() {
            self.active_workers = self.active_workers.saturating_sub(1);
        }
        next
    }

    fn claim_next(&mut self) -> Option<WorkerTask> {
        if self.active_workers > self.max_workers {
            return None;
        }

        // a) Pending segments first.
        if let Some(i) = self.first_pending() {
            return Some(self.assign(i));
        }
        if !self.dynamic {
            return None;
        }

        // b) Split the active segment with the longest ETA in half.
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
            if remaining < MIN_DYNAMIC_SPLIT_REMAINING {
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
        if let Some((i, _, remaining)) = best_split {
            let seg = &self.segments[i];
            let cur = self.reserved_until[i].max(seg.committed_offset());
            let old_end = seg.end_byte.unwrap_or(cur);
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
            return Some(self.assign(new_idx));
        }

        // c) Slow-tail takeover of a stalled / slow small remainder.
        let now = Instant::now();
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
            if remaining <= TAIL_TAKEOVER_MIN_REMAINING || remaining >= MIN_DYNAMIC_SPLIT_REMAINING
            {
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

    /// Graceful degradation after HTTP 429/403 on a secondary connection: if at least one
    /// other connection is healthy, return the segment to `Pending`, lower the concurrency
    /// target and retire this worker. Returns `false` when the error must abort the job.
    fn try_degrade(&mut self, task: WorkerTask) -> bool {
        if !self.is_owner(task) {
            // Already taken over by someone else: this worker simply retires.
            self.active_workers = self.active_workers.saturating_sub(1);
            return true;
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
        if healthy_peers == 0 || self.active_workers <= 1 {
            return false;
        }
        let i = task.vec_idx;
        self.worker_generation[i] += 1;
        self.segments[i].state = SegmentState::Pending;
        self.reserved_until[i] = self.segments[i].committed_offset();
        self.speed_ema_bps[i] = 0.0;
        self.max_workers = (self.active_workers - 1).max(1);
        self.active_workers -= 1;
        true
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

    fn total_downloaded(&self) -> u64 {
        self.segments.iter().map(|s| s.downloaded_bytes).sum()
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
                if let Some(limiter) = &ctx.limiter {
                    let wait = limiter.reserve(chunk.len());
                    if !wait.is_zero() && sleep_with_cancel(wait, cancel_rx).await {
                        flush_buffer(ctx, task, &mut buf, &mut write_offset, &mut last_flush)
                            .await?;
                        return Err(HttpEngineError::Paused);
                    }
                }

                let pending_end = write_offset + buf.len() as u64;
                let (allowed, limit) = {
                    let mut guard = lock_coord(&ctx.coord);
                    if !guard.is_owner(task) {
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
                    guard.reserved_until[task.vec_idx] = pending_end + allowed as u64;
                    guard.last_byte_at[task.vec_idx] = Instant::now();
                    (allowed, limit)
                };
                buf.extend_from_slice(&chunk[..allowed]);

                let reached = limit.is_some_and(|l| write_offset + buf.len() as u64 > l);
                if (reached
                    || buf.len() >= WRITE_BATCH_BYTES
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
                if offset > 0 && r.status() != StatusCode::PARTIAL_CONTENT {
                    // Writing a 200 full body at a non-zero offset would corrupt the file.
                    return Err(HttpEngineError::TransientHttp {
                        status: Some(r.status().as_u16()),
                        reason: "server ignored Range request".to_string(),
                    });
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
        match run_segment_task(&ctx, task, pre_resp.take(), &mut cancel_rx).await {
            Ok(TaskEnd::Completed | TaskEnd::TakenOver) => {}
            Err(err) => {
                let mut guard = lock_coord(&ctx.coord);
                if !matches!(err, HttpEngineError::Paused)
                    && is_degradable(&err)
                    && guard.try_degrade(task)
                {
                    return Ok(());
                }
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
            guard.claim_next_or_retire()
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
    let cfg = HttpEngineConfig {
        allow_insecure_loopback,
        max_retries: 1,
        initial_backoff: Duration::from_millis(250),
        max_retry_after: Duration::from_secs(5),
        request_timeout: PROBE_TIMEOUT,
        ..Default::default()
    };
    let target = validate_url_with_config(url, &cfg)?;
    let client = build_platform_http_client()?;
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
    let _sleep_guard = SleepInhibitorGuard::acquire()?;
    let target_url = validate_url_with_config(&req.url, &cfg)?;
    let part_path = part_path_for(&req.save_path)?;
    let save_dir = req.save_path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(save_dir)?;

    let headers = merge_request_headers(&db, req.download_id, &req.headers);
    let client = build_platform_http_client()?;

    let (saved_rec, saved_segs) = {
        let guard = db_lock(&db)?;
        (
            guard.get_download(req.download_id)?,
            guard.list_segments(req.download_id)?,
        )
    };

    let mut restarted_due_to_validator_change = false;
    let mut resumed_from_existing = false;
    let mut probe_resp: Option<reqwest::Response> = None;
    let mut probe_info: Option<ProbeInfo> = None;
    let mut work_segments: Vec<SegmentWork> = Vec::new();
    // vec index of the segment that receives the already-open probe response.
    let mut probe_vec_idx: Option<usize> = None;

    // Attempt resume only if we have recorded segments and an intact .hmdm.part file.
    if !saved_segs.is_empty() && part_path.is_file() {
        let first_incomplete: Option<&SegmentRecord> = saved_segs.iter().find(|s| {
            if s.state == SegmentState::Completed {
                return false;
            }
            match s.end_byte {
                Some(end) => (s.start_byte + s.downloaded_bytes) <= end,
                None => true,
            }
        });

        if let Some(first_seg) = first_incomplete {
            let rewind_start = apply_resume_rewind(
                first_seg.start_byte as u64,
                first_seg.downloaded_bytes as u64,
            );
            let range_hdr = match first_seg.end_byte {
                Some(end) => format!("bytes={rewind_start}-{end}"),
                None => format!("bytes={rewind_start}-"),
            };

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
                Ok(resp) => {
                    let info = extract_probe_info(&resp);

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
                    let validators_ok = validators_match(
                        saved_etag,
                        saved_lm,
                        info.etag.as_deref(),
                        info.last_modified.as_deref(),
                    );

                    if info.supports_range && total_matches && validators_ok {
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
                            } else {
                                let r_start = apply_resume_rewind(s_start, seg_dl);
                                if probe_vec_idx.is_none() && seg.id == first_seg.id {
                                    probe_vec_idx = Some(work_segments.len());
                                }
                                work_segments.push(SegmentWork {
                                    index: seg.segment_index,
                                    start_byte: s_start,
                                    end_byte: s_end,
                                    downloaded_bytes: r_start - s_start,
                                    state: SegmentState::Pending,
                                });
                            }
                        }
                        probe_resp = Some(resp);
                        probe_info = Some(info);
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
                    restarted_due_to_validator_change = true;
                    if let Ok(guard) = db.lock() {
                        let _ = guard.clear_segments(req.download_id);
                    }
                }
                Err(err) => return Err(err),
            }
        }
    }

    if !resumed_from_existing {
        let resp = match probe_resp.take() {
            Some(existing) => existing,
            None => {
                send_get_with_retry(
                    &client,
                    &target_url,
                    &headers,
                    Some("bytes=0-"),
                    &cfg,
                    &mut cancel_rx,
                )
                .await?
            }
        };
        let info = probe_info
            .take()
            .unwrap_or_else(|| extract_probe_info(&resp));

        check_disk_preflight(save_dir, info.total_bytes, DownloadSourceKind::Direct)?;

        let planned =
            plan_static_segments(info.total_bytes, info.supports_range, cfg.segment_count);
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
        probe_vec_idx = Some(0);
        probe_resp = Some(resp);
        probe_info = Some(info);
    } else if let Some(ref info) = probe_info {
        let already: u64 = work_segments.iter().map(|s| s.downloaded_bytes).sum();
        let remaining = info.total_bytes.map(|t| t.saturating_sub(already));
        check_disk_preflight(save_dir, remaining, DownloadSourceKind::Direct)?;
    }

    let info = probe_info.expect("probe_info must be populated");
    let truncate_part = !resumed_from_existing;
    let file = Arc::new(
        OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(truncate_part)
            .open(&part_path)?,
    );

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
        cfg.segment_count.clamp(1, MAX_STATIC_SEGMENTS)
    } else {
        1
    };
    let coord = Arc::new(Mutex::new(SegmentCoordinator::new(
        work_segments,
        max_workers,
        dynamic,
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
        guard.active_workers = initial.len();
        drop(guard);
        for (task, pre) in initial {
            join_set.spawn(segment_worker(ctx.clone(), task, pre, cancel_rx.clone()));
        }
    }
    drop(probe_resp);

    let start_instant = Instant::now();
    let baseline_bytes = lock_coord(&coord).total_downloaded();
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
            _ = tick.tick() => {
                let f_sync = file.clone();
                let _ = tokio::task::spawn_blocking(move || f_sync.sync_data()).await;

                let (snap, speeds, dl_bytes) = lock_coord(&coord).snapshot();
                if let Ok(mut db_guard) = db.lock() {
                    let _ = db_guard.upsert_segments(req.download_id, &snap);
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

    // Flush OS buffers before persisting final state to SQLite.
    {
        let f_sync = file.clone();
        let _ = tokio::task::spawn_blocking(move || f_sync.sync_data()).await;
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
        let (mut snap, _, _) = lock_coord(&coord).snapshot();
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
                HttpEngineError::PermanentHttp { status, reason } => {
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

    let (final_snap, final_dl_bytes) = {
        let mut guard = lock_coord(&coord);
        for seg in guard.segments.iter_mut() {
            seg.state = SegmentState::Completed;
        }
        let (snap, _, total) = guard.snapshot();
        (snap, total)
    };
    let final_speeds = vec![0.0; final_snap.len()];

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
        db_guard.update_download_status(req.download_id, DownloadStatus::Completed, None, None)?;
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
    })
}
