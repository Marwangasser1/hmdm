use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use rusqlite_migration::{Migrations, M};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::secrets::{protect_secret, unprotect_secret};
use crate::security::SecurityError;
use crate::site_rules::{NewSiteRule, SiteRule, SiteRuleError};

const SCHEMA_V1_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS categories (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    extensions_csv TEXT NOT NULL,
    default_dir TEXT
);

INSERT OR IGNORE INTO categories (id, name, extensions_csv, default_dir) VALUES
    ('video', 'Video', 'mp4,mkv,webm,avi,mov,m4v,flv,ts', 'Video'),
    ('compressed', 'Compressed', 'zip,rar,7z,tar,gz,bz2,xz', 'Compressed'),
    ('documents', 'Documents', 'pdf,doc,docx,xls,xlsx,ppt,pptx,txt,epub', 'Documents'),
    ('music', 'Music', 'mp3,m4a,flac,wav,aac,ogg,opus', 'Music'),
    ('programs', 'Programs', 'exe,msi,msix,appx', 'Programs');

CREATE TABLE IF NOT EXISTS queues (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    max_concurrent INTEGER NOT NULL DEFAULT 3,
    schedule_enabled INTEGER NOT NULL DEFAULT 0,
    start_time TEXT,
    stop_time TEXT,
    post_action TEXT
);

INSERT OR IGNORE INTO queues (id, name, max_concurrent, schedule_enabled, start_time, stop_time, post_action) VALUES
    ('main', 'Main Queue', 3, 0, NULL, NULL, NULL);

CREATE TABLE IF NOT EXISTS downloads (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    url TEXT NOT NULL,
    final_url TEXT,
    page_url TEXT,
    source_kind TEXT NOT NULL,
    title TEXT,
    filename TEXT NOT NULL,
    save_path TEXT NOT NULL,
    category_id TEXT REFERENCES categories(id) ON DELETE SET NULL,
    queue_id TEXT REFERENCES queues(id) ON DELETE SET NULL,
    priority INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'queued',
    total_bytes INTEGER,
    expected_size_estimated INTEGER NOT NULL DEFAULT 0,
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    etag TEXT,
    last_modified TEXT,
    supports_range INTEGER NOT NULL DEFAULT 0,
    headers_dpapi_blob BLOB,
    attempts INTEGER NOT NULL DEFAULT 0,
    error_code TEXT,
    error_message TEXT,
    created_at INTEGER NOT NULL,
    completed_at INTEGER
);

CREATE TABLE IF NOT EXISTS segments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    download_id INTEGER NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
    segment_index INTEGER NOT NULL,
    start_byte INTEGER NOT NULL,
    end_byte INTEGER,
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL DEFAULT 'pending',
    UNIQUE(download_id, segment_index)
);

CREATE TABLE IF NOT EXISTS streams (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    download_id INTEGER NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
    stream_type TEXT NOT NULL,
    label TEXT NOT NULL,
    language TEXT,
    resolution TEXT,
    bandwidth INTEGER,
    url TEXT NOT NULL,
    selected INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS tool_versions (
    tool_name TEXT NOT NULL,
    version TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    install_path TEXT NOT NULL,
    installed_at INTEGER NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (tool_name, version)
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

INSERT OR IGNORE INTO settings (key, value_json, updated_at) VALUES
    ('theme', '"auto"', 0),
    ('lang', '"en"', 0),
    ('one_click_download', 'true', 0),
    ('compat_h264_720p', 'true', 0);

CREATE INDEX IF NOT EXISTS idx_downloads_status ON downloads(status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_segments_download ON segments(download_id, segment_index);
CREATE INDEX IF NOT EXISTS idx_streams_download ON streams(download_id, stream_type);
"#;

const SCHEMA_V2_SQL: &str = r#"
ALTER TABLE downloads ADD COLUMN format_preset TEXT NOT NULL DEFAULT 'mp4_720p';
INSERT OR IGNORE INTO settings (key, value_json, updated_at) VALUES ('default_format_preset', '"mp4_720p"', 0);
"#;

const SCHEMA_V3_SQL: &str = r#"
ALTER TABLE downloads ADD COLUMN format_selector TEXT;
INSERT OR IGNORE INTO settings (key, value_json, updated_at) VALUES
    ('max_connections', '16', 0),
    ('max_concurrent_downloads', '3', 0),
    ('speed_limit_bps', '0', 0),
    ('use_category_subfolders', 'false', 0),
    ('auto_update_tools', 'true', 0);
"#;

const SCHEMA_V4_SQL: &str = r#"
ALTER TABLE downloads ADD COLUMN max_connections_override INTEGER;
ALTER TABLE downloads ADD COLUMN post_action TEXT;
ALTER TABLE downloads ADD COLUMN av_scan_status TEXT;
ALTER TABLE downloads ADD COLUMN av_scan_detail TEXT;
ALTER TABLE downloads ADD COLUMN torrent_info_hash TEXT;
ALTER TABLE downloads ADD COLUMN torrent_selected_files_json TEXT;
ALTER TABLE downloads ADD COLUMN torrent_stop_seeding INTEGER NOT NULL DEFAULT 1;

ALTER TABLE queues ADD COLUMN days_mask INTEGER NOT NULL DEFAULT 127;
ALTER TABLE queues ADD COLUMN retry_count INTEGER NOT NULL DEFAULT 3;
ALTER TABLE queues ADD COLUMN move_failed_to_end INTEGER NOT NULL DEFAULT 1;

CREATE TABLE IF NOT EXISTS site_connections (
    host TEXT PRIMARY KEY,
    max_connections INTEGER NOT NULL,
    consecutive_ok INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS category_dirs (
    category_id TEXT PRIMARY KEY,
    last_dir TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

INSERT OR IGNORE INTO settings (key, value_json, updated_at) VALUES
    ('density', '"comfortable"', 0),
    ('av_scan_enabled', 'true', 0),
    ('torrent_stop_seeding_default', 'true', 0),
    ('debrid_slow_timeout_secs', '120', 0),
    ('compat_h264_aac', 'true', 0),
    ('browser_fallback_on_404_410', 'true', 0),
    ('mini_window_enabled', 'false', 0);
"#;

const SCHEMA_V5_SQL: &str = r#"
INSERT OR IGNORE INTO categories (id, name, extensions_csv, default_dir) VALUES
    ('images', 'Images', 'jpg,jpeg,png,webp,gif,avif,bmp,svg,heic', 'Images');
"#;

const SCHEMA_V6_SQL: &str = r#"
ALTER TABLE downloads ADD COLUMN done_ranges_json TEXT;
CREATE INDEX IF NOT EXISTS idx_downloads_created_id ON downloads(created_at DESC, id DESC);
"#;

const SCHEMA_V7_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS site_rules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    host_pattern TEXT NOT NULL UNIQUE,
    enabled INTEGER NOT NULL DEFAULT 1,
    max_connections INTEGER,
    speed_limit_bps INTEGER,
    save_dir TEXT,
    custom_headers_json BLOB,
    disable_floating_button INTEGER NOT NULL DEFAULT 0,
    bypass_interception INTEGER NOT NULL DEFAULT 0,
    notes TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

INSERT OR IGNORE INTO settings (key, value_json, updated_at) VALUES
    ('clipboard_monitor_enabled', 'false', 0),
    ('clipboard_ignored_domains', '[]', 0),
    ('clipboard_capture_magnets', 'true', 0),
    ('clipboard_capture_media', 'true', 0);
"#;

/// File name that switches HMDM into Portable mode when placed beside `hmdm.exe`.
pub const PORTABLE_FLAG_FILE: &str = "portable.flag";

/// Site-memory caps are clamped to this range.
pub const SITE_MIN_CONNECTIONS: usize = 1;
pub const SITE_MAX_CONNECTIONS: usize = 32;
/// Once a relaxed cap reaches this value the host is considered healthy and the cap is removed.
pub const SITE_UNCAPPED_THRESHOLD: usize = 16;
/// Consecutive clean completions required before a cap is relaxed by one.
pub const SITE_RELAX_AFTER_OK: i64 = 3;

const DOWNLOAD_SELECT_COLUMNS: &str =
    "id, url, final_url, page_url, source_kind, title, filename, save_path,
    category_id, queue_id, priority, status, total_bytes,
    expected_size_estimated, downloaded_bytes, etag, last_modified,
    supports_range, format_preset, attempts, error_code, error_message, created_at, completed_at,
    format_selector, max_connections_override, post_action, av_scan_status, av_scan_detail,
    torrent_info_hash, torrent_selected_files_json, torrent_stop_seeding";

const QUEUE_SELECT_COLUMNS: &str =
    "id, name, max_concurrent, schedule_enabled, start_time, stop_time,
    post_action, days_mask, retry_count, move_failed_to_end";

/// Returns `true` when `exe_dir` contains `portable.flag`.
pub fn is_portable_mode(exe_dir: Option<&Path>) -> bool {
    exe_dir.is_some_and(|dir| dir.join(PORTABLE_FLAG_FILE).is_file())
}

/// [`is_portable_mode`] for the running process.
pub fn current_is_portable() -> bool {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    is_portable_mode(exe_dir.as_deref())
}

/// Resolves the HMDM data root (SQLite DB + managed tools).
///
/// Portable mode: when `exe_dir` contains `portable.flag`, data lives in `<exe_dir>\data`.
/// Installed mode: `%LOCALAPPDATA%\HMDM`.
pub fn resolve_data_root(
    exe_dir: Option<&Path>,
    local_appdata: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    if is_portable_mode(exe_dir) {
        if let Some(dir) = exe_dir {
            return Some(dir.join("data"));
        }
    }
    local_appdata
        .filter(|p| !p.is_empty())
        .map(|p| PathBuf::from(p).join("HMDM"))
}

/// [`resolve_data_root`] for the running process (`current_exe` + `%LOCALAPPDATA%`).
pub fn current_data_root() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let local = std::env::var_os("LOCALAPPDATA");
    resolve_data_root(exe_dir.as_deref(), local.as_deref())
}

#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Migration error: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("Security error: {0}")]
    Security(#[from] SecurityError),
    #[error("Site rule error: {0}")]
    SiteRule(#[from] SiteRuleError),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadSourceKind {
    #[default]
    Direct,
    Hls,
    Dash,
    Platform,
    Torrent,
}

impl DownloadSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Hls => "hls",
            Self::Dash => "dash",
            Self::Platform => "platform",
            Self::Torrent => "torrent",
        }
    }

    fn from_db(raw: &str) -> rusqlite::Result<Self> {
        match raw {
            "direct" => Ok(Self::Direct),
            "hls" => Ok(Self::Hls),
            "dash" => Ok(Self::Dash),
            "platform" => Ok(Self::Platform),
            "torrent" => Ok(Self::Torrent),
            other => Err(rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                format!("unknown source_kind: {other}").into(),
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Completed,
    Failed,
    NeedsRefresh,
}

impl DownloadStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::NeedsRefresh => "needs_refresh",
        }
    }

    fn from_db(raw: &str) -> rusqlite::Result<Self> {
        match raw {
            "queued" => Ok(Self::Queued),
            "downloading" => Ok(Self::Downloading),
            "paused" => Ok(Self::Paused),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "needs_refresh" => Ok(Self::NeedsRefresh),
            other => Err(rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                format!("unknown download status: {other}").into(),
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentState {
    Pending,
    Active,
    Completed,
    Failed,
}

impl SegmentState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }

    fn from_db(raw: &str) -> rusqlite::Result<Self> {
        match raw {
            "pending" => Ok(Self::Pending),
            "active" => Ok(Self::Active),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            other => Err(rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                format!("unknown segment state: {other}").into(),
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamType {
    Video,
    Audio,
    Subtitle,
}

impl StreamType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Subtitle => "subtitle",
        }
    }

    fn from_db(raw: &str) -> rusqlite::Result<Self> {
        match raw {
            "video" => Ok(Self::Video),
            "audio" => Ok(Self::Audio),
            "subtitle" => Ok(Self::Subtitle),
            other => Err(rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                format!("unknown stream_type: {other}").into(),
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryRecord {
    pub id: String,
    pub name: String,
    pub extensions_csv: String,
    pub default_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewDownload {
    pub url: String,
    pub final_url: Option<String>,
    pub page_url: Option<String>,
    pub source_kind: DownloadSourceKind,
    pub title: Option<String>,
    pub filename: String,
    pub save_path: String,
    pub category_id: Option<String>,
    pub queue_id: Option<String>,
    pub priority: i64,
    pub total_bytes: Option<i64>,
    pub expected_size_estimated: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub supports_range: bool,
    pub format_preset: Option<String>,
    /// Exact yt-dlp `-f` selector chosen in the probe dialog (e.g. `137+140`).
    #[serde(default)]
    pub format_selector: Option<String>,
    pub headers_json: Option<String>,
    /// Per-download connection cap chosen in the dialog (`None` = global setting).
    #[serde(default)]
    pub max_connections_override: Option<i64>,
    /// Action after completion (e.g. `shutdown`, `sleep`, `hibernate`, `exit`).
    #[serde(default)]
    pub post_action: Option<String>,
    #[serde(default)]
    pub torrent_info_hash: Option<String>,
    /// JSON array of selected torrent file indices (e.g. `[0,2]`; `None` = all files).
    #[serde(default)]
    pub torrent_selected_files_json: Option<String>,
    /// Pause the swarm at 100% (ON by default).
    #[serde(default = "default_true")]
    pub torrent_stop_seeding: bool,
}

fn default_true() -> bool {
    true
}

impl Default for NewDownload {
    fn default() -> Self {
        Self {
            url: String::new(),
            final_url: None,
            page_url: None,
            source_kind: DownloadSourceKind::Direct,
            title: None,
            filename: String::new(),
            save_path: String::new(),
            category_id: None,
            queue_id: None,
            priority: 0,
            total_bytes: None,
            expected_size_estimated: false,
            etag: None,
            last_modified: None,
            supports_range: false,
            format_preset: None,
            format_selector: None,
            headers_json: None,
            max_connections_override: None,
            post_action: None,
            torrent_info_hash: None,
            torrent_selected_files_json: None,
            torrent_stop_seeding: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadRecord {
    pub id: i64,
    pub url: String,
    pub final_url: Option<String>,
    pub page_url: Option<String>,
    pub source_kind: DownloadSourceKind,
    pub title: Option<String>,
    pub filename: String,
    pub save_path: String,
    pub category_id: Option<String>,
    pub queue_id: Option<String>,
    pub priority: i64,
    pub status: DownloadStatus,
    pub total_bytes: Option<i64>,
    pub expected_size_estimated: bool,
    pub downloaded_bytes: i64,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub supports_range: bool,
    pub format_preset: String,
    pub attempts: i64,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub created_at: i64,
    pub completed_at: Option<i64>,
    #[serde(default)]
    pub format_selector: Option<String>,
    #[serde(default)]
    pub max_connections_override: Option<i64>,
    #[serde(default)]
    pub post_action: Option<String>,
    /// `clean` / `threat` / `skipped` / `error` (see `defender::AvScanOutcome::status_str`).
    #[serde(default)]
    pub av_scan_status: Option<String>,
    #[serde(default)]
    pub av_scan_detail: Option<String>,
    #[serde(default)]
    pub torrent_info_hash: Option<String>,
    #[serde(default)]
    pub torrent_selected_files_json: Option<String>,
    #[serde(default = "default_true")]
    pub torrent_stop_seeding: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueRecord {
    pub id: String,
    pub name: String,
    pub max_concurrent: i64,
    pub schedule_enabled: bool,
    pub start_time: Option<String>,
    pub stop_time: Option<String>,
    pub post_action: Option<String>,
    /// Bit 0 = Sunday ... bit 6 = Saturday (`127` = every day).
    #[serde(default = "default_days_mask")]
    pub days_mask: i64,
    #[serde(default = "default_retry_count")]
    pub retry_count: i64,
    #[serde(default = "default_true")]
    pub move_failed_to_end: bool,
}

fn default_days_mask() -> i64 {
    127
}

fn default_retry_count() -> i64 {
    3
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteConnectionRecord {
    pub host: String,
    pub max_connections: i64,
    pub consecutive_ok: i64,
    pub updated_at: i64,
}

/// User-editable fields from the pre-start download dialog (v0.3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DownloadDialogUpdate<'a> {
    pub filename: &'a str,
    pub save_path: &'a str,
    pub category_id: Option<&'a str>,
    pub queue_id: Option<&'a str>,
    pub format_preset: &'a str,
    pub format_selector: Option<&'a str>,
    pub max_connections_override: Option<i64>,
    pub post_action: Option<&'a str>,
    pub torrent_selected_files_json: Option<&'a str>,
    pub torrent_stop_seeding: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentInput {
    pub segment_index: i64,
    pub start_byte: i64,
    pub end_byte: Option<i64>,
    pub downloaded_bytes: i64,
    pub state: SegmentState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentRecord {
    pub id: i64,
    pub download_id: i64,
    pub segment_index: i64,
    pub start_byte: i64,
    pub end_byte: Option<i64>,
    pub downloaded_bytes: i64,
    pub state: SegmentState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadWithSegments {
    #[serde(flatten)]
    pub download: DownloadRecord,
    pub segments: Vec<SegmentRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamInput {
    pub stream_type: StreamType,
    pub label: String,
    pub language: Option<String>,
    pub resolution: Option<String>,
    pub bandwidth: Option<i64>,
    pub url: String,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamRecord {
    pub id: i64,
    pub download_id: i64,
    pub stream_type: StreamType,
    pub label: String,
    pub language: Option<String>,
    pub resolution: Option<String>,
    pub bandwidth: Option<i64>,
    pub url: String,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolVersionRecord {
    pub tool_name: String,
    pub version: String,
    pub sha256: String,
    pub install_path: String,
    pub installed_at: i64,
    pub is_active: bool,
}

pub fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(SCHEMA_V1_SQL),
        M::up(SCHEMA_V2_SQL),
        M::up(SCHEMA_V3_SQL),
        M::up(SCHEMA_V4_SQL),
        M::up(SCHEMA_V5_SQL),
        M::up(SCHEMA_V6_SQL),
        M::up(SCHEMA_V7_SQL),
    ])
}

/// Coalesces inclusive `[start, end]` byte ranges into a sorted, minimal disjoint list.
pub fn merge_intervals(mut ranges: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
    ranges.retain(|(s, e)| s <= e);
    if ranges.is_empty() {
        return Vec::new();
    }
    ranges.sort_unstable_by_key(|&(s, e)| (s, e));
    let mut out: Vec<(u64, u64)> = Vec::with_capacity(ranges.len());
    for (s, e) in ranges {
        if let Some(last) = out.last_mut() {
            if s <= last.1.saturating_add(1) {
                last.1 = last.1.max(e);
                continue;
            }
        }
        out.push((s, e));
    }
    out
}

/// Returns total byte count covered by a merged (or unmerged) inclusive interval list.
pub fn total_interval_bytes(ranges: &[(u64, u64)]) -> u64 {
    merge_intervals(ranges.to_vec())
        .into_iter()
        .map(|(s, e)| e.saturating_sub(s).saturating_add(1))
        .sum()
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn map_download_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadRecord> {
    let source_raw: String = row.get(4)?;
    let status_raw: String = row.get(11)?;
    Ok(DownloadRecord {
        id: row.get(0)?,
        url: row.get(1)?,
        final_url: row.get(2)?,
        page_url: row.get(3)?,
        source_kind: DownloadSourceKind::from_db(&source_raw)?,
        title: row.get(5)?,
        filename: row.get(6)?,
        save_path: row.get(7)?,
        category_id: row.get(8)?,
        queue_id: row.get(9)?,
        priority: row.get(10)?,
        status: DownloadStatus::from_db(&status_raw)?,
        total_bytes: row.get(12)?,
        expected_size_estimated: row.get::<_, i64>(13)? != 0,
        downloaded_bytes: row.get(14)?,
        etag: row.get(15)?,
        last_modified: row.get(16)?,
        supports_range: row.get::<_, i64>(17)? != 0,
        format_preset: row.get(18)?,
        attempts: row.get(19)?,
        error_code: row.get(20)?,
        error_message: row.get(21)?,
        created_at: row.get(22)?,
        completed_at: row.get(23)?,
        format_selector: row.get(24)?,
        max_connections_override: row.get(25)?,
        post_action: row.get(26)?,
        av_scan_status: row.get(27)?,
        av_scan_detail: row.get(28)?,
        torrent_info_hash: row.get(29)?,
        torrent_selected_files_json: row.get(30)?,
        torrent_stop_seeding: row.get::<_, i64>(31)? != 0,
    })
}

fn map_queue_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<QueueRecord> {
    Ok(QueueRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        max_concurrent: row.get(2)?,
        schedule_enabled: row.get::<_, i64>(3)? != 0,
        start_time: row.get(4)?,
        stop_time: row.get(5)?,
        post_action: row.get(6)?,
        days_mask: row.get(7)?,
        retry_count: row.get(8)?,
        move_failed_to_end: row.get::<_, i64>(9)? != 0,
    })
}

fn normalize_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn normalize_optional_text(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .map(ToString::to_string)
}

fn clamp_connections(raw: Option<i64>) -> Option<i64> {
    raw.map(|v| v.clamp(SITE_MIN_CONNECTIONS as i64, SITE_MAX_CONNECTIONS as i64))
}

fn normalize_format_selector(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .map(ToString::to_string)
}

fn map_segment_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SegmentRecord> {
    let state_raw: String = row.get(6)?;
    Ok(SegmentRecord {
        id: row.get(0)?,
        download_id: row.get(1)?,
        segment_index: row.get(2)?,
        start_byte: row.get(3)?,
        end_byte: row.get(4)?,
        downloaded_bytes: row.get(5)?,
        state: SegmentState::from_db(&state_raw)?,
    })
}

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        migrations().to_latest(&mut conn)?;
        Ok(Self { conn })
    }

    /// Opens `path`, or if the existing file is corrupted/unreadable, moves the DB and
    /// its `-wal`/`-shm` sidecars to timestamped `.corrupt-*.bak` backups and recreates a
    /// fresh persistent database at `path`.
    pub fn open_or_recover(path: &Path) -> Result<(Self, Option<PathBuf>), DbError> {
        const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

        let header_corrupt = if path.is_file() {
            match std::fs::File::open(path) {
                Ok(mut f) => {
                    use std::io::Read;
                    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                    if len == 0 {
                        false
                    } else {
                        let mut magic = [0u8; 16];
                        f.read_exact(&mut magic).is_err() || &magic != SQLITE_MAGIC
                    }
                }
                Err(_) => false,
            }
        } else {
            false
        };

        let backup_existing = |target: &Path| -> Result<PathBuf, DbError> {
            let stamp = now_unix_secs();
            let stem = target
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("hmdm.sqlite");
            let parent = target.parent().unwrap_or_else(|| Path::new("."));
            let mut backup_path = parent.join(format!("{stem}.corrupt-{stamp}.bak"));
            let mut seq = 1u32;
            while backup_path.exists() {
                backup_path = parent.join(format!("{stem}.corrupt-{stamp}-{seq}.bak"));
                seq += 1;
            }
            std::fs::rename(target, &backup_path)?;
            for suffix in ["-wal", "-shm"] {
                let sidecar = PathBuf::from(format!("{}{suffix}", target.display()));
                if sidecar.exists() {
                    let sidecar_bak = PathBuf::from(format!("{}{suffix}", backup_path.display()));
                    let _ = std::fs::rename(&sidecar, &sidecar_bak);
                }
            }
            Ok(backup_path)
        };

        if header_corrupt {
            let backup_path = backup_existing(path)?;
            let fresh = Self::open(path)?;
            return Ok((fresh, Some(backup_path)));
        }

        match Self::open(path) {
            Ok(db) => Ok((db, None)),
            Err(err) => {
                if !path.exists() {
                    return Err(err);
                }
                let backup_path = backup_existing(path)?;
                let fresh = Self::open(path)?;
                Ok((fresh, Some(backup_path)))
            }
        }
    }

    pub fn open_in_memory() -> Result<Self, DbError> {
        let mut conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        migrations().to_latest(&mut conn)?;
        Ok(Self { conn })
    }

    /// `%LOCALAPPDATA%\HMDM\hmdm.sqlite`, or `<exe_dir>\data\hmdm.sqlite` in Portable mode.
    pub fn default_db_path() -> Option<PathBuf> {
        current_data_root().map(|root| root.join("hmdm.sqlite"))
    }

    pub fn journal_mode(&self) -> Result<String, DbError> {
        Ok(self
            .conn
            .query_row("PRAGMA journal_mode;", [], |row| row.get(0))?)
    }

    pub fn checkpoint_wal(&self) -> Result<(), DbError> {
        self.conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }

    pub fn list_categories(&self) -> Result<Vec<CategoryRecord>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, extensions_csv, default_dir FROM categories ORDER BY id")?;
        let rows = stmt.query_map([], |row| {
            Ok(CategoryRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                extensions_csv: row.get(2)?,
                default_dir: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn insert_download(&self, item: &NewDownload) -> Result<i64, DbError> {
        let encrypted_headers = match &item.headers_json {
            Some(raw) if !raw.is_empty() => Some(protect_secret(raw.as_bytes())?),
            _ => None,
        };
        let format_preset = item
            .format_preset
            .as_deref()
            .map(|p| crate::formats::FormatPreset::from_id(p).as_str())
            .unwrap_or("mp4_720p");
        let format_selector = normalize_format_selector(item.format_selector.as_deref());
        let post_action = normalize_optional_text(item.post_action.as_deref());
        let info_hash = normalize_optional_text(item.torrent_info_hash.as_deref());
        let selected_files = normalize_optional_text(item.torrent_selected_files_json.as_deref());
        let now = now_unix_secs();

        self.conn.execute(
            "INSERT INTO downloads (
                url, final_url, page_url, source_kind, title, filename, save_path,
                category_id, queue_id, priority, status, total_bytes,
                expected_size_estimated, downloaded_bytes, etag, last_modified,
                supports_range, format_preset, headers_dpapi_blob, attempts, created_at,
                format_selector, max_connections_override, post_action, torrent_info_hash,
                torrent_selected_files_json, torrent_stop_seeding
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                ?8, ?9, ?10, ?11, ?12,
                ?13, 0, ?14, ?15,
                ?16, ?17, ?18, 0, ?19,
                ?20, ?21, ?22, ?23,
                ?24, ?25
            )",
            params![
                item.url,
                item.final_url,
                item.page_url,
                item.source_kind.as_str(),
                item.title,
                item.filename,
                item.save_path,
                item.category_id,
                item.queue_id,
                item.priority,
                DownloadStatus::Queued.as_str(),
                item.total_bytes,
                i64::from(item.expected_size_estimated),
                item.etag,
                item.last_modified,
                i64::from(item.supports_range),
                format_preset,
                encrypted_headers,
                now,
                format_selector,
                clamp_connections(item.max_connections_override),
                post_action,
                info_hash,
                selected_files,
                i64::from(item.torrent_stop_seeding),
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Rewrites user-editable fields chosen in the pre-start dialog (filename, folder,
    /// category, preset and exact yt-dlp selector) before the engine starts the job.
    pub fn update_download_before_start(
        &self,
        id: i64,
        filename: &str,
        save_path: &str,
        category_id: Option<&str>,
        format_preset: &str,
        format_selector: Option<&str>,
    ) -> Result<(), DbError> {
        let preset = crate::formats::FormatPreset::from_id(format_preset).as_str();
        let selector = normalize_format_selector(format_selector);
        self.conn.execute(
            "UPDATE downloads
             SET filename = ?2,
                 save_path = ?3,
                 category_id = ?4,
                 format_preset = ?5,
                 format_selector = ?6
             WHERE id = ?1",
            params![id, filename, save_path, category_id, preset, selector],
        )?;
        Ok(())
    }

    pub fn get_download(&self, id: i64) -> Result<Option<DownloadRecord>, DbError> {
        let sql = format!("SELECT {DOWNLOAD_SELECT_COLUMNS} FROM downloads WHERE id = ?1");
        let mut stmt = self.conn.prepare(&sql)?;
        Ok(stmt.query_row(params![id], map_download_row).optional()?)
    }

    pub fn list_downloads(&self) -> Result<Vec<DownloadWithSegments>, DbError> {
        let sql = format!(
            "SELECT {DOWNLOAD_SELECT_COLUMNS} FROM downloads ORDER BY created_at DESC, id DESC"
        );
        let mut dl_stmt = self.conn.prepare(&sql)?;
        let downloads: Vec<DownloadRecord> = dl_stmt
            .query_map([], map_download_row)?
            .collect::<Result<Vec<_>, _>>()?;

        let mut seg_stmt = self.conn.prepare(
            "SELECT id, download_id, segment_index, start_byte, end_byte, downloaded_bytes, state
             FROM segments
             ORDER BY download_id ASC, segment_index ASC",
        )?;
        let mut segments_by_download: BTreeMap<i64, Vec<SegmentRecord>> = BTreeMap::new();
        for seg_res in seg_stmt.query_map([], map_segment_row)? {
            let seg = seg_res?;
            segments_by_download
                .entry(seg.download_id)
                .or_default()
                .push(seg);
        }

        Ok(downloads
            .into_iter()
            .map(|download| {
                let segments = segments_by_download
                    .remove(&download.id)
                    .unwrap_or_default();
                DownloadWithSegments { download, segments }
            })
            .collect())
    }

    /// Lightweight list query for UI refresh: fetches all downloads using the covering index,
    /// and attaches `segments` only for rows currently `downloading` or `paused`.
    pub fn list_downloads_light(&self) -> Result<Vec<DownloadWithSegments>, DbError> {
        let sql = format!(
            "SELECT {DOWNLOAD_SELECT_COLUMNS} FROM downloads ORDER BY created_at DESC, id DESC"
        );
        let mut dl_stmt = self.conn.prepare(&sql)?;
        let downloads: Vec<DownloadRecord> = dl_stmt
            .query_map([], map_download_row)?
            .collect::<Result<Vec<_>, _>>()?;

        let mut seg_stmt = self.conn.prepare(
            "SELECT s.id, s.download_id, s.segment_index, s.start_byte, s.end_byte, s.downloaded_bytes, s.state
             FROM segments s
             INNER JOIN downloads d ON d.id = s.download_id
             WHERE d.status IN ('downloading', 'paused')
             ORDER BY s.download_id ASC, s.segment_index ASC",
        )?;
        let mut segments_by_download: BTreeMap<i64, Vec<SegmentRecord>> = BTreeMap::new();
        for seg_res in seg_stmt.query_map([], map_segment_row)? {
            let seg = seg_res?;
            segments_by_download
                .entry(seg.download_id)
                .or_default()
                .push(seg);
        }

        Ok(downloads
            .into_iter()
            .map(|download| {
                let segments = segments_by_download
                    .remove(&download.id)
                    .unwrap_or_default();
                DownloadWithSegments { download, segments }
            })
            .collect())
    }

    /// Removes stale zero-progress queued rows initiated explicitly by the user.
    pub fn delete_stale_queued_downloads(&self) -> Result<usize, DbError> {
        let affected = self.conn.execute(
            "DELETE FROM downloads WHERE status = 'queued' AND downloaded_bytes = 0",
            [],
        )?;
        Ok(affected)
    }

    pub fn update_done_ranges(
        &self,
        download_id: i64,
        ranges: &[(u64, u64)],
    ) -> Result<(), DbError> {
        let merged = merge_intervals(ranges.to_vec());
        let json = serde_json::to_string(&merged)?;
        self.conn.execute(
            "UPDATE downloads SET done_ranges_json = ?2 WHERE id = ?1",
            params![download_id, json],
        )?;
        Ok(())
    }

    pub fn get_done_ranges(&self, download_id: i64) -> Result<Vec<(u64, u64)>, DbError> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT done_ranges_json FROM downloads WHERE id = ?1",
                params![download_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        let Some(json) = raw.filter(|s| !s.trim().is_empty()) else {
            return Ok(Vec::new());
        };
        let parsed: Vec<(u64, u64)> = serde_json::from_str(&json)?;
        Ok(merge_intervals(parsed))
    }

    /// Atomically replaces the active lease rows for `download_id` with `active_leases` (<= 32 rows)
    /// and updates `done_ranges_json` + exact `downloaded_bytes`.
    pub fn save_lease_checkpoint(
        &mut self,
        download_id: i64,
        done_ranges: &[(u64, u64)],
        active_leases: &[SegmentInput],
    ) -> Result<(), DbError> {
        let merged = merge_intervals(done_ranges.to_vec());
        let json = serde_json::to_string(&merged)?;
        let done_bytes = total_interval_bytes(&merged);
        let active_bytes: u64 = active_leases
            .iter()
            .filter(|s| s.state != SegmentState::Completed)
            .map(|s| s.downloaded_bytes.max(0) as u64)
            .sum();
        let total_dl = i64::try_from(done_bytes.saturating_add(active_bytes)).unwrap_or(i64::MAX);

        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM segments WHERE download_id = ?1",
            params![download_id],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO segments (
                    download_id, segment_index, start_byte, end_byte, downloaded_bytes, state
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for seg in active_leases {
                stmt.execute(params![
                    download_id,
                    seg.segment_index,
                    seg.start_byte,
                    seg.end_byte,
                    seg.downloaded_bytes,
                    seg.state.as_str(),
                ])?;
            }
        }
        tx.execute(
            "UPDATE downloads
             SET done_ranges_json = ?2,
                 downloaded_bytes = ?3
             WHERE id = ?1",
            params![download_id, json, total_dl],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn update_download_status(
        &self,
        id: i64,
        status: DownloadStatus,
        error_code: Option<&str>,
        error_message: Option<&str>,
    ) -> Result<(), DbError> {
        if status == DownloadStatus::Completed {
            let now = now_unix_secs();
            self.conn.execute(
                "UPDATE downloads
                 SET status = ?2,
                     error_code = NULL,
                     error_message = NULL,
                     completed_at = COALESCE(completed_at, ?3),
                     headers_dpapi_blob = NULL
                 WHERE id = ?1",
                params![id, status.as_str(), now],
            )?;
        } else {
            self.conn.execute(
                "UPDATE downloads
                 SET status = ?2,
                     error_code = ?3,
                     error_message = ?4
                 WHERE id = ?1",
                params![id, status.as_str(), error_code, error_message],
            )?;
        }
        Ok(())
    }

    pub fn decrypt_download_headers(&self, id: i64) -> Result<Option<String>, DbError> {
        let blob: Option<Option<Vec<u8>>> = self
            .conn
            .query_row(
                "SELECT headers_dpapi_blob FROM downloads WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(Some(ciphertext)) = blob else {
            return Ok(None);
        };
        let plain = unprotect_secret(&ciphertext)?;
        let text = String::from_utf8(plain)
            .map_err(|e| SecurityError::Dpapi(format!("UTF-8 decode failed: {e}")))?;
        Ok(Some(text))
    }

    pub fn delete_download(&self, id: i64) -> Result<bool, DbError> {
        let affected = self
            .conn
            .execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        Ok(affected > 0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_download_metadata(
        &self,
        id: i64,
        final_url: Option<&str>,
        filename: &str,
        save_path: &str,
        total_bytes: Option<i64>,
        expected_size_estimated: bool,
        etag: Option<&str>,
        last_modified: Option<&str>,
        supports_range: bool,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE downloads
             SET final_url = COALESCE(?2, final_url),
                 filename = ?3,
                 save_path = ?4,
                 total_bytes = COALESCE(?5, total_bytes),
                 expected_size_estimated = ?6,
                 etag = COALESCE(?7, etag),
                 last_modified = COALESCE(?8, last_modified),
                 supports_range = ?9
             WHERE id = ?1",
            params![
                id,
                final_url,
                filename,
                save_path,
                total_bytes,
                i64::from(expected_size_estimated),
                etag,
                last_modified,
                i64::from(supports_range),
            ],
        )?;
        Ok(())
    }

    pub fn update_download_progress_direct(
        &self,
        id: i64,
        downloaded_bytes: i64,
        total_bytes: Option<i64>,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE downloads
             SET downloaded_bytes = ?2,
                 total_bytes = COALESCE(?3, total_bytes)
             WHERE id = ?1",
            params![id, downloaded_bytes, total_bytes],
        )?;
        Ok(())
    }

    pub fn clear_segments(&self, download_id: i64) -> Result<(), DbError> {
        self.conn.execute(
            "DELETE FROM segments WHERE download_id = ?1",
            params![download_id],
        )?;
        self.conn.execute(
            "UPDATE downloads SET downloaded_bytes = 0 WHERE id = ?1",
            params![download_id],
        )?;
        Ok(())
    }

    pub fn reset_interrupted_downloads(&self) -> Result<usize, DbError> {
        let affected = self.conn.execute(
            "UPDATE downloads SET status = ?1 WHERE status = ?2",
            params![
                DownloadStatus::Paused.as_str(),
                DownloadStatus::Downloading.as_str()
            ],
        )?;
        Ok(affected)
    }

    pub fn upsert_segments(
        &mut self,
        download_id: i64,
        segments: &[SegmentInput],
    ) -> Result<(), DbError> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO segments (
                    download_id, segment_index, start_byte, end_byte, downloaded_bytes, state
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ON CONFLICT(download_id, segment_index) DO UPDATE SET
                    start_byte = excluded.start_byte,
                    end_byte = excluded.end_byte,
                    downloaded_bytes = excluded.downloaded_bytes,
                    state = excluded.state",
            )?;
            for seg in segments {
                stmt.execute(params![
                    download_id,
                    seg.segment_index,
                    seg.start_byte,
                    seg.end_byte,
                    seg.downloaded_bytes,
                    seg.state.as_str(),
                ])?;
            }
        }
        tx.execute(
            "UPDATE downloads
             SET downloaded_bytes = COALESCE(
                 (SELECT SUM(downloaded_bytes) FROM segments WHERE download_id = ?1),
                 0
             )
             WHERE id = ?1",
            params![download_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_segments(&self, download_id: i64) -> Result<Vec<SegmentRecord>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, download_id, segment_index, start_byte, end_byte, downloaded_bytes, state
             FROM segments
             WHERE download_id = ?1
             ORDER BY segment_index ASC",
        )?;
        let rows = stmt.query_map(params![download_id], map_segment_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn replace_streams(
        &mut self,
        download_id: i64,
        streams: &[StreamInput],
    ) -> Result<(), DbError> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM streams WHERE download_id = ?1",
            params![download_id],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO streams (
                    download_id, stream_type, label, language, resolution, bandwidth, url, selected
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for st in streams {
                stmt.execute(params![
                    download_id,
                    st.stream_type.as_str(),
                    st.label,
                    st.language,
                    st.resolution,
                    st.bandwidth,
                    st.url,
                    i64::from(st.selected),
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_streams(&self, download_id: i64) -> Result<Vec<StreamRecord>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, download_id, stream_type, label, language, resolution, bandwidth, url, selected
             FROM streams
             WHERE download_id = ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![download_id], |row| {
            let st_raw: String = row.get(2)?;
            Ok(StreamRecord {
                id: row.get(0)?,
                download_id: row.get(1)?,
                stream_type: StreamType::from_db(&st_raw)?,
                label: row.get(3)?,
                language: row.get(4)?,
                resolution: row.get(5)?,
                bandwidth: row.get(6)?,
                url: row.get(7)?,
                selected: row.get::<_, i64>(8)? != 0,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn record_tool_version(
        &mut self,
        tool_name: &str,
        version: &str,
        sha256: &str,
        install_path: &str,
    ) -> Result<(), DbError> {
        let now = now_unix_secs();
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE tool_versions SET is_active = 0 WHERE tool_name = ?1",
            params![tool_name],
        )?;
        tx.execute(
            "INSERT INTO tool_versions (
                tool_name, version, sha256, install_path, installed_at, is_active
            ) VALUES (?1, ?2, ?3, ?4, ?5, 1)
            ON CONFLICT(tool_name, version) DO UPDATE SET
                sha256 = excluded.sha256,
                install_path = excluded.install_path,
                installed_at = excluded.installed_at,
                is_active = 1",
            params![tool_name, version, sha256, install_path, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_active_tool_version(
        &self,
        tool_name: &str,
    ) -> Result<Option<ToolVersionRecord>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT tool_name, version, sha256, install_path, installed_at, is_active
             FROM tool_versions
             WHERE tool_name = ?1 AND is_active = 1
             LIMIT 1",
        )?;
        Ok(stmt
            .query_row(params![tool_name], |row| {
                Ok(ToolVersionRecord {
                    tool_name: row.get(0)?,
                    version: row.get(1)?,
                    sha256: row.get(2)?,
                    install_path: row.get(3)?,
                    installed_at: row.get(4)?,
                    is_active: row.get::<_, i64>(5)? != 0,
                })
            })
            .optional()?)
    }

    pub fn count_active_tool_versions(&self, tool_name: &str) -> Result<i64, DbError> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM tool_versions WHERE tool_name = ?1 AND is_active = 1",
            params![tool_name],
            |row| row.get(0),
        )?)
    }

    pub fn count_table_rows(&self, table: &str) -> Result<i64, DbError> {
        let sql = match table {
            "categories" => "SELECT COUNT(*) FROM categories",
            "queues" => "SELECT COUNT(*) FROM queues",
            "downloads" => "SELECT COUNT(*) FROM downloads",
            "segments" => "SELECT COUNT(*) FROM segments",
            "streams" => "SELECT COUNT(*) FROM streams",
            "tool_versions" => "SELECT COUNT(*) FROM tool_versions",
            "settings" => "SELECT COUNT(*) FROM settings",
            "site_rules" => "SELECT COUNT(*) FROM site_rules",
            other => {
                return Err(DbError::Sqlite(rusqlite::Error::InvalidParameterName(
                    other.to_string(),
                )))
            }
        };
        Ok(self.conn.query_row(sql, [], |row| row.get(0))?)
    }

    pub fn get_setting_json(&self, key: &str) -> Result<Option<serde_json::Value>, DbError> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(s) => Ok(Some(serde_json::from_str(&s)?)),
            None => Ok(None),
        }
    }

    pub fn set_setting_json(&self, key: &str, value: &serde_json::Value) -> Result<(), DbError> {
        let serialized = serde_json::to_string(value)?;
        let now = now_unix_secs();
        self.conn.execute(
            "INSERT INTO settings (key, value_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at = excluded.updated_at",
            params![key, serialized, now],
        )?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // V4: per-host connection memory (`site_connections`)
    // -----------------------------------------------------------------------

    pub fn get_site_max_connections(&self, host: &str) -> Result<Option<usize>, DbError> {
        let host = normalize_host(host);
        let raw: Option<i64> = self
            .conn
            .query_row(
                "SELECT max_connections FROM site_connections WHERE host = ?1",
                params![host],
                |row| row.get(0),
            )
            .optional()?;
        Ok(raw.map(|v| {
            usize::try_from(v)
                .unwrap_or(SITE_MIN_CONNECTIONS)
                .clamp(SITE_MIN_CONNECTIONS, SITE_MAX_CONNECTIONS)
        }))
    }

    /// Remembers that `host` throttled us (HTTP 429/503/403 on extra connections).
    /// Stores `min(existing cap, new_max)` clamped to `1..=32` and resets the success streak.
    pub fn record_site_degrade(&self, host: &str, new_max: usize) -> Result<(), DbError> {
        let host = normalize_host(host);
        if host.is_empty() {
            return Ok(());
        }
        let cap = new_max.clamp(SITE_MIN_CONNECTIONS, SITE_MAX_CONNECTIONS) as i64;
        self.conn.execute(
            "INSERT INTO site_connections (host, max_connections, consecutive_ok, updated_at)
             VALUES (?1, ?2, 0, ?3)
             ON CONFLICT(host) DO UPDATE SET
                max_connections = MIN(site_connections.max_connections, excluded.max_connections),
                consecutive_ok = 0,
                updated_at = excluded.updated_at",
            params![host, cap, now_unix_secs()],
        )?;
        Ok(())
    }

    /// Records a clean completion for `host`. After [`SITE_RELAX_AFTER_OK`] consecutive clean
    /// completions the cap is relaxed by one; once it reaches [`SITE_UNCAPPED_THRESHOLD`] the
    /// cap is removed. Unknown hosts are a no-op.
    pub fn record_site_success(&self, host: &str) -> Result<(), DbError> {
        let host = normalize_host(host);
        let row: Option<(i64, i64)> = self
            .conn
            .query_row(
                "SELECT max_connections, consecutive_ok FROM site_connections WHERE host = ?1",
                params![host],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((max_conn, ok)) = row else {
            return Ok(());
        };
        let ok = ok + 1;
        let now = now_unix_secs();
        if ok >= SITE_RELAX_AFTER_OK {
            let relaxed = max_conn + 1;
            if relaxed >= SITE_UNCAPPED_THRESHOLD as i64 {
                self.conn.execute(
                    "DELETE FROM site_connections WHERE host = ?1",
                    params![host],
                )?;
            } else {
                self.conn.execute(
                    "UPDATE site_connections
                     SET max_connections = ?2, consecutive_ok = 0, updated_at = ?3
                     WHERE host = ?1",
                    params![host, relaxed, now],
                )?;
            }
        } else {
            self.conn.execute(
                "UPDATE site_connections SET consecutive_ok = ?2, updated_at = ?3 WHERE host = ?1",
                params![host, ok, now],
            )?;
        }
        Ok(())
    }

    pub fn list_site_connections(&self) -> Result<Vec<SiteConnectionRecord>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT host, max_connections, consecutive_ok, updated_at
             FROM site_connections ORDER BY host ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SiteConnectionRecord {
                host: row.get(0)?,
                max_connections: row.get(1)?,
                consecutive_ok: row.get(2)?,
                updated_at: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn clear_site_connection(&self, host: &str) -> Result<bool, DbError> {
        let affected = self.conn.execute(
            "DELETE FROM site_connections WHERE host = ?1",
            params![normalize_host(host)],
        )?;
        Ok(affected > 0)
    }

    // -----------------------------------------------------------------------
    // V4: per-category last-used folder
    // -----------------------------------------------------------------------

    pub fn get_category_last_dir(&self, category_id: &str) -> Result<Option<String>, DbError> {
        Ok(self
            .conn
            .query_row(
                "SELECT last_dir FROM category_dirs WHERE category_id = ?1",
                params![category_id],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn set_category_last_dir(&self, category_id: &str, dir: &str) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO category_dirs (category_id, last_dir, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(category_id) DO UPDATE SET
                last_dir = excluded.last_dir,
                updated_at = excluded.updated_at",
            params![category_id, dir, now_unix_secs()],
        )?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // V4: download-level updates
    // -----------------------------------------------------------------------

    /// "Refresh Link": swaps in a fresh URL (and optionally fresh headers) while keeping the
    /// `.hmdm.part` progress (`segments` and `downloaded_bytes` are NOT touched). The job is
    /// set to `paused` so the engine re-verifies the 64 KB overlap on the next start.
    pub fn refresh_download_link(
        &self,
        id: i64,
        new_url: &str,
        new_headers_json: Option<&str>,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE downloads
             SET url = ?2,
                 final_url = NULL,
                 status = ?3,
                 error_code = NULL,
                 error_message = NULL
             WHERE id = ?1",
            params![id, new_url, DownloadStatus::Paused.as_str()],
        )?;
        if let Some(raw) = new_headers_json {
            let blob = if raw.is_empty() {
                None
            } else {
                Some(protect_secret(raw.as_bytes())?)
            };
            self.conn.execute(
                "UPDATE downloads SET headers_dpapi_blob = ?2 WHERE id = ?1",
                params![id, blob],
            )?;
        }
        Ok(())
    }

    pub fn update_av_scan_result(
        &self,
        id: i64,
        status: &str,
        detail: Option<&str>,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE downloads SET av_scan_status = ?2, av_scan_detail = ?3 WHERE id = ?1",
            params![id, status, detail],
        )?;
        Ok(())
    }

    pub fn update_download_post_action(
        &self,
        id: i64,
        action: Option<&str>,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE downloads SET post_action = ?2 WHERE id = ?1",
            params![id, normalize_optional_text(action)],
        )?;
        Ok(())
    }

    pub fn update_download_dialog_options(
        &self,
        id: i64,
        opts: &DownloadDialogUpdate<'_>,
    ) -> Result<(), DbError> {
        let preset = crate::formats::FormatPreset::from_id(opts.format_preset).as_str();
        self.conn.execute(
            "UPDATE downloads
             SET filename = ?2,
                 save_path = ?3,
                 category_id = ?4,
                 queue_id = ?5,
                 format_preset = ?6,
                 format_selector = ?7,
                 max_connections_override = ?8,
                 post_action = ?9,
                 torrent_selected_files_json = ?10,
                 torrent_stop_seeding = ?11
             WHERE id = ?1",
            params![
                id,
                opts.filename,
                opts.save_path,
                opts.category_id,
                opts.queue_id,
                preset,
                normalize_format_selector(opts.format_selector),
                clamp_connections(opts.max_connections_override),
                normalize_optional_text(opts.post_action),
                normalize_optional_text(opts.torrent_selected_files_json),
                i64::from(opts.torrent_stop_seeding),
            ],
        )?;
        Ok(())
    }

    pub fn update_download_torrent_meta(
        &self,
        id: i64,
        info_hash: &str,
        selected_files_json: Option<&str>,
        stop_seeding: bool,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE downloads
             SET torrent_info_hash = ?2,
                 torrent_selected_files_json = ?3,
                 torrent_stop_seeding = ?4
             WHERE id = ?1",
            params![
                id,
                info_hash.trim().to_ascii_lowercase(),
                normalize_optional_text(selected_files_json),
                i64::from(stop_seeding),
            ],
        )?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // V4: queues
    // -----------------------------------------------------------------------

    pub fn list_queues(&self) -> Result<Vec<QueueRecord>, DbError> {
        let sql = format!(
            "SELECT {QUEUE_SELECT_COLUMNS} FROM queues
             ORDER BY CASE WHEN id = 'main' THEN 0 ELSE 1 END, name ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], map_queue_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn upsert_queue(&self, q: &QueueRecord) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO queues (
                id, name, max_concurrent, schedule_enabled, start_time, stop_time,
                post_action, days_mask, retry_count, move_failed_to_end
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                max_concurrent = excluded.max_concurrent,
                schedule_enabled = excluded.schedule_enabled,
                start_time = excluded.start_time,
                stop_time = excluded.stop_time,
                post_action = excluded.post_action,
                days_mask = excluded.days_mask,
                retry_count = excluded.retry_count,
                move_failed_to_end = excluded.move_failed_to_end",
            params![
                q.id,
                q.name,
                q.max_concurrent.max(1),
                i64::from(q.schedule_enabled),
                q.start_time,
                q.stop_time,
                normalize_optional_text(q.post_action.as_deref()),
                q.days_mask & 0x7f,
                q.retry_count.max(0),
                i64::from(q.move_failed_to_end),
            ],
        )?;
        Ok(())
    }

    /// Deletes a queue after moving its downloads to `main`. The `main` queue is never deleted.
    pub fn delete_queue(&self, id: &str) -> Result<bool, DbError> {
        if id == "main" {
            return Ok(false);
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE downloads SET queue_id = 'main' WHERE queue_id = ?1",
            params![id],
        )?;
        let affected = tx.execute("DELETE FROM queues WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(affected > 0)
    }

    pub fn assign_download_queue(&self, id: i64, queue_id: &str) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE downloads SET queue_id = ?2 WHERE id = ?1",
            params![id, queue_id],
        )?;
        Ok(())
    }

    pub fn get_all_settings(&self) -> Result<BTreeMap<String, serde_json::Value>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, value_json FROM settings ORDER BY key ASC")?;
        let mut map = BTreeMap::new();
        for row_res in stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })? {
            let (k, v_raw) = row_res?;
            map.insert(k, serde_json::from_str(&v_raw)?);
        }
        Ok(map)
    }

    // -----------------------------------------------------------------------
    // V7: per-site custom rules (`site_rules`) with DPAPI-encrypted headers
    // -----------------------------------------------------------------------

    pub fn upsert_site_rule(&self, rule: &NewSiteRule) -> Result<i64, DbError> {
        let validated = crate::site_rules::validate_site_rule(rule)?;
        let encrypted_headers = match &validated.custom_headers_json {
            Some(raw) if !raw.is_empty() => Some(protect_secret(raw.as_bytes())?),
            _ => None,
        };
        let max_connections = validated.max_connections.map(i64::from);
        let speed_limit_bps = validated
            .speed_limit_bps
            .map(|v| i64::try_from(v).unwrap_or(i64::MAX));
        let now = now_unix_secs();

        let id: i64 = self.conn.query_row(
            "INSERT INTO site_rules (
                host_pattern, enabled, max_connections, speed_limit_bps, save_dir,
                custom_headers_json, disable_floating_button, bypass_interception,
                notes, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
            ON CONFLICT(host_pattern) DO UPDATE SET
                enabled = excluded.enabled,
                max_connections = excluded.max_connections,
                speed_limit_bps = excluded.speed_limit_bps,
                save_dir = excluded.save_dir,
                custom_headers_json = excluded.custom_headers_json,
                disable_floating_button = excluded.disable_floating_button,
                bypass_interception = excluded.bypass_interception,
                notes = excluded.notes,
                updated_at = excluded.updated_at
            RETURNING id",
            params![
                validated.host_pattern,
                i64::from(validated.enabled),
                max_connections,
                speed_limit_bps,
                validated.save_dir,
                encrypted_headers,
                i64::from(validated.disable_floating_button),
                i64::from(validated.bypass_interception),
                validated.notes,
                now,
            ],
            |row| row.get(0),
        )?;
        Ok(id)
    }

    pub fn list_site_rules(&self) -> Result<Vec<SiteRule>, DbError> {
        struct RawSiteRuleRow {
            id: i64,
            host_pattern: String,
            enabled: bool,
            max_connections: Option<i64>,
            speed_limit_bps: Option<i64>,
            save_dir: Option<String>,
            headers_blob: Option<Vec<u8>>,
            disable_floating_button: bool,
            bypass_interception: bool,
            notes: Option<String>,
        }

        let mut stmt = self.conn.prepare(
            "SELECT id, host_pattern, enabled, max_connections, speed_limit_bps, save_dir,
                    custom_headers_json, disable_floating_button, bypass_interception, notes
             FROM site_rules
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(RawSiteRuleRow {
                id: row.get(0)?,
                host_pattern: row.get(1)?,
                enabled: row.get::<_, i64>(2)? != 0,
                max_connections: row.get(3)?,
                speed_limit_bps: row.get(4)?,
                save_dir: row.get(5)?,
                headers_blob: row.get(6)?,
                disable_floating_button: row.get::<_, i64>(7)? != 0,
                bypass_interception: row.get::<_, i64>(8)? != 0,
                notes: row.get(9)?,
            })
        })?;

        let mut out = Vec::new();
        for row_res in rows {
            let raw = row_res?;
            let custom_headers_json = match raw.headers_blob {
                Some(ciphertext) if !ciphertext.is_empty() => {
                    let plain = unprotect_secret(&ciphertext)?;
                    let text = String::from_utf8(plain)
                        .map_err(|e| SecurityError::Dpapi(format!("UTF-8 decode failed: {e}")))?;
                    Some(text)
                }
                _ => None,
            };

            out.push(SiteRule {
                id: raw.id,
                host_pattern: raw.host_pattern,
                enabled: raw.enabled,
                max_connections: raw.max_connections.and_then(|v| u32::try_from(v).ok()),
                speed_limit_bps: raw.speed_limit_bps.and_then(|v| u64::try_from(v).ok()),
                save_dir: raw.save_dir,
                custom_headers_json,
                disable_floating_button: raw.disable_floating_button,
                bypass_interception: raw.bypass_interception,
                notes: raw.notes,
            });
        }
        Ok(out)
    }

    pub fn delete_site_rule(&self, id: i64) -> Result<bool, DbError> {
        let affected = self
            .conn
            .execute("DELETE FROM site_rules WHERE id = ?1", params![id])?;
        Ok(affected > 0)
    }

    pub fn match_site_rule_for_url(&self, url_or_host: &str) -> Result<Option<SiteRule>, DbError> {
        let rules = self.list_site_rules()?;
        Ok(crate::site_rules::match_site_rule(&rules, url_or_host).cloned())
    }
}
