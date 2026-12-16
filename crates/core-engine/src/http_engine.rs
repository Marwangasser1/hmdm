use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, HeaderName, HeaderValue, RANGE};
use reqwest::StatusCode;
use thiserror::Error;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use crate::db::{
    Database, DbError, DownloadSourceKind, DownloadStatus, SegmentInput, SegmentRecord,
    SegmentState,
};
use crate::motw::apply_mark_of_the_web;
use crate::preflight::{check_disk_preflight, PreflightError, SleepInhibitorGuard};
use crate::sanitize::MAX_FULL_PATH_UTF16;
use crate::security::{validate_download_url, SecurityError};
use crate::tools::{build_platform_http_client, ToolError};

pub const DEFAULT_STATIC_SEGMENTS: usize = 4;
pub const MAX_STATIC_SEGMENTS: usize = 8;
pub const MIN_SPLIT_BYTES: u64 = 256 * 1024;
pub const RESUME_REWIND_BYTES: u64 = 65_536;
pub const DEFAULT_CHECKPOINT_INTERVAL_MS: u64 = 2_500;
pub const PART_FILE_EXTENSION: &str = ".hmdm.part";

#[derive(Debug, Clone)]
pub struct HttpEngineConfig {
    pub segment_count: usize,
    pub checkpoint_interval: Duration,
    pub max_retries: usize,
    pub initial_backoff: Duration,
    pub max_retry_after: Duration,
    pub request_timeout: Duration,
    pub allow_insecure_loopback: bool,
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpDownloadOutcome {
    pub final_path: PathBuf,
    pub final_url: String,
    pub total_bytes: u64,
    pub supports_range: bool,
    pub restarted_due_to_validator_change: bool,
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
        return vec![(0, 0, Some(0))];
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

async fn sleep_with_cancel(dur: Duration, cancel_rx: &mut watch::Receiver<bool>) -> bool {
    if dur.is_zero() {
        return *cancel_rx.borrow();
    }
    tokio::select! {
        biased;
        _ = async {
            while !*cancel_rx.borrow_and_update() {
                if cancel_rx.changed().await.is_err() {
                    std::future::pending::<()>().await;
                }
            }
        } => true,
        _ = tokio::time::sleep(dur) => *cancel_rx.borrow(),
    }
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
            _ = async {
                while !*cancel_rx.borrow_and_update() {
                    if cancel_rx.changed().await.is_err() {
                        std::future::pending::<()>().await;
                    }
                }
            } => return Err(HttpEngineError::Paused),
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
                        .unwrap_or_else(|| {
                            let shift = u32::try_from(attempt.min(10)).unwrap_or(10);
                            cfg.initial_backoff
                                .saturating_mul(1u32 << shift)
                                .min(cfg.max_retry_after)
                        });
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
                    let shift = u32::try_from(attempt.min(10)).unwrap_or(10);
                    let wait = cfg
                        .initial_backoff
                        .saturating_mul(1u32 << shift)
                        .min(cfg.max_retry_after);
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
}

#[derive(Debug, Clone)]
struct SegmentTaskPlan {
    vec_idx: usize,
    request_start: u64,
    end_byte: Option<u64>,
    pre_resp: Option<usize>, // marker; probe response handed directly to first task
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

fn snapshot_segments(work: &[SegmentWork]) -> Vec<SegmentInput> {
    work.iter().map(SegmentWork::to_input).collect()
}

fn total_downloaded(work: &[SegmentWork]) -> u64 {
    work.iter().map(|s| s.downloaded_bytes).sum()
}

#[allow(clippy::too_many_arguments)]
async fn stream_response_into_segment(
    mut resp: reqwest::Response,
    file: Arc<File>,
    work_state: Arc<Mutex<Vec<SegmentWork>>>,
    vec_idx: usize,
    request_start: u64,
    end_byte: Option<u64>,
    mut cancel_rx: watch::Receiver<bool>,
) -> Result<usize, HttpEngineError> {
    let mut write_offset = request_start;
    let max_exclusive = end_byte.map(|e| e.saturating_add(1));

    loop {
        if let Some(limit) = max_exclusive {
            if write_offset >= limit {
                break;
            }
        }
        if *cancel_rx.borrow() {
            return Err(HttpEngineError::Paused);
        }

        let chunk_res = tokio::select! {
            biased;
            _ = async {
                while !*cancel_rx.borrow_and_update() {
                    if cancel_rx.changed().await.is_err() {
                        std::future::pending::<()>().await;
                    }
                }
            } => return Err(HttpEngineError::Paused),
            res = resp.chunk() => res,
        };

        let chunk_opt = chunk_res.map_err(|e| HttpEngineError::TransientHttp {
            status: e.status().map(|s| s.as_u16()),
            reason: e.to_string(),
        })?;

        let Some(chunk) = chunk_opt else {
            break;
        };
        if chunk.is_empty() {
            continue;
        }

        let to_write = if let Some(limit) = max_exclusive {
            let remaining = (limit - write_offset) as usize;
            if remaining == 0 {
                break;
            }
            chunk.slice(..chunk.len().min(remaining))
        } else {
            chunk
        };

        let len = to_write.len();
        let file_clone = file.clone();
        let offset_for_write = write_offset;
        tokio::task::spawn_blocking(move || {
            seek_write_all(&file_clone, offset_for_write, &to_write)
        })
        .await
        .map_err(|e| HttpEngineError::Io(io::Error::other(e.to_string())))??;

        write_offset += len as u64;

        if let Ok(mut guard) = work_state.lock() {
            let seg = &mut guard[vec_idx];
            let new_downloaded = write_offset.saturating_sub(seg.start_byte);
            if new_downloaded > seg.downloaded_bytes {
                seg.downloaded_bytes = new_downloaded;
            }
            seg.state = SegmentState::Active;
        }
    }

    if let Ok(mut guard) = work_state.lock() {
        let seg = &mut guard[vec_idx];
        if seg.end_byte.is_none() || write_offset > seg.end_byte.unwrap_or(0) {
            seg.state = SegmentState::Completed;
        }
    }
    Ok(vec_idx)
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
        let guard = db
            .lock()
            .map_err(|_| DbError::Io(io::Error::other("db mutex poisoned")))?;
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
    let mut task_plans: Vec<SegmentTaskPlan> = Vec::new();

    // Attempt resume only if we have recorded segments and an intact .hmdm.part file.
    if !saved_segs.is_empty() && part_path.is_file() {
        let incomplete: Vec<(usize, &SegmentRecord)> = saved_segs
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                if s.state == SegmentState::Completed {
                    return false;
                }
                match s.end_byte {
                    Some(end) => (s.start_byte + s.downloaded_bytes) <= end,
                    None => true,
                }
            })
            .collect();

        if let Some((_, first_seg)) = incomplete.first() {
            let rewind_start = apply_resume_rewind(
                first_seg.start_byte as u64,
                first_seg.downloaded_bytes as u64,
            );
            let range_hdr = match first_seg.end_byte {
                Some(end) => format!("bytes={rewind_start}-{end}"),
                None => format!("bytes={rewind_start}-"),
            };

            let resp = send_get_with_retry(
                &client,
                &target_url,
                &headers,
                Some(&range_hdr),
                &cfg,
                &mut cancel_rx,
            )
            .await?;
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
                for (vec_idx, seg) in saved_segs.iter().enumerate() {
                    let s_start = seg.start_byte as u64;
                    let s_end = seg.end_byte.map(|v| v as u64);
                    let mut seg_dl = seg.downloaded_bytes as u64;
                    let is_done = seg.state == SegmentState::Completed
                        || s_end.map(|e| s_start + seg_dl > e).unwrap_or(false);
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
                        seg_dl = r_start - s_start;
                        let is_first = task_plans.is_empty();
                        work_segments.push(SegmentWork {
                            index: seg.segment_index,
                            start_byte: s_start,
                            end_byte: s_end,
                            downloaded_bytes: seg_dl,
                            state: SegmentState::Active,
                        });
                        task_plans.push(SegmentTaskPlan {
                            vec_idx,
                            request_start: r_start,
                            end_byte: s_end,
                            pre_resp: if is_first { Some(0) } else { None },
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
                state: SegmentState::Active,
            })
            .collect();
        task_plans = planned
            .iter()
            .enumerate()
            .map(|(vec_idx, &(_, start_byte, end_byte))| SegmentTaskPlan {
                vec_idx,
                request_start: start_byte,
                end_byte,
                pre_resp: if vec_idx == 0 { Some(0) } else { None },
            })
            .collect();
        probe_resp = Some(resp);
        probe_info = Some(info);
    } else if let Some(ref info) = probe_info {
        let already = total_downloaded(&work_segments);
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
        let mut guard = db
            .lock()
            .map_err(|_| DbError::Io(io::Error::other("db mutex poisoned")))?;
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
        let initial_snap = snapshot_segments(&work_segments);
        guard.upsert_segments(req.download_id, &initial_snap)?;
        guard.update_download_status(req.download_id, DownloadStatus::Downloading, None, None)?;
    }

    let work_state = Arc::new(Mutex::new(work_segments));
    let mut join_set: JoinSet<Result<usize, HttpEngineError>> = JoinSet::new();

    for plan in task_plans {
        let task_file = file.clone();
        let task_work = work_state.clone();
        let mut task_cancel = cancel_rx.clone();
        let task_cfg = cfg.clone();
        let task_url = info.final_url.clone();
        let task_headers = headers.clone();
        let task_client = client.clone();

        if plan.pre_resp.is_some() {
            if let Some(resp) = probe_resp.take() {
                join_set.spawn(async move {
                    stream_response_into_segment(
                        resp,
                        task_file,
                        task_work,
                        plan.vec_idx,
                        plan.request_start,
                        plan.end_byte,
                        task_cancel,
                    )
                    .await
                });
                continue;
            }
        }

        let range_hdr = match plan.end_byte {
            Some(end) => format!("bytes={}-{end}", plan.request_start),
            None => format!("bytes={}-", plan.request_start),
        };
        join_set.spawn(async move {
            let resp = send_get_with_retry(
                &task_client,
                &task_url,
                &task_headers,
                Some(&range_hdr),
                &task_cfg,
                &mut task_cancel,
            )
            .await?;
            stream_response_into_segment(
                resp,
                task_file,
                task_work,
                plan.vec_idx,
                plan.request_start,
                plan.end_byte,
                task_cancel,
            )
            .await
        });
    }

    let start_instant = Instant::now();
    let baseline_bytes = total_downloaded(&work_state.lock().expect("work lock"));
    let mut tick = tokio::time::interval(cfg.checkpoint_interval);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    tick.tick().await;

    let mut terminal_err: Option<HttpEngineError> = None;

    while !join_set.is_empty() {
        tokio::select! {
            res = join_set.join_next() => {
                match res {
                    Some(Ok(Ok(_idx))) => {}
                    Some(Ok(Err(err))) => {
                        if matches!(err, HttpEngineError::Paused) {
                            if terminal_err.is_none() {
                                terminal_err = Some(HttpEngineError::Paused);
                            }
                        } else {
                            terminal_err = Some(err);
                            join_set.abort_all();
                            break;
                        }
                    }
                    Some(Err(join_err)) => {
                        if !join_err.is_cancelled() && terminal_err.is_none() {
                            terminal_err = Some(HttpEngineError::Io(io::Error::other(join_err.to_string())));
                            join_set.abort_all();
                            break;
                        }
                    }
                    None => break,
                }
            }
            _ = tick.tick() => {
                let f_sync = file.clone();
                let _ = tokio::task::spawn_blocking(move || f_sync.sync_data()).await;

                let (snap, dl_bytes) = {
                    let g = work_state.lock().expect("work lock");
                    (snapshot_segments(&g), total_downloaded(&g))
                };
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

    if let Some(err) = terminal_err {
        let mut snap = snapshot_segments(&work_state.lock().expect("work lock"));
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

    let final_dl_bytes = {
        let mut guard = work_state.lock().expect("work lock");
        for seg in guard.iter_mut() {
            seg.state = SegmentState::Completed;
        }
        total_downloaded(&guard)
    };
    let final_snap = snapshot_segments(&work_state.lock().expect("work lock"));

    let final_path = resolve_unique_final_path(&req.save_path);
    std::fs::rename(&part_path, &final_path)?;

    apply_mark_of_the_web(&final_path, &info.final_url, req.referrer_url.as_deref())?;

    let final_total = info.total_bytes.unwrap_or(final_dl_bytes);
    {
        let mut db_guard = db
            .lock()
            .map_err(|_| DbError::Io(io::Error::other("db mutex poisoned")))?;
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
