use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use rusqlite_migration::{Migrations, M};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::secrets::{protect_secret, unprotect_secret};
use crate::security::SecurityError;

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

const DOWNLOAD_SELECT_COLUMNS: &str =
    "id, url, final_url, page_url, source_kind, title, filename, save_path,
    category_id, queue_id, priority, status, total_bytes,
    expected_size_estimated, downloaded_bytes, etag, last_modified,
    supports_range, format_preset, attempts, error_code, error_message, created_at, completed_at,
    format_selector";

#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Migration error: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("Security error: {0}")]
    Security(#[from] SecurityError),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadSourceKind {
    Direct,
    Hls,
    Dash,
    Platform,
}

impl DownloadSourceKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Hls => "hls",
            Self::Dash => "dash",
            Self::Platform => "platform",
        }
    }

    fn from_db(raw: &str) -> rusqlite::Result<Self> {
        match raw {
            "direct" => Ok(Self::Direct),
            "hls" => Ok(Self::Hls),
            "dash" => Ok(Self::Dash),
            "platform" => Ok(Self::Platform),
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
    ])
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
    })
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

    pub fn open_in_memory() -> Result<Self, DbError> {
        let mut conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        migrations().to_latest(&mut conn)?;
        Ok(Self { conn })
    }

    pub fn default_db_path() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("HMDM").join("hmdm.sqlite"))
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
        let now = now_unix_secs();

        self.conn.execute(
            "INSERT INTO downloads (
                url, final_url, page_url, source_kind, title, filename, save_path,
                category_id, queue_id, priority, status, total_bytes,
                expected_size_estimated, downloaded_bytes, etag, last_modified,
                supports_range, format_preset, headers_dpapi_blob, attempts, created_at,
                format_selector
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                ?8, ?9, ?10, ?11, ?12,
                ?13, 0, ?14, ?15,
                ?16, ?17, ?18, 0, ?19,
                ?20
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
}
