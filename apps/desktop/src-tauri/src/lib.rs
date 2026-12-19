mod toast;
mod win_dialogs;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_engine::db::{
    Database, DownloadRecord, DownloadSourceKind, DownloadStatus, DownloadWithSegments,
    NewDownload, SegmentInput, SegmentState, StreamInput, StreamType,
};
use core_engine::formats::FormatPreset;
use core_engine::http_engine::{
    part_path_for, probe_direct_url, run_http_download, HttpDownloadRequest, HttpEngineConfig,
    HttpEngineError, HttpProgressEvent,
};
use core_engine::ipc::{resolve_pipe_name, IpcCookie, IpcRequest, IpcResponse, IpcSubtitle};
use core_engine::motw::apply_mark_of_the_web;
use core_engine::pipe::{send_pipe_request, PipeServer};
use core_engine::preflight::{check_disk_preflight, SleepInhibitorGuard};
use core_engine::router::{classify_download_route, EngineRoute};
use core_engine::sanitize::{build_safe_output_path, sanitize_filename};
use core_engine::secrets::redact_log_line;
use core_engine::security::validate_download_url;
use core_engine::sidecars::fast_video::{
    run_fast_video_download, FastVideoError, FastVideoRequest,
};
use core_engine::sidecars::m3u8dl::{parse_m3u8dl_line, spawn_m3u8dl, M3u8Event, M3u8JobSpec};
use core_engine::sidecars::yt_dlp::{
    parse_yt_dlp_line, probe_yt_dlp_formats, spawn_yt_dlp, NetscapeCookie, ProbedVideoFormat,
    TempCookiesFile, YtDlpEvent, YtDlpJobSpec,
};
use core_engine::tools::{
    build_platform_http_client, check_and_update_yt_dlp, default_tools_base_dir,
    ensure_all_tools_installed, inspect_active_tools_status, resolve_active_tool_entrypoint,
    AutoUpdateOutcome, ToolBootstrapProgress, ToolStatus, ToolsManifest, YtDlpAutoUpdateConfig,
};
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::sync::{mpsc, watch};
use win_dialogs::{
    get_autostart_enabled as read_autostart_enabled, list_drive_spaces, pick_folder_native,
    set_autostart_enabled as write_autostart_enabled, DriveSpaceInfo,
};

const MAX_RECENT_IPC_EVENTS: usize = 20;
const MAIN_WINDOW_DESTROY_DELAY_SECS: u64 = 60;
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(200);
const AUTO_UPDATE_INTERVAL_SECS: u64 = 43_200;

#[derive(Debug, Clone, Serialize)]
pub struct AppInfo {
    pub name: String,
    pub full_name: String,
    pub version: String,
    pub pipe_name: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct IpcEventPayload {
    pub id: u64,
    pub source: String,
    pub tab_url: Option<String>,
    pub timestamp_ms: u128,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadProgressPayload {
    pub download_id: i64,
    pub status: DownloadStatus,
    pub downloaded_bytes: i64,
    pub total_bytes: Option<i64>,
    pub speed_bytes_per_sec: Option<f64>,
    pub eta_seconds: Option<u64>,
    pub segments: Vec<SegmentInput>,
    pub segment_speeds: Vec<f64>,
    pub phase: Option<String>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadCompletedPayload {
    pub download_id: i64,
    pub filename: String,
    pub save_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenDownloadDialogPayload {
    pub download_id: Option<i64>,
    pub url: String,
    pub page_url: Option<String>,
    pub title: Option<String>,
    pub filename: Option<String>,
    pub source_kind: Option<DownloadSourceKind>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UrlProbeResult {
    pub route: &'static str,
    pub suggested_filename: String,
    pub category_id: Option<String>,
    pub title: Option<String>,
    pub duration_secs: Option<f64>,
    pub total_bytes: Option<u64>,
    pub supports_range: bool,
    pub content_type: Option<String>,
    pub is_drm: bool,
    pub formats: Vec<ProbedVideoFormat>,
    pub probe_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConfirmDownloadRequest {
    pub download_id: Option<i64>,
    pub url: String,
    pub filename: Option<String>,
    pub save_dir: Option<String>,
    pub category_id: Option<String>,
    pub format_preset: Option<String>,
    pub format_selector: Option<String>,
    pub video_stream_url: Option<String>,
    pub audio_stream_url: Option<String>,
    #[serde(default)]
    pub stream_headers: BTreeMap<String, String>,
    pub start_now: bool,
}

#[derive(Debug, Clone)]
struct FastVideoPlan {
    video_url: String,
    audio_url: Option<String>,
    headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolsBootstrapState {
    pub phase: String,
    pub current_tool: Option<String>,
    pub completed: usize,
    pub total: usize,
    pub message: Option<String>,
}

impl Default for ToolsBootstrapState {
    fn default() -> Self {
        Self {
            phase: "idle".to_string(),
            current_tool: None,
            completed: 0,
            total: 4,
            message: None,
        }
    }
}

struct AppState {
    info: AppInfo,
    quitting: AtomicBool,
    pipe_server: Mutex<Option<PipeServer>>,
    db: Arc<Mutex<Database>>,
    next_event_id: AtomicU64,
    recent_ipc_events: Mutex<VecDeque<IpcEventPayload>>,
    hide_generation: AtomicU64,
    active_jobs: Arc<Mutex<HashMap<i64, watch::Sender<bool>>>>,
    fast_video_plans: Arc<Mutex<HashMap<i64, FastVideoPlan>>>,
    pending_dialog: Mutex<Option<OpenDownloadDialogPayload>>,
    tools_sync_lock: Arc<tokio::sync::Mutex<()>>,
    tools_bootstrap: Arc<Mutex<ToolsBootstrapState>>,
}

#[tauri::command]
fn get_app_info(state: tauri::State<'_, AppState>) -> AppInfo {
    state.info.clone()
}

#[tauri::command]
fn get_tools_manifest() -> Result<ToolsManifest, String> {
    ToolsManifest::embedded().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_recent_ipc_events(state: tauri::State<'_, AppState>) -> Vec<IpcEventPayload> {
    match state.recent_ipc_events.lock() {
        Ok(guard) => guard.iter().cloned().collect(),
        Err(_) => Vec::new(),
    }
}

#[tauri::command]
fn get_tools_status(
    state: tauri::State<'_, AppState>,
) -> Result<BTreeMap<String, ToolStatus>, String> {
    let manifest = ToolsManifest::embedded().map_err(|e| e.to_string())?;
    let base_dir = default_tools_base_dir()
        .ok_or_else(|| "LOCALAPPDATA environment variable is unavailable".to_string())?;
    let db = state.db.lock().map_err(|e| e.to_string())?;
    Ok(inspect_active_tools_status(&base_dir, &db, &manifest))
}

#[tauri::command]
fn get_tools_bootstrap_state(state: tauri::State<'_, AppState>) -> ToolsBootstrapState {
    state
        .tools_bootstrap
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn trigger_tools_sync(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = sync_managed_tools_locked(&handle, true).await;
    });
    Ok(())
}

#[tauri::command]
fn get_settings(
    state: tauri::State<'_, AppState>,
) -> Result<BTreeMap<String, serde_json::Value>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.get_all_settings().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_setting(
    state: tauri::State<'_, AppState>,
    key: String,
    value: serde_json::Value,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.set_setting_json(&key, &value).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_downloads(state: tauri::State<'_, AppState>) -> Result<Vec<DownloadWithSegments>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_downloads().map_err(|e| e.to_string())
}

fn default_download_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Downloads").join("HMDM"))
        .unwrap_or_else(std::env::temp_dir)
}

fn category_subfolder_name(category_id: &str) -> Option<&'static str> {
    match category_id.trim().to_ascii_lowercase().as_str() {
        "video" => Some("Video"),
        "compressed" => Some("Compressed"),
        "documents" => Some("Documents"),
        "music" => Some("Music"),
        "programs" => Some("Programs"),
        _ => None,
    }
}

fn resolve_effective_download_dir(db: &Database, category_id: Option<&str>) -> PathBuf {
    let base = match db.get_setting_json("download_dir") {
        Ok(Some(serde_json::Value::String(s))) if !s.trim().is_empty() => PathBuf::from(s.trim()),
        _ => default_download_dir(),
    };
    let use_subfolders = matches!(
        db.get_setting_json("use_category_subfolders"),
        Ok(Some(serde_json::Value::Bool(true)))
    );
    if use_subfolders {
        if let Some(sub) = category_id.and_then(category_subfolder_name) {
            return base.join(sub);
        }
    }
    base
}

fn read_http_settings(db: &Database) -> (usize, Option<u64>) {
    let max_connections = match db.get_setting_json("max_connections") {
        Ok(Some(serde_json::Value::Number(n))) => n.as_u64().unwrap_or(16).clamp(1, 32) as usize,
        _ => 16,
    };
    let speed_limit_bps = match db.get_setting_json("speed_limit_bps") {
        Ok(Some(serde_json::Value::Number(n))) => n.as_u64().filter(|&v| v > 0),
        _ => None,
    };
    (max_connections, speed_limit_bps)
}

fn is_auto_update_tools_enabled(db: &Database) -> bool {
    !matches!(
        db.get_setting_json("auto_update_tools"),
        Ok(Some(serde_json::Value::Bool(false)))
    )
}

#[tauri::command]
fn pick_download_folder(initial_dir: Option<String>) -> Result<Option<String>, String> {
    let init = initial_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let picked = pick_folder_native(init.as_deref(), "HMDM — Select Download Folder")?;
    Ok(picked.map(|p| p.display().to_string()))
}

#[tauri::command]
fn get_drive_spaces() -> Vec<DriveSpaceInfo> {
    list_drive_spaces()
}

#[tauri::command]
fn get_default_download_dir(state: tauri::State<'_, AppState>) -> String {
    state
        .db
        .lock()
        .map(|db| resolve_effective_download_dir(&db, None))
        .unwrap_or_else(|_| default_download_dir())
        .display()
        .to_string()
}

#[tauri::command]
fn open_default_download_folder(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let dir = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        resolve_effective_download_dir(&db, None)
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    toast::open_folder_in_explorer(&dir)
}

#[tauri::command]
fn get_autostart_enabled() -> bool {
    read_autostart_enabled()
}

#[tauri::command]
fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    write_autostart_enabled(enabled, &exe)
}

#[tauri::command]
fn take_pending_dialog(state: tauri::State<'_, AppState>) -> Option<OpenDownloadDialogPayload> {
    state.pending_dialog.lock().ok().and_then(|mut g| g.take())
}

fn infer_category_id(filename: &str) -> Option<String> {
    let ext = filename.rsplit('.').next()?.to_ascii_lowercase();
    if ["mp4", "mkv", "webm", "avi", "mov", "m4v", "flv", "ts"].contains(&ext.as_str()) {
        Some("video".to_string())
    } else if ["zip", "rar", "7z", "tar", "gz", "bz2", "xz"].contains(&ext.as_str()) {
        Some("compressed".to_string())
    } else if [
        "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "epub",
    ]
    .contains(&ext.as_str())
    {
        Some("documents".to_string())
    } else if ["mp3", "m4a", "flac", "wav", "aac", "ogg", "opus"].contains(&ext.as_str()) {
        Some("music".to_string())
    } else if ["exe", "msi", "msix", "appx"].contains(&ext.as_str()) {
        Some("programs".to_string())
    } else {
        None
    }
}

fn resolve_effective_format_preset(db: &Database, explicit: Option<&str>) -> FormatPreset {
    if let Some(raw) = explicit {
        return FormatPreset::from_id(raw);
    }
    if let Ok(Some(serde_json::Value::String(saved))) = db.get_setting_json("default_format_preset")
    {
        return FormatPreset::from_id(&saved);
    }
    FormatPreset::Mp4720p
}

fn preset_container_ext(preset: FormatPreset) -> &'static str {
    match preset {
        FormatPreset::Mp4720p
        | FormatPreset::Mp41080p
        | FormatPreset::Mp4Best
        | FormatPreset::Mp4480p => "mp4",
        FormatPreset::MkvBest => "mkv",
        FormatPreset::WebmBest => "webm",
        FormatPreset::AudioMp3 => "mp3",
        FormatPreset::AudioM4a => "m4a",
        FormatPreset::AudioOpus => "opus",
    }
}

fn ensure_video_extension(stem_or_name: &str, ext: &str) -> String {
    let known_media = [
        "mp4", "mkv", "webm", "mov", "m4v", "mp3", "m4a", "opus", "ts",
    ];
    if let Some(existing_ext) = stem_or_name.rsplit('.').next() {
        if known_media.contains(&existing_ext.to_ascii_lowercase().as_str()) {
            return stem_or_name.to_string();
        }
    }
    format!("{stem_or_name}.{ext}")
}

struct EnqueueParams {
    url: String,
    page_url: Option<String>,
    title: Option<String>,
    filename: Option<String>,
    source_kind: Option<DownloadSourceKind>,
    format_preset: Option<String>,
    format_selector: Option<String>,
    headers: BTreeMap<String, String>,
    cookies: Vec<IpcCookie>,
    subtitles: Vec<IpcSubtitle>,
}

fn enqueue_download_record(
    db: &mut Database,
    base_dir_override: Option<&Path>,
    params: EnqueueParams,
) -> Result<DownloadWithSegments, String> {
    let parsed = validate_download_url(params.url.trim()).map_err(|e| e.to_string())?;
    let (_route, kind) = classify_download_route(parsed.as_str(), params.source_kind);
    let preset = resolve_effective_format_preset(db, params.format_preset.as_deref());

    let raw_seg = parsed
        .path_segments()
        .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
        .unwrap_or("download.bin");

    let chosen_raw =
        if let Some(explicit_name) = params.filename.as_deref().filter(|s| !s.trim().is_empty()) {
            explicit_name.to_string()
        } else if matches!(
            kind,
            DownloadSourceKind::Hls | DownloadSourceKind::Dash | DownloadSourceKind::Platform
        ) {
            let base_label = params
                .title
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("video");
            ensure_video_extension(base_label, preset_container_ext(preset))
        } else {
            raw_seg.to_string()
        };

    let safe_name = sanitize_filename(&chosen_raw);
    let preliminary_category = if preset.is_audio_only() {
        Some("music".to_string())
    } else if matches!(
        kind,
        DownloadSourceKind::Hls | DownloadSourceKind::Dash | DownloadSourceKind::Platform
    ) {
        Some("video".to_string())
    } else {
        infer_category_id(&safe_name)
    };
    let effective_base_dir = base_dir_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| resolve_effective_download_dir(db, preliminary_category.as_deref()));

    let safe_path =
        build_safe_output_path(&effective_base_dir, &safe_name).map_err(|e| e.to_string())?;
    let stored_name = safe_path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or(safe_name);

    let category_id = if preset.is_audio_only() {
        Some("music".to_string())
    } else if matches!(
        kind,
        DownloadSourceKind::Hls | DownloadSourceKind::Dash | DownloadSourceKind::Platform
    ) {
        Some("video".to_string())
    } else {
        infer_category_id(&stored_name)
    };

    let mut headers_map = params.headers;
    if !params.cookies.is_empty() && !headers_map.keys().any(|k| k.eq_ignore_ascii_case("cookie")) {
        let cookie_pair_str: String = params
            .cookies
            .iter()
            .filter(|c| !c.name.trim().is_empty())
            .map(|c| format!("{}={}", c.name.trim(), c.value.trim()))
            .collect::<Vec<_>>()
            .join("; ");
        if !cookie_pair_str.is_empty() {
            headers_map.insert("Cookie".to_string(), cookie_pair_str);
        }
    }

    let headers_json = if headers_map.is_empty() {
        None
    } else {
        serde_json::to_string(&headers_map).ok()
    };

    let id = db
        .insert_download(&NewDownload {
            url: parsed.as_str().to_string(),
            final_url: None,
            page_url: params.page_url,
            source_kind: kind,
            title: params.title,
            filename: stored_name,
            save_path: safe_path.display().to_string(),
            category_id,
            queue_id: Some("main".to_string()),
            priority: 0,
            total_bytes: None,
            expected_size_estimated: matches!(
                kind,
                DownloadSourceKind::Hls | DownloadSourceKind::Dash
            ),
            etag: None,
            last_modified: None,
            supports_range: false,
            format_preset: Some(preset.as_str().to_string()),
            format_selector: params.format_selector,
            headers_json,
        })
        .map_err(|e| e.to_string())?;

    if !params.subtitles.is_empty() {
        let stream_inputs: Vec<StreamInput> = params
            .subtitles
            .into_iter()
            .filter(|s| validate_download_url(s.url.trim()).is_ok())
            .map(|s| StreamInput {
                stream_type: StreamType::Subtitle,
                label: s.label.unwrap_or_else(|| "Subtitle".to_string()),
                language: s.language,
                resolution: None,
                bandwidth: None,
                url: s.url,
                selected: true,
            })
            .collect();
        if !stream_inputs.is_empty() {
            let _ = db.replace_streams(id, &stream_inputs);
        }
    }

    let download = db
        .get_download(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "inserted download record disappeared".to_string())?;
    Ok(DownloadWithSegments {
        download,
        segments: Vec::new(),
    })
}

fn add_download_to_db(
    db: &mut Database,
    raw_url: &str,
    format_preset: Option<&str>,
    base_dir: &Path,
) -> Result<DownloadWithSegments, String> {
    enqueue_download_record(
        db,
        Some(base_dir),
        EnqueueParams {
            url: raw_url.to_string(),
            page_url: None,
            title: None,
            filename: None,
            source_kind: None,
            format_preset: format_preset.map(ToString::to_string),
            format_selector: None,
            headers: BTreeMap::new(),
            cookies: Vec::new(),
            subtitles: Vec::new(),
        },
    )
}

#[tauri::command]
fn add_download_url(
    state: tauri::State<'_, AppState>,
    raw_url: String,
    format_preset: Option<String>,
) -> Result<DownloadWithSegments, String> {
    let mut db = state.db.lock().map_err(|e| e.to_string())?;
    let base_dir = resolve_effective_download_dir(&db, None);
    add_download_to_db(&mut db, &raw_url, format_preset.as_deref(), &base_dir)
}

#[tauri::command]
async fn probe_download_url(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    url: String,
    download_id: Option<i64>,
) -> Result<UrlProbeResult, String> {
    let parsed = validate_download_url(url.trim()).map_err(|e| e.to_string())?;
    let db_arc = Arc::clone(&state.db);
    let (route, kind) = classify_download_route(parsed.as_str(), None);

    let (raw_headers, stored_title) = {
        let guard = db_arc.lock().map_err(|e| e.to_string())?;
        if let Some(id) = download_id {
            let hdrs = decrypt_headers_map(&guard, id);
            let title = guard.get_download(id).ok().flatten().and_then(|r| r.title);
            (hdrs, title)
        } else {
            (BTreeMap::new(), None)
        }
    };

    let url_seg = parsed
        .path_segments()
        .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
        .unwrap_or("download.bin");

    match route {
        EngineRoute::RustHttp => match probe_direct_url(parsed.as_str(), &raw_headers, false).await
        {
            Ok(p) => {
                let category_id = infer_category_id(&p.filename);
                Ok(UrlProbeResult {
                    route: "rust_http",
                    suggested_filename: p.filename,
                    category_id,
                    title: stored_title,
                    duration_secs: None,
                    total_bytes: p.total_bytes,
                    supports_range: p.supports_range,
                    content_type: p.content_type,
                    is_drm: false,
                    formats: Vec::new(),
                    probe_error: None,
                })
            }
            Err(err) => {
                let fallback_name = sanitize_filename(url_seg);
                let category_id = infer_category_id(&fallback_name);
                Ok(UrlProbeResult {
                    route: "rust_http",
                    suggested_filename: fallback_name,
                    category_id,
                    title: stored_title,
                    duration_secs: None,
                    total_bytes: None,
                    supports_range: false,
                    content_type: None,
                    is_drm: false,
                    formats: Vec::new(),
                    probe_error: Some(err.to_string()),
                })
            }
        },
        EngineRoute::YtDlp => {
            let fallback_name = ensure_video_extension(
                stored_title
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("video"),
                "mp4",
            );
            let yt_exe = match ensure_tool_ready(&app, &db_arc, "yt-dlp").await {
                Ok(p) => p,
                Err(err) => {
                    return Ok(UrlProbeResult {
                        route: "yt_dlp",
                        suggested_filename: sanitize_filename(&fallback_name),
                        category_id: Some("video".to_string()),
                        title: stored_title,
                        duration_secs: None,
                        total_bytes: None,
                        supports_range: false,
                        content_type: None,
                        is_drm: false,
                        formats: Vec::new(),
                        probe_error: Some(err),
                    });
                }
            };
            let deno_exe = match ensure_tool_ready(&app, &db_arc, "deno").await {
                Ok(p) => p,
                Err(err) => {
                    return Ok(UrlProbeResult {
                        route: "yt_dlp",
                        suggested_filename: sanitize_filename(&fallback_name),
                        category_id: Some("video".to_string()),
                        title: stored_title,
                        duration_secs: None,
                        total_bytes: None,
                        supports_range: false,
                        content_type: None,
                        is_drm: false,
                        formats: Vec::new(),
                        probe_error: Some(err),
                    });
                }
            };

            let netscape = netscape_cookies_from_ipc(&[], &raw_headers, parsed.as_str());
            let clean_headers: BTreeMap<String, String> = raw_headers
                .into_iter()
                .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
                .collect();
            let temp_dir = std::env::temp_dir();
            let cookie_guard = if !netscape.is_empty() {
                TempCookiesFile::create_in(&temp_dir, &netscape).ok()
            } else {
                None
            };

            match probe_yt_dlp_formats(
                parsed.as_str(),
                &deno_exe,
                &yt_exe,
                cookie_guard.as_ref().map(|c| c.path()),
                &clean_headers,
                None,
            )
            .await
            {
                Ok(info) => {
                    let ext = info
                        .formats
                        .first()
                        .map(|f| f.container.as_str())
                        .unwrap_or("mp4");
                    let name = sanitize_filename(&ensure_video_extension(&info.title, ext));
                    Ok(UrlProbeResult {
                        route: "yt_dlp",
                        suggested_filename: name,
                        category_id: Some("video".to_string()),
                        title: Some(info.title),
                        duration_secs: info.duration_secs,
                        total_bytes: info.formats.first().and_then(|f| f.filesize_bytes),
                        supports_range: info.formats.iter().any(|f| f.is_fast_direct_eligible),
                        content_type: None,
                        is_drm: info.is_drm,
                        formats: info.formats,
                        probe_error: None,
                    })
                }
                Err(err) => Ok(UrlProbeResult {
                    route: "yt_dlp",
                    suggested_filename: sanitize_filename(&fallback_name),
                    category_id: Some("video".to_string()),
                    title: stored_title,
                    duration_secs: None,
                    total_bytes: None,
                    supports_range: false,
                    content_type: None,
                    is_drm: false,
                    formats: Vec::new(),
                    probe_error: Some(err.to_string()),
                }),
            }
        }
        EngineRoute::M3u8Dl => {
            let base = stored_title
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(match kind {
                    DownloadSourceKind::Dash => "stream",
                    _ => "video",
                });
            let suggested = sanitize_filename(&ensure_video_extension(base, "mp4"));
            Ok(UrlProbeResult {
                route: "m3u8_dl",
                suggested_filename: suggested,
                category_id: Some("video".to_string()),
                title: stored_title,
                duration_secs: None,
                total_bytes: None,
                supports_range: false,
                content_type: None,
                is_drm: false,
                formats: Vec::new(),
                probe_error: None,
            })
        }
    }
}

#[tauri::command]
fn confirm_and_start_download(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    req: ConfirmDownloadRequest,
) -> Result<DownloadWithSegments, String> {
    let inserted = {
        let mut db = state.db.lock().map_err(|e| e.to_string())?;
        let explicit_dir = req
            .save_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        if let Some(existing_id) = req.download_id {
            let existing = db
                .get_download(existing_id)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Download entry not found".to_string())?;
            let preset = resolve_effective_format_preset(&db, req.format_preset.as_deref());
            let category_id = req
                .category_id
                .clone()
                .filter(|s| !s.trim().is_empty())
                .or(existing.category_id);
            let target_dir = explicit_dir
                .unwrap_or_else(|| resolve_effective_download_dir(&db, category_id.as_deref()));
            let raw_name = req
                .filename
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&existing.filename);
            let safe_path =
                build_safe_output_path(&target_dir, raw_name).map_err(|e| e.to_string())?;
            let final_name = safe_path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_else(|| sanitize_filename(raw_name));

            db.update_download_before_start(
                existing_id,
                &final_name,
                &safe_path.display().to_string(),
                category_id.as_deref(),
                preset.as_str(),
                req.format_selector.as_deref(),
            )
            .map_err(|e| e.to_string())?;

            let dl = db
                .get_download(existing_id)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Download entry disappeared".to_string())?;
            let segs = db.list_segments(existing_id).map_err(|e| e.to_string())?;
            DownloadWithSegments {
                download: dl,
                segments: segs,
            }
        } else {
            let mut item = enqueue_download_record(
                &mut db,
                explicit_dir.as_deref(),
                EnqueueParams {
                    url: req.url.clone(),
                    page_url: None,
                    title: None,
                    filename: req.filename.clone(),
                    source_kind: None,
                    format_preset: req.format_preset.clone(),
                    format_selector: req.format_selector.clone(),
                    headers: BTreeMap::new(),
                    cookies: Vec::new(),
                    subtitles: Vec::new(),
                },
            )?;
            if let Some(cat) = req
                .category_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let _ = db.update_download_before_start(
                    item.download.id,
                    &item.download.filename,
                    &item.download.save_path,
                    Some(cat),
                    &item.download.format_preset,
                    item.download.format_selector.as_deref(),
                );
                if let Ok(Some(refreshed)) = db.get_download(item.download.id) {
                    item.download = refreshed;
                }
            }
            item
        }
    };

    let dl_id = inserted.download.id;
    if let Some(v_url) = req
        .video_stream_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let v_ok = validate_download_url(v_url).is_ok();
        let a_ok = req
            .audio_stream_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none_or(|u| validate_download_url(u).is_ok());
        if v_ok && a_ok {
            if let Ok(mut plans) = state.fast_video_plans.lock() {
                plans.insert(
                    dl_id,
                    FastVideoPlan {
                        video_url: v_url.to_string(),
                        audio_url: req
                            .audio_stream_url
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty()),
                        headers: req.stream_headers,
                    },
                );
            }
        }
    }

    if let Ok(mut pending) = state.pending_dialog.lock() {
        if pending.as_ref().and_then(|p| p.download_id) == Some(dl_id) {
            *pending = None;
        }
    }

    let _ = app.emit("hmdm://downloads-changed", dl_id);
    if req.start_now {
        spawn_download_job(&app, dl_id, Vec::new());
    }
    Ok(inserted)
}

#[tauri::command]
fn stop_all_downloads(state: tauri::State<'_, AppState>) -> Result<usize, String> {
    let mut count = 0usize;
    if let Ok(jobs) = state.active_jobs.lock() {
        for tx in jobs.values() {
            let _ = tx.send(true);
            count += 1;
        }
    }
    Ok(count)
}

#[tauri::command]
fn delete_download_entry(
    state: tauri::State<'_, AppState>,
    id: i64,
    delete_file: Option<bool>,
) -> Result<bool, String> {
    if let Ok(mut jobs) = state.active_jobs.lock() {
        if let Some(cancel_tx) = jobs.remove(&id) {
            let _ = cancel_tx.send(true);
        }
    }
    if let Ok(mut plans) = state.fast_video_plans.lock() {
        plans.remove(&id);
    }
    if let Ok(mut pending) = state.pending_dialog.lock() {
        if pending.as_ref().and_then(|p| p.download_id) == Some(id) {
            *pending = None;
        }
    }

    let save_path_opt = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let path_opt = db
            .get_download(id)
            .ok()
            .flatten()
            .map(|r| PathBuf::from(r.save_path));
        let deleted = db.delete_download(id).map_err(|e| e.to_string())?;
        if !deleted {
            return Ok(false);
        }
        path_opt
    };

    if delete_file == Some(true) {
        if let Some(save_path) = save_path_opt {
            if save_path.is_file() {
                let _ = std::fs::remove_file(&save_path);
            }
            if let Ok(part) = part_path_for(&save_path) {
                if part.is_file() {
                    let _ = std::fs::remove_file(part);
                }
            }
        }
    }
    Ok(true)
}

#[tauri::command]
fn start_or_resume_download(app: AppHandle, id: i64) -> Result<(), String> {
    spawn_download_job(&app, id, Vec::new());
    Ok(())
}

#[tauri::command]
fn pause_download(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let signaled = if let Ok(jobs) = state.active_jobs.lock() {
        if let Some(cancel_tx) = jobs.get(&id) {
            let _ = cancel_tx.send(true);
            true
        } else {
            false
        }
    } else {
        false
    };

    if !signaled {
        if let Ok(db) = state.db.lock() {
            if let Ok(Some(rec)) = db.get_download(id) {
                if !matches!(rec.status, DownloadStatus::Completed) {
                    let _ = db.update_download_status(id, DownloadStatus::Paused, None, None);
                    emit_status_snapshot(&app, &db, id, ProgressSnapshot::default());
                }
            }
        }
    }
    Ok(())
}

#[tauri::command]
fn open_download_file(state: tauri::State<'_, AppState>, id: i64) -> Result<(), String> {
    let save_path = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let rec = db
            .get_download(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Download entry not found".to_string())?;
        PathBuf::from(rec.save_path)
    };
    toast::open_file_default_app(&save_path)
}

#[tauri::command]
fn open_download_folder(state: tauri::State<'_, AppState>, id: i64) -> Result<(), String> {
    let save_path = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let rec = db
            .get_download(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Download entry not found".to_string())?;
        PathBuf::from(rec.save_path)
    };
    toast::reveal_in_explorer(&save_path)
}

fn redact_url_for_report(raw: &str) -> String {
    match validate_download_url(raw) {
        Ok(mut parsed) => {
            let _ = parsed.set_username("");
            let _ = parsed.set_password(None);
            parsed.set_query(None);
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => "[INVALID_URL]".to_string(),
    }
}

fn build_diagnostic_report(
    db: &Database,
    info: &AppInfo,
    manifest: Option<&ToolsManifest>,
    tool_statuses: &BTreeMap<String, ToolStatus>,
) -> String {
    let settings = db.get_all_settings().unwrap_or_default();
    let downloads = db.list_downloads().unwrap_or_default();
    let journal = db.journal_mode().unwrap_or_else(|_| "unknown".to_string());

    let recent: Vec<serde_json::Value> = downloads
        .into_iter()
        .take(10)
        .map(|d| {
            let err_msg = d.download.error_message.as_deref().map(redact_log_line);
            serde_json::json!({
                "id": d.download.id,
                "url_base": redact_url_for_report(&d.download.url),
                "source_kind": d.download.source_kind,
                "format_preset": d.download.format_preset,
                "status": d.download.status,
                "downloaded_bytes": d.download.downloaded_bytes,
                "total_bytes": d.download.total_bytes,
                "error_code": d.download.error_code,
                "error_message": err_msg,
            })
        })
        .collect();

    let report = serde_json::json!({
        "app": {
            "name": info.name,
            "version": info.version,
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "pipe_name": info.pipe_name,
            "sqlite_journal_mode": journal,
        },
        "settings": {
            "theme": settings.get("theme"),
            "lang": settings.get("lang"),
            "one_click_download": settings.get("one_click_download"),
            "default_format_preset": settings.get("default_format_preset"),
        },
        "tools_manifest_version": manifest.map(|m| m.schema_version),
        "tool_statuses": tool_statuses,
        "recent_downloads": recent,
    });

    serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
}

#[tauri::command]
fn get_diagnostic_report(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let manifest = ToolsManifest::embedded().ok();
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let statuses = match (default_tools_base_dir(), manifest.as_ref()) {
        (Some(dir), Some(m)) => inspect_active_tools_status(&dir, &db, m),
        _ => BTreeMap::new(),
    };
    Ok(build_diagnostic_report(
        &db,
        &state.info,
        manifest.as_ref(),
        &statuses,
    ))
}

fn is_one_click_enabled(db: &Database) -> bool {
    !matches!(
        db.get_setting_json("one_click_download"),
        Ok(Some(serde_json::Value::Bool(false)))
    )
}

fn current_ui_lang(db: &Database) -> String {
    match db.get_setting_json("lang") {
        Ok(Some(serde_json::Value::String(s))) if s == "ar" => "ar".to_string(),
        _ => "en".to_string(),
    }
}

fn resolve_verified_tool(
    db_arc: &Arc<Mutex<Database>>,
    tool_name: &str,
) -> Result<PathBuf, String> {
    let manifest = ToolsManifest::embedded().map_err(|e| e.to_string())?;
    let base_dir = default_tools_base_dir()
        .ok_or_else(|| "LOCALAPPDATA environment variable is unavailable".to_string())?;
    let db = db_arc.lock().map_err(|e| e.to_string())?;
    resolve_active_tool_entrypoint(&base_dir, &db, &manifest, tool_name).map_err(|e| {
        format!("Managed tool '{tool_name}' is not installed or failed SHA-256 verification: {e}")
    })
}

fn update_bootstrap_and_emit(app: &AppHandle, next: ToolsBootstrapState) {
    let state = app.state::<AppState>();
    if let Ok(mut guard) = state.tools_bootstrap.lock() {
        *guard = next.clone();
    }
    let _ = app.emit("hmdm://tools-bootstrap", next);
}

fn emit_active_tools_status(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Ok(manifest) = ToolsManifest::embedded() else {
        return;
    };
    let Some(base_dir) = default_tools_base_dir() else {
        return;
    };
    if let Ok(db) = state.db.lock() {
        let statuses = inspect_active_tools_status(&base_dir, &db, &manifest);
        let _ = app.emit("hmdm://tools-status", statuses);
    };
}

async fn sync_managed_tools_locked(
    app: &AppHandle,
    force_yt_dlp_check: bool,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let sync_lock = Arc::clone(&state.tools_sync_lock);
    let _sync_guard = sync_lock.lock().await;

    let manifest = ToolsManifest::embedded().map_err(|e| e.to_string())?;
    let base_dir = default_tools_base_dir()
        .ok_or_else(|| "LOCALAPPDATA environment variable is unavailable".to_string())?;
    let client = build_platform_http_client().map_err(|e| e.to_string())?;
    let db_arc = Arc::clone(&state.db);
    let total = manifest.tools.len();

    let missing_any = {
        let Ok(db) = db_arc.lock() else {
            return Err("Database lock unavailable".to_string());
        };
        manifest
            .tools
            .keys()
            .any(|k| resolve_active_tool_entrypoint(&base_dir, &db, &manifest, k).is_err())
    };

    if missing_any || force_yt_dlp_check {
        update_bootstrap_and_emit(
            app,
            ToolsBootstrapState {
                phase: "preparing".to_string(),
                current_tool: None,
                completed: 0,
                total,
                message: None,
            },
        );
    }

    let app_for_prog = app.clone();
    let results = ensure_all_tools_installed(
        &client,
        &base_dir,
        &db_arc,
        &manifest,
        false,
        move |evt: ToolBootstrapProgress| {
            let phase = if evt.state == "failed" {
                "error"
            } else {
                "preparing"
            };
            update_bootstrap_and_emit(
                &app_for_prog,
                ToolsBootstrapState {
                    phase: phase.to_string(),
                    current_tool: Some(evt.tool_name),
                    completed: evt.completed,
                    total: evt.total,
                    message: None,
                },
            );
            emit_active_tools_status(&app_for_prog);
        },
    )
    .await;

    let mut first_err: Option<String> = None;
    for (name, res) in results {
        if let Err(err) = res {
            first_err = Some(format!("{name}: {err}"));
            break;
        }
    }

    let allow_auto_update = force_yt_dlp_check
        || db_arc
            .lock()
            .map(|d| is_auto_update_tools_enabled(&d))
            .unwrap_or(true);
    if first_err.is_none() && allow_auto_update {
        let cfg = YtDlpAutoUpdateConfig::default();
        if let Err(err) = check_and_update_yt_dlp(
            &client,
            &base_dir,
            &db_arc,
            &manifest,
            force_yt_dlp_check,
            &cfg,
        )
        .await
        {
            eprintln!("HMDM yt-dlp background update check skipped/failed: {err}");
        }
    }

    emit_active_tools_status(app);

    if let Some(err) = first_err {
        update_bootstrap_and_emit(
            app,
            ToolsBootstrapState {
                phase: "error".to_string(),
                current_tool: None,
                completed: 0,
                total,
                message: Some(err.clone()),
            },
        );
        return Err(err);
    }

    update_bootstrap_and_emit(
        app,
        ToolsBootstrapState {
            phase: "ready".to_string(),
            current_tool: None,
            completed: total,
            total,
            message: None,
        },
    );
    Ok(())
}

async fn ensure_tool_ready(
    app: &AppHandle,
    db_arc: &Arc<Mutex<Database>>,
    tool_name: &str,
) -> Result<PathBuf, String> {
    if let Ok(path) = resolve_verified_tool(db_arc, tool_name) {
        return Ok(path);
    }
    sync_managed_tools_locked(app, false).await?;
    resolve_verified_tool(db_arc, tool_name)
}

async fn try_auto_update_yt_dlp_on_failure(
    app: &AppHandle,
    db_arc: &Arc<Mutex<Database>>,
) -> Option<PathBuf> {
    if !db_arc
        .lock()
        .map(|d| is_auto_update_tools_enabled(&d))
        .unwrap_or(true)
    {
        return None;
    }
    let state = app.state::<AppState>();
    let _sync_guard = state.tools_sync_lock.lock().await;
    let manifest = ToolsManifest::embedded().ok()?;
    let base_dir = default_tools_base_dir()?;
    let client = build_platform_http_client().ok()?;
    let cfg = YtDlpAutoUpdateConfig::default();
    match check_and_update_yt_dlp(&client, &base_dir, db_arc, &manifest, true, &cfg).await {
        Ok(AutoUpdateOutcome::Updated { entrypoint, .. }) => {
            emit_active_tools_status(app);
            Some(entrypoint)
        }
        _ => None,
    }
}

#[derive(Default)]
struct ProgressSnapshot<'a> {
    speed: Option<f64>,
    eta: Option<u64>,
    segments: Vec<SegmentInput>,
    segment_speeds: Vec<f64>,
    phase: Option<&'a str>,
}

fn emit_status_snapshot(app: &AppHandle, db: &Database, id: i64, snap: ProgressSnapshot<'_>) {
    if let Ok(Some(rec)) = db.get_download(id) {
        let _ = app.emit(
            "hmdm://download-progress",
            DownloadProgressPayload {
                download_id: id,
                status: rec.status,
                downloaded_bytes: rec.downloaded_bytes,
                total_bytes: rec.total_bytes,
                speed_bytes_per_sec: snap.speed,
                eta_seconds: snap.eta,
                segments: snap.segments,
                segment_speeds: snap.segment_speeds,
                phase: snap.phase.map(str::to_string),
                error_code: rec.error_code,
                error_message: rec.error_message,
            },
        );
    }
}

fn notify_completion(app: &AppHandle, db: &Database, rec: &DownloadRecord) {
    let lang = current_ui_lang(db);
    let (toast_title, open_label) = if lang == "ar" {
        ("اكتمل التحميل — HMDM", "افتح الفيديو")
    } else {
        ("Download Complete — HMDM", "Open Video")
    };
    let final_path = Path::new(&rec.save_path);
    let _ = app.emit(
        "hmdm://download-completed",
        DownloadCompletedPayload {
            download_id: rec.id,
            filename: rec.filename.clone(),
            save_path: rec.save_path.clone(),
        },
    );
    let _ = toast::show_completion_toast(toast_title, &rec.filename, open_label, final_path);
}

fn decrypt_headers_map(db: &Database, download_id: i64) -> BTreeMap<String, String> {
    if let Ok(Some(raw)) = db.decrypt_download_headers(download_id) {
        if let Ok(map) = serde_json::from_str::<BTreeMap<String, String>>(&raw) {
            return map;
        }
    }
    BTreeMap::new()
}

fn netscape_cookies_from_ipc(
    cookies: &[IpcCookie],
    headers: &BTreeMap<String, String>,
    url: &str,
) -> Vec<NetscapeCookie> {
    if !cookies.is_empty() {
        return cookies
            .iter()
            .map(|c| NetscapeCookie {
                domain: c.domain.clone(),
                include_subdomains: c.include_subdomains,
                path: c.path.clone(),
                secure: c.secure,
                expires_at: c.expires_at,
                name: c.name.clone(),
                value: c.value.clone(),
            })
            .collect();
    }

    let cookie_hdr = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("cookie"))
        .map(|(_, v)| v.as_str());
    let Some(raw) = cookie_hdr else {
        return Vec::new();
    };
    let Ok(parsed) = validate_download_url(url) else {
        return Vec::new();
    };
    let Some(host) = parsed.host_str() else {
        return Vec::new();
    };
    raw.split(';')
        .filter_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            Some(NetscapeCookie {
                domain: format!(".{host}"),
                include_subdomains: true,
                path: "/".to_string(),
                secure: parsed.scheme() == "https",
                expires_at: 1_900_000_000,
                name: name.trim().to_string(),
                value: value.trim().to_string(),
            })
        })
        .collect()
}

fn pump_lines<R: AsyncRead + Unpin + Send + 'static>(reader: R, tx: mpsc::UnboundedSender<String>) {
    tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
}

fn find_fresh_sidecar_output(
    save_dir: &Path,
    stem: &str,
    started_at: SystemTime,
    fallback: &Path,
) -> PathBuf {
    let mut best: Option<(SystemTime, u64, PathBuf)> = None;
    if let Ok(entries) = std::fs::read_dir(save_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.ends_with(".part")
                || name.ends_with(".ytdl")
                || name.ends_with(".tmp")
                || name.starts_with(".hmdm-cookies-")
            {
                continue;
            }
            let file_stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if !file_stem.starts_with(stem) {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if let Ok(modified) = meta.modified() {
                    if modified + Duration::from_secs(2) >= started_at {
                        let candidate = (modified, meta.len(), path);
                        if best
                            .as_ref()
                            .is_none_or(|b| candidate.1 > b.1 || candidate.0 > b.0)
                        {
                            best = Some(candidate);
                        }
                    }
                }
            }
        }
    }
    best.map(|(_, _, p)| p)
        .unwrap_or_else(|| fallback.to_path_buf())
}

struct ActiveJobCleanup {
    active_jobs: Arc<Mutex<HashMap<i64, watch::Sender<bool>>>>,
    download_id: i64,
}

impl Drop for ActiveJobCleanup {
    fn drop(&mut self) {
        if let Ok(mut jobs) = self.active_jobs.lock() {
            jobs.remove(&self.download_id);
        }
    }
}

async fn execute_yt_dlp_worker(
    app: &AppHandle,
    db_arc: &Arc<Mutex<Database>>,
    rec: &DownloadRecord,
    cookies: &[IpcCookie],
    impersonate: Option<String>,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<(), (DownloadStatus, &'static str, String)> {
    let mut yt_dlp_exe = ensure_tool_ready(app, db_arc, "yt-dlp")
        .await
        .map_err(|e| (DownloadStatus::Failed, "MISSING_TOOL", e))?;
    let deno_exe = ensure_tool_ready(app, db_arc, "deno")
        .await
        .map_err(|e| (DownloadStatus::Failed, "MISSING_TOOL", e))?;
    let ffmpeg_exe = ensure_tool_ready(app, db_arc, "ffmpeg")
        .await
        .map_err(|e| (DownloadStatus::Failed, "MISSING_TOOL", e))?;

    let save_path = PathBuf::from(&rec.save_path);
    let save_dir = save_path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(save_dir)
        .map_err(|e| (DownloadStatus::Failed, "IO_ERROR", e.to_string()))?;

    check_disk_preflight(save_dir, None, DownloadSourceKind::Platform)
        .map_err(|e| (DownloadStatus::Failed, "PREFLIGHT_FAILED", e.to_string()))?;
    let _sleep_guard = SleepInhibitorGuard::acquire()
        .map_err(|e| (DownloadStatus::Failed, "PREFLIGHT_FAILED", e.to_string()))?;

    let raw_headers = {
        let guard = db_arc.lock().map_err(|_| {
            (
                DownloadStatus::Failed,
                "DB_ERROR",
                "db lock poisoned".into(),
            )
        })?;
        decrypt_headers_map(&guard, rec.id)
    };
    let netscape = netscape_cookies_from_ipc(cookies, &raw_headers, &rec.url);
    let headers: BTreeMap<String, String> = raw_headers
        .into_iter()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
        .collect();

    let stem = save_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video")
        .to_string();
    let template = save_dir.join(format!("{stem}.%(ext)s"));

    if let Ok(guard) = db_arc.lock() {
        let _ = guard.update_download_status(rec.id, DownloadStatus::Downloading, None, None);
        emit_status_snapshot(app, &guard, rec.id, ProgressSnapshot::default());
    }

    let mut use_cookies_file = false;
    let mut updated_on_failure = false;
    for _attempt in 0..3 {
        let _cookie_guard = if use_cookies_file && !netscape.is_empty() {
            Some(
                TempCookiesFile::create_in(save_dir, &netscape)
                    .map_err(|e| (DownloadStatus::Failed, "COOKIE_ERR", e.to_string()))?,
            )
        } else {
            None
        };

        let spec = YtDlpJobSpec {
            url: rec.url.clone(),
            output_template: template.clone(),
            format_preset: FormatPreset::from_id(&rec.format_preset),
            format_selector: rec.format_selector.clone(),
            deno_path: deno_exe.clone(),
            ffmpeg_path: ffmpeg_exe.clone(),
            cookies_path: _cookie_guard.as_ref().map(|c| c.path().to_path_buf()),
            headers: headers.clone(),
            impersonate: impersonate.clone(),
        };

        let started_at = SystemTime::now();
        let (job_guard, mut child) = spawn_yt_dlp(&spec, &yt_dlp_exe)
            .map_err(|e| (DownloadStatus::Failed, "SIDECAR_SPAWN", e.to_string()))?;

        let (line_tx, mut line_rx) = mpsc::unbounded_channel();
        if let Some(stdout) = child.stdout.take() {
            pump_lines(stdout, line_tx.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            pump_lines(stderr, line_tx.clone());
        }
        drop(line_tx);

        let mut last_emit = Instant::now() - PROGRESS_EMIT_INTERVAL;
        let mut saw_age_gate = false;
        let mut saw_drm: Option<String> = None;
        let mut last_line_err = String::new();

        loop {
            tokio::select! {
                biased;
                _ = async {
                    while !*cancel_rx.borrow_and_update() {
                        if cancel_rx.changed().await.is_err() {
                            std::future::pending::<()>().await;
                        }
                    }
                } => {
                    drop(job_guard);
                    let _ = child.wait().await;
                    return Err((DownloadStatus::Paused, "PAUSED", String::new()));
                }
                maybe_line = line_rx.recv() => {
                    let Some(line) = maybe_line else { break; };
                    match parse_yt_dlp_line(&line) {
                        Some(YtDlpEvent::Progress(p)) => {
                            if last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
                                last_emit = Instant::now();
                                if let Ok(guard) = db_arc.lock() {
                                    let _ = guard.update_download_progress_direct(
                                        rec.id,
                                        p.downloaded_bytes as i64,
                                        p.total_bytes.map(|t| t as i64),
                                    );
                                    emit_status_snapshot(
                                        app,
                                        &guard,
                                        rec.id,
                                        ProgressSnapshot {
                                            speed: p.speed_bytes_per_sec,
                                            eta: p.eta_seconds,
                                            ..Default::default()
                                        },
                                    );
                                }
                            }
                        }
                        Some(YtDlpEvent::AgeGateDetected) => {
                            saw_age_gate = true;
                        }
                        Some(YtDlpEvent::DrmDetected(msg)) => {
                            saw_drm = Some(msg);
                        }
                        Some(YtDlpEvent::PostProcessing(_)) => {
                            if let Ok(guard) = db_arc.lock() {
                                emit_status_snapshot(
                                    app,
                                    &guard,
                                    rec.id,
                                    ProgressSnapshot {
                                        eta: Some(0),
                                        phase: Some("muxing"),
                                        ..Default::default()
                                    },
                                );
                            }
                        }
                        None => {
                            if line.to_ascii_lowercase().contains("error:") {
                                last_line_err = redact_log_line(&line);
                            }
                        }
                    }
                }
            }
        }

        let status = child
            .wait()
            .await
            .map_err(|e| (DownloadStatus::Failed, "SIDECAR_WAIT", e.to_string()))?;
        drop(job_guard);

        if let Some(drm_msg) = saw_drm {
            return Err((DownloadStatus::Failed, "DRM_PROTECTED", drm_msg));
        }

        if status.success() {
            let final_path = find_fresh_sidecar_output(save_dir, &stem, started_at, &save_path);
            if final_path.is_file() {
                let _ = apply_mark_of_the_web(&final_path, &rec.url, rec.page_url.as_deref());
            }
            let file_len = std::fs::metadata(&final_path)
                .map(|m| m.len() as i64)
                .unwrap_or(rec.downloaded_bytes);
            if let Ok(guard) = db_arc.lock() {
                let final_name = final_path
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_else(|| rec.filename.clone());
                let _ = guard.update_download_metadata(
                    rec.id,
                    Some(&rec.url),
                    &final_name,
                    &final_path.display().to_string(),
                    Some(file_len),
                    false,
                    None,
                    None,
                    false,
                );
                let _ = guard.update_download_progress_direct(rec.id, file_len, Some(file_len));
            }
            return Ok(());
        }

        if saw_age_gate && !use_cookies_file && !netscape.is_empty() {
            use_cookies_file = true;
            continue;
        }

        if saw_age_gate {
            return Err((
                DownloadStatus::NeedsRefresh,
                "AGE_GATE_COOKIES_REQUIRED",
                "Video requires logged-in browser session cookies".to_string(),
            ));
        }

        if !updated_on_failure {
            updated_on_failure = true;
            if let Some(new_exe) = try_auto_update_yt_dlp_on_failure(app, db_arc).await {
                yt_dlp_exe = new_exe;
                continue;
            }
        }

        return Err((
            DownloadStatus::Failed,
            "YT_DLP_FAILED",
            if last_line_err.is_empty() {
                format!("yt-dlp exited with status {status}")
            } else {
                last_line_err
            },
        ));
    }

    Err((
        DownloadStatus::Failed,
        "YT_DLP_FAILED",
        "yt-dlp retry exhausted".to_string(),
    ))
}

async fn execute_m3u8_worker(
    app: &AppHandle,
    db_arc: &Arc<Mutex<Database>>,
    rec: &DownloadRecord,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<(), (DownloadStatus, &'static str, String)> {
    let m3u8_exe = ensure_tool_ready(app, db_arc, "n_m3u8dl_re")
        .await
        .map_err(|e| (DownloadStatus::Failed, "MISSING_TOOL", e))?;
    let ffmpeg_exe = ensure_tool_ready(app, db_arc, "ffmpeg")
        .await
        .map_err(|e| (DownloadStatus::Failed, "MISSING_TOOL", e))?;

    let save_path = PathBuf::from(&rec.save_path);
    let save_dir = save_path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(save_dir)
        .map_err(|e| (DownloadStatus::Failed, "IO_ERROR", e.to_string()))?;

    check_disk_preflight(save_dir, None, DownloadSourceKind::Hls)
        .map_err(|e| (DownloadStatus::Failed, "PREFLIGHT_FAILED", e.to_string()))?;
    let _sleep_guard = SleepInhibitorGuard::acquire()
        .map_err(|e| (DownloadStatus::Failed, "PREFLIGHT_FAILED", e.to_string()))?;

    let headers = {
        let guard = db_arc.lock().map_err(|_| {
            (
                DownloadStatus::Failed,
                "DB_ERROR",
                "db lock poisoned".into(),
            )
        })?;
        decrypt_headers_map(&guard, rec.id)
    };
    let stem = save_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("stream")
        .to_string();

    if let Ok(guard) = db_arc.lock() {
        let _ = guard.update_download_status(rec.id, DownloadStatus::Downloading, None, None);
        emit_status_snapshot(app, &guard, rec.id, ProgressSnapshot::default());
    }

    let spec = M3u8JobSpec {
        url: rec.url.clone(),
        save_dir: save_dir.to_path_buf(),
        save_name: stem.clone(),
        ffmpeg_path: ffmpeg_exe,
        prefer_arabic_audio: true,
        prefer_arabic_subtitles: true,
        external_subtitles: Vec::new(),
        headers,
    };

    let started_at = SystemTime::now();
    let (job_guard, mut child) = spawn_m3u8dl(&spec, &m3u8_exe)
        .map_err(|e| (DownloadStatus::Failed, "SIDECAR_SPAWN", e.to_string()))?;

    let (line_tx, mut line_rx) = mpsc::unbounded_channel();
    if let Some(stdout) = child.stdout.take() {
        pump_lines(stdout, line_tx.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        pump_lines(stderr, line_tx.clone());
    }
    drop(line_tx);

    let mut last_emit = Instant::now() - PROGRESS_EMIT_INTERVAL;
    let mut saw_drm: Option<String> = None;

    loop {
        tokio::select! {
            biased;
            _ = async {
                while !*cancel_rx.borrow_and_update() {
                    if cancel_rx.changed().await.is_err() {
                        std::future::pending::<()>().await;
                    }
                }
            } => {
                drop(job_guard);
                let _ = child.wait().await;
                return Err((DownloadStatus::Paused, "PAUSED", String::new()));
            }
            maybe_line = line_rx.recv() => {
                let Some(line) = maybe_line else { break; };
                match parse_m3u8dl_line(&line) {
                    Some(M3u8Event::Progress { progress: p, .. }) => {
                        if last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
                            last_emit = Instant::now();
                            if let Ok(guard) = db_arc.lock() {
                                let dl = if p.downloaded_bytes > 0 {
                                    p.downloaded_bytes as i64
                                } else {
                                    ((p.percent / 100.0) * 1000.0) as i64
                                };
                                let tot = p.total_bytes.map(|t| t as i64).or(Some(1000));
                                let _ = guard.update_download_progress_direct(rec.id, dl, tot);
                                emit_status_snapshot(
                                    app,
                                    &guard,
                                    rec.id,
                                    ProgressSnapshot {
                                        speed: p.speed_bytes_per_sec,
                                        eta: p.eta_seconds,
                                        ..Default::default()
                                    },
                                );
                            }
                        }
                    }
                    Some(M3u8Event::DrmDetected(msg)) => {
                        saw_drm = Some(msg);
                    }
                    Some(M3u8Event::Muxing(_)) => {
                        if let Ok(guard) = db_arc.lock() {
                            emit_status_snapshot(
                                app,
                                &guard,
                                rec.id,
                                ProgressSnapshot {
                                    eta: Some(0),
                                    phase: Some("muxing"),
                                    ..Default::default()
                                },
                            );
                        }
                    }
                    Some(M3u8Event::Done) | None => {}
                }
            }
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| (DownloadStatus::Failed, "SIDECAR_WAIT", e.to_string()))?;
    drop(job_guard);

    if let Some(drm_msg) = saw_drm {
        return Err((DownloadStatus::Failed, "DRM_PROTECTED", drm_msg));
    }

    if status.success() {
        let final_path = find_fresh_sidecar_output(save_dir, &stem, started_at, &save_path);
        if final_path.is_file() {
            let _ = apply_mark_of_the_web(&final_path, &rec.url, rec.page_url.as_deref());
        }
        let file_len = std::fs::metadata(&final_path)
            .map(|m| m.len() as i64)
            .unwrap_or(rec.downloaded_bytes);
        if let Ok(guard) = db_arc.lock() {
            let final_name = final_path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_else(|| rec.filename.clone());
            let _ = guard.update_download_metadata(
                rec.id,
                Some(&rec.url),
                &final_name,
                &final_path.display().to_string(),
                Some(file_len),
                false,
                None,
                None,
                false,
            );
            let _ = guard.update_download_progress_direct(rec.id, file_len, Some(file_len));
        }
        return Ok(());
    }

    Err((
        DownloadStatus::Failed,
        "M3U8DL_FAILED",
        format!("N_m3u8DL-RE exited with status {status}"),
    ))
}

fn pick_fast_format_for_preset(
    formats: &[ProbedVideoFormat],
    preset: FormatPreset,
) -> Option<ProbedVideoFormat> {
    if preset.is_audio_only() || matches!(preset, FormatPreset::MkvBest) {
        return None;
    }
    let (max_height, target_ext) = match preset {
        FormatPreset::Mp4480p => (Some(480u32), "mp4"),
        FormatPreset::Mp4720p => (Some(720u32), "mp4"),
        FormatPreset::Mp41080p => (Some(1080u32), "mp4"),
        FormatPreset::Mp4Best => (None, "mp4"),
        FormatPreset::WebmBest => (None, "webm"),
        FormatPreset::MkvBest
        | FormatPreset::AudioMp3
        | FormatPreset::AudioM4a
        | FormatPreset::AudioOpus => return None,
    };

    formats
        .iter()
        .filter(|f| {
            f.is_fast_direct_eligible
                && !f.is_audio_only
                && f.container.eq_ignore_ascii_case(target_ext)
                && max_height.is_none_or(|cap| f.height.is_some_and(|h| h <= cap))
                && f.video_stream_url
                    .as_deref()
                    .is_some_and(|u| validate_download_url(u).is_ok())
                && f.audio_stream_url
                    .as_deref()
                    .is_none_or(|u| validate_download_url(u).is_ok())
        })
        .max_by_key(|f| (f.height.unwrap_or(0), f.filesize_bytes.unwrap_or(0)))
        .cloned()
}

async fn execute_fast_video_worker(
    app: &AppHandle,
    db_arc: &Arc<Mutex<Database>>,
    rec: &DownloadRecord,
    plan: FastVideoPlan,
    cancel_rx: &watch::Receiver<bool>,
) -> Result<(), (DownloadStatus, &'static str, String)> {
    let ffmpeg_exe = ensure_tool_ready(app, db_arc, "ffmpeg")
        .await
        .map_err(|e| (DownloadStatus::Failed, "MISSING_TOOL", e))?;

    let save_path = PathBuf::from(&rec.save_path);
    let save_dir = save_path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(save_dir)
        .map_err(|e| (DownloadStatus::Failed, "IO_ERROR", e.to_string()))?;

    check_disk_preflight(
        save_dir,
        rec.total_bytes.and_then(|v| u64::try_from(v).ok()),
        DownloadSourceKind::Platform,
    )
    .map_err(|e| (DownloadStatus::Failed, "PREFLIGHT_FAILED", e.to_string()))?;
    let _sleep_guard = SleepInhibitorGuard::acquire()
        .map_err(|e| (DownloadStatus::Failed, "PREFLIGHT_FAILED", e.to_string()))?;

    let (max_connections, speed_limit_bps, mut headers) = {
        let guard = db_arc.lock().map_err(|_| {
            (
                DownloadStatus::Failed,
                "DB_ERROR",
                "db lock poisoned".into(),
            )
        })?;
        let _ = guard.update_download_status(rec.id, DownloadStatus::Downloading, None, None);
        emit_status_snapshot(app, &guard, rec.id, ProgressSnapshot::default());
        let (conns, limit) = read_http_settings(&guard);
        let db_headers = decrypt_headers_map(&guard, rec.id)
            .into_iter()
            .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
            .collect::<BTreeMap<String, String>>();
        (conns, limit, db_headers)
    };
    if let Some(ref page) = rec.page_url {
        if !headers.keys().any(|k| k.eq_ignore_ascii_case("referer")) {
            headers.insert("Referer".to_string(), page.clone());
        }
    }
    for (k, v) in plan.headers {
        headers.insert(k, v);
    }

    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<HttpProgressEvent>();
    let app_for_prog = app.clone();
    let db_for_prog = Arc::clone(db_arc);
    let dl_id = rec.id;
    let forwarder = tokio::spawn(async move {
        let mut last_emit = Instant::now() - PROGRESS_EMIT_INTERVAL;
        while let Some(evt) = prog_rx.recv().await {
            let all_done = !evt.segments.is_empty()
                && evt
                    .total_bytes
                    .is_some_and(|t| t > 0 && evt.downloaded_bytes >= t)
                && evt
                    .segments
                    .iter()
                    .all(|s| s.state == SegmentState::Completed);
            if all_done || last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
                last_emit = Instant::now();
                if let Ok(mut guard) = db_for_prog.lock() {
                    let _ = guard.update_download_progress_direct(
                        dl_id,
                        evt.downloaded_bytes as i64,
                        evt.total_bytes.map(|t| t as i64),
                    );
                    let _ = guard.upsert_segments(dl_id, &evt.segments);
                    emit_status_snapshot(
                        &app_for_prog,
                        &guard,
                        dl_id,
                        ProgressSnapshot {
                            speed: Some(evt.speed_bytes_per_sec),
                            eta: evt.eta_seconds,
                            segments: evt.segments,
                            segment_speeds: evt.segment_speeds,
                            phase: if all_done { Some("muxing") } else { None },
                        },
                    );
                }
            }
        }
    });

    let res = run_fast_video_download(
        FastVideoRequest {
            download_id: rec.id,
            page_url: rec.page_url.clone(),
            save_path,
            video_url: plan.video_url,
            audio_url: plan.audio_url,
            headers,
            ffmpeg_path: ffmpeg_exe,
            max_connections,
            speed_limit_bps,
            allow_insecure_loopback: false,
        },
        cancel_rx.clone(),
        Some(prog_tx),
    )
    .await;
    let _ = forwarder.await;

    match res {
        Ok(outcome) => {
            if let Ok(guard) = db_arc.lock() {
                let final_name = outcome
                    .final_path
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_else(|| rec.filename.clone());
                let total_i64 = i64::try_from(outcome.total_bytes).ok();
                let _ = guard.update_download_metadata(
                    rec.id,
                    Some(&rec.url),
                    &final_name,
                    &outcome.final_path.display().to_string(),
                    total_i64,
                    false,
                    None,
                    None,
                    true,
                );
                if let Some(bytes_i64) = total_i64 {
                    let _ =
                        guard.update_download_progress_direct(rec.id, bytes_i64, Some(bytes_i64));
                }
            }
            Ok(())
        }
        Err(FastVideoError::Paused) => Err((DownloadStatus::Paused, "PAUSED", String::new())),
        Err(err) => Err((
            DownloadStatus::Failed,
            "FAST_VIDEO_FALLBACK",
            err.to_string(),
        )),
    }
}

fn spawn_download_job(app: &AppHandle, download_id: i64, cookies: Vec<IpcCookie>) {
    let state = app.state::<AppState>();
    let db_arc = Arc::clone(&state.db);
    let active_jobs_arc = Arc::clone(&state.active_jobs);
    let fast_video_plans_arc = Arc::clone(&state.fast_video_plans);

    let mut cancel_rx = {
        let Ok(mut jobs) = active_jobs_arc.lock() else {
            return;
        };
        if jobs.contains_key(&download_id) {
            return;
        }
        let (tx, rx) = watch::channel(false);
        jobs.insert(download_id, tx);
        rx
    };

    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _cleanup = ActiveJobCleanup {
            active_jobs: active_jobs_arc,
            download_id,
        };

        let rec_opt = {
            let Ok(guard) = db_arc.lock() else { return };
            guard.get_download(download_id).ok().flatten()
        };
        let Some(rec) = rec_opt else { return };
        if matches!(rec.status, DownloadStatus::Completed) {
            return;
        }

        let (route, _) = classify_download_route(&rec.url, Some(rec.source_kind));
        let outcome: Result<(), (DownloadStatus, &'static str, String)> = match route {
            EngineRoute::RustHttp => {
                let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<HttpProgressEvent>();
                let app_for_prog = app_handle.clone();
                let db_for_prog = Arc::clone(&db_arc);
                let forwarder = tokio::spawn(async move {
                    let mut last_emit = Instant::now() - PROGRESS_EMIT_INTERVAL;
                    while let Some(evt) = prog_rx.recv().await {
                        if last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
                            last_emit = Instant::now();
                            if let Ok(guard) = db_for_prog.lock() {
                                emit_status_snapshot(
                                    &app_for_prog,
                                    &guard,
                                    evt.download_id,
                                    ProgressSnapshot {
                                        speed: Some(evt.speed_bytes_per_sec),
                                        eta: evt.eta_seconds,
                                        segments: evt.segments,
                                        segment_speeds: evt.segment_speeds,
                                        phase: None,
                                    },
                                );
                            }
                        }
                    }
                });

                let (max_connections, speed_limit_bps, mut headers) = db_arc
                    .lock()
                    .map(|guard| {
                        let (conns, limit) = read_http_settings(&guard);
                        let hdrs = decrypt_headers_map(&guard, rec.id);
                        (conns, limit, hdrs)
                    })
                    .unwrap_or_else(|_| (16, None, BTreeMap::new()));
                if let Some(ref page) = rec.page_url {
                    if !headers.keys().any(|k| k.eq_ignore_ascii_case("referer")) {
                        headers.insert("Referer".to_string(), page.clone());
                    }
                }
                if !cookies.is_empty() && !headers.keys().any(|k| k.eq_ignore_ascii_case("cookie"))
                {
                    let cookie_pair: String = cookies
                        .iter()
                        .filter(|c| !c.name.trim().is_empty())
                        .map(|c| format!("{}={}", c.name.trim(), c.value.trim()))
                        .collect::<Vec<_>>()
                        .join("; ");
                    if !cookie_pair.is_empty() {
                        headers.insert("Cookie".to_string(), cookie_pair);
                    }
                }

                let http_res = run_http_download(
                    Arc::clone(&db_arc),
                    HttpDownloadRequest {
                        download_id,
                        url: rec.url.clone(),
                        referrer_url: rec.page_url.clone(),
                        save_path: PathBuf::from(&rec.save_path),
                        headers,
                    },
                    HttpEngineConfig {
                        segment_count: max_connections,
                        speed_limit_bps,
                        ..HttpEngineConfig::default()
                    },
                    cancel_rx.clone(),
                    Some(prog_tx),
                )
                .await;
                let _ = forwarder.await;

                match http_res {
                    Ok(_) => Ok(()),
                    Err(HttpEngineError::Paused) => {
                        Err((DownloadStatus::Paused, "PAUSED", String::new()))
                    }
                    Err(HttpEngineError::BlockedOrExpired { status, reason }) => {
                        if resolve_verified_tool(&db_arc, "yt-dlp").is_ok()
                            && resolve_verified_tool(&db_arc, "deno").is_ok()
                            && resolve_verified_tool(&db_arc, "ffmpeg").is_ok()
                        {
                            execute_yt_dlp_worker(
                                &app_handle,
                                &db_arc,
                                &rec,
                                &cookies,
                                Some("chrome".to_string()),
                                &mut cancel_rx,
                            )
                            .await
                        } else {
                            Err((
                                DownloadStatus::NeedsRefresh,
                                "HTTP_BLOCKED",
                                format!("HTTP {status}: {reason}"),
                            ))
                        }
                    }
                    Err(err) => Err((DownloadStatus::Failed, "HTTP_ERROR", err.to_string())),
                }
            }
            EngineRoute::YtDlp => {
                let mut maybe_plan = fast_video_plans_arc
                    .lock()
                    .ok()
                    .and_then(|m| m.get(&download_id).cloned());
                let preset = FormatPreset::from_id(&rec.format_preset);
                let mut drm_err: Option<(DownloadStatus, &'static str, String)> = None;

                if maybe_plan.is_none()
                    && rec.format_selector.is_none()
                    && !preset.is_audio_only()
                    && !matches!(preset, FormatPreset::MkvBest)
                {
                    if let (Ok(yt_exe), Ok(deno_exe)) = (
                        ensure_tool_ready(&app_handle, &db_arc, "yt-dlp").await,
                        ensure_tool_ready(&app_handle, &db_arc, "deno").await,
                    ) {
                        let raw_headers = db_arc
                            .lock()
                            .map(|g| decrypt_headers_map(&g, rec.id))
                            .unwrap_or_default();
                        let netscape = netscape_cookies_from_ipc(&cookies, &raw_headers, &rec.url);
                        let clean_headers: BTreeMap<String, String> = raw_headers
                            .into_iter()
                            .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
                            .collect();
                        let temp_dir = std::env::temp_dir();
                        let cookie_guard = if !netscape.is_empty() {
                            TempCookiesFile::create_in(&temp_dir, &netscape).ok()
                        } else {
                            None
                        };

                        let probe_res = tokio::select! {
                            biased;
                            _ = async {
                                while !*cancel_rx.borrow_and_update() {
                                    if cancel_rx.changed().await.is_err() {
                                        std::future::pending::<()>().await;
                                    }
                                }
                            } => {
                                drm_err = Some((DownloadStatus::Paused, "PAUSED", String::new()));
                                None
                            }
                            res = probe_yt_dlp_formats(
                                &rec.url,
                                &deno_exe,
                                &yt_exe,
                                cookie_guard.as_ref().map(|c| c.path()),
                                &clean_headers,
                                None,
                            ) => Some(res),
                        };

                        if let Some(Ok(info)) = probe_res {
                            if info.is_drm {
                                drm_err = Some((
                                    DownloadStatus::Failed,
                                    "DRM_PROTECTED",
                                    "DRM-protected stream cannot be downloaded".to_string(),
                                ));
                            } else if let Some(fmt) =
                                pick_fast_format_for_preset(&info.formats, preset)
                            {
                                if let Some(v_url) = fmt.video_stream_url {
                                    let plan = FastVideoPlan {
                                        video_url: v_url,
                                        audio_url: fmt.audio_stream_url,
                                        headers: fmt.stream_headers,
                                    };
                                    if let Ok(mut map) = fast_video_plans_arc.lock() {
                                        map.insert(download_id, plan.clone());
                                    }
                                    maybe_plan = Some(plan);
                                }
                            }
                        }
                    }
                }

                if let Some(err) = drm_err {
                    Err(err)
                } else if let Some(plan) = maybe_plan {
                    match execute_fast_video_worker(&app_handle, &db_arc, &rec, plan, &cancel_rx)
                        .await
                    {
                        Ok(()) => {
                            if let Ok(mut map) = fast_video_plans_arc.lock() {
                                map.remove(&download_id);
                            }
                            Ok(())
                        }
                        Err((DownloadStatus::Paused, c, m)) => Err((DownloadStatus::Paused, c, m)),
                        Err(_) => {
                            if let Ok(mut map) = fast_video_plans_arc.lock() {
                                map.remove(&download_id);
                            }
                            if let Ok(guard) = db_arc.lock() {
                                let _ = guard.clear_segments(download_id);
                            }
                            if *cancel_rx.borrow() {
                                Err((DownloadStatus::Paused, "PAUSED", String::new()))
                            } else {
                                execute_yt_dlp_worker(
                                    &app_handle,
                                    &db_arc,
                                    &rec,
                                    &cookies,
                                    None,
                                    &mut cancel_rx,
                                )
                                .await
                            }
                        }
                    }
                } else {
                    execute_yt_dlp_worker(
                        &app_handle,
                        &db_arc,
                        &rec,
                        &cookies,
                        None,
                        &mut cancel_rx,
                    )
                    .await
                }
            }
            EngineRoute::M3u8Dl => {
                execute_m3u8_worker(&app_handle, &db_arc, &rec, &mut cancel_rx).await
            }
        };

        if let Ok(guard) = db_arc.lock() {
            match outcome {
                Ok(()) => {
                    if let Ok(mut map) = fast_video_plans_arc.lock() {
                        map.remove(&download_id);
                    }
                    let _ = guard.update_download_status(
                        download_id,
                        DownloadStatus::Completed,
                        None,
                        None,
                    );
                    if let Ok(Some(updated)) = guard.get_download(download_id) {
                        emit_status_snapshot(
                            &app_handle,
                            &guard,
                            download_id,
                            ProgressSnapshot {
                                eta: Some(0),
                                ..Default::default()
                            },
                        );
                        notify_completion(&app_handle, &guard, &updated);
                    }
                }
                Err((DownloadStatus::Paused, _, _)) => {
                    let _ = guard.update_download_status(
                        download_id,
                        DownloadStatus::Paused,
                        None,
                        None,
                    );
                    emit_status_snapshot(
                        &app_handle,
                        &guard,
                        download_id,
                        ProgressSnapshot::default(),
                    );
                }
                Err((status, code, msg)) => {
                    let clean_msg = redact_log_line(&msg);
                    let _ = guard.update_download_status(
                        download_id,
                        status,
                        Some(code),
                        Some(&clean_msg),
                    );
                    emit_status_snapshot(
                        &app_handle,
                        &guard,
                        download_id,
                        ProgressSnapshot::default(),
                    );
                }
            }
        }
    });
}

fn push_recent_ipc_event(queue: &mut VecDeque<IpcEventPayload>, payload: IpcEventPayload) {
    queue.push_front(payload);
    while queue.len() > MAX_RECENT_IPC_EVENTS {
        queue.pop_back();
    }
}

fn show_or_create_main_window(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.hide_generation.fetch_add(1, Ordering::SeqCst);

    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return;
    }

    if let Some(cfg) = app.config().app.windows.first() {
        match WebviewWindowBuilder::from_config(app, cfg) {
            Ok(builder) => match builder.build() {
                Ok(win) => {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
                Err(err) => eprintln!("HMDM failed to build main window: {err}"),
            },
            Err(err) => eprintln!("HMDM failed to prepare main window builder: {err}"),
        }
    }
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn run_install_tools_cli() -> i32 {
    let manifest = match ToolsManifest::embedded() {
        Ok(m) => m,
        Err(err) => {
            eprintln!("HMDM --install-tools manifest error: {err}");
            return 1;
        }
    };
    let Some(base_dir) = default_tools_base_dir() else {
        eprintln!("HMDM --install-tools failed: LOCALAPPDATA unavailable");
        return 1;
    };
    let db = match Database::default_db_path() {
        Some(path) => Database::open(&path).unwrap_or_else(|err| {
            eprintln!("HMDM SQLite open failed ({}): {err}", path.display());
            Database::open_in_memory().expect("in-memory SQLite DB")
        }),
        None => Database::open_in_memory().expect("in-memory SQLite DB"),
    };
    let db_arc = Arc::new(Mutex::new(db));
    let client = match build_platform_http_client() {
        Ok(c) => c,
        Err(err) => {
            eprintln!("HMDM HTTP client init failed: {err}");
            return 1;
        }
    };
    let Ok(rt) = tokio::runtime::Runtime::new() else {
        eprintln!("HMDM failed to start Tokio runtime");
        return 1;
    };

    rt.block_on(async {
        eprintln!(
            "HMDM: installing/verifying managed tools into {}",
            base_dir.display()
        );
        let results =
            ensure_all_tools_installed(&client, &base_dir, &db_arc, &manifest, false, |evt| {
                eprintln!(
                    "  [{}/{}] {} {} -> {}",
                    evt.completed, evt.total, evt.tool_name, evt.version, evt.state
                );
            })
            .await;

        let mut summary = BTreeMap::new();
        let mut exit_code = 0;
        for (name, res) in results {
            match res {
                Ok(path) => {
                    summary.insert(
                        name,
                        serde_json::json!({ "ok": true, "path": path.display().to_string() }),
                    );
                }
                Err(err) => {
                    exit_code = 1;
                    summary.insert(name, serde_json::json!({ "ok": false, "error": err }));
                }
            }
        }

        let update_status = if exit_code == 0 {
            let cfg = YtDlpAutoUpdateConfig::default();
            match check_and_update_yt_dlp(&client, &base_dir, &db_arc, &manifest, false, &cfg).await
            {
                Ok(AutoUpdateOutcome::Updated { version, .. }) => format!("updated:{version}"),
                Ok(AutoUpdateOutcome::UpToDate { version }) => format!("up_to_date:{version}"),
                Ok(AutoUpdateOutcome::SkippedCooldown) => "cooldown".to_string(),
                Err(err) => format!("warning:{err}"),
            }
        } else {
            "skipped".to_string()
        };

        let out = serde_json::json!({
            "tools_dir": base_dir.display().to_string(),
            "yt_dlp_update": update_status,
            "tools": summary,
        });
        let pretty = serde_json::to_string_pretty(&out).unwrap_or_default();
        if let Some(parent) = base_dir.parent() {
            let _ = std::fs::create_dir_all(parent);
            let _ = std::fs::write(parent.join("last-install-tools.json"), &pretty);
        }
        println!("{pretty}");
        exit_code
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if std::env::args().any(|arg| arg == "--install-tools") {
        let code = run_install_tools_cli();
        std::process::exit(code);
    }

    let start_minimized = std::env::args().any(|arg| arg == "--minimized");
    let pipe_name =
        resolve_pipe_name().unwrap_or_else(|_| r"\\.\pipe\hmdm-ipc-fallback".to_string());
    let db = match Database::default_db_path() {
        Some(path) => Database::open(&path).unwrap_or_else(|err| {
            eprintln!(
                "HMDM SQLite open failed ({}): {err}; falling back to in-memory DB",
                path.display()
            );
            Database::open_in_memory().expect("in-memory SQLite DB")
        }),
        None => Database::open_in_memory().expect("in-memory SQLite DB"),
    };
    let _ = db.reset_interrupted_downloads();

    let app_state = AppState {
        info: AppInfo {
            name: "HMDM".to_string(),
            full_name: "Hany Mansi Download Manager".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            pipe_name: pipe_name.clone(),
        },
        quitting: AtomicBool::new(false),
        pipe_server: Mutex::new(None),
        db: Arc::new(Mutex::new(db)),
        next_event_id: AtomicU64::new(1),
        recent_ipc_events: Mutex::new(VecDeque::with_capacity(MAX_RECENT_IPC_EVENTS)),
        hide_generation: AtomicU64::new(0),
        active_jobs: Arc::new(Mutex::new(HashMap::new())),
        fast_video_plans: Arc::new(Mutex::new(HashMap::new())),
        pending_dialog: Mutex::new(None),
        tools_sync_lock: Arc::new(tokio::sync::Mutex::new(())),
        tools_bootstrap: Arc::new(Mutex::new(ToolsBootstrapState::default())),
    };

    let app = tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_tools_manifest,
            get_recent_ipc_events,
            get_tools_status,
            get_tools_bootstrap_state,
            trigger_tools_sync,
            get_settings,
            set_setting,
            get_default_download_dir,
            open_default_download_folder,
            pick_download_folder,
            get_drive_spaces,
            get_autostart_enabled,
            set_autostart_enabled,
            take_pending_dialog,
            probe_download_url,
            confirm_and_start_download,
            list_downloads,
            add_download_url,
            delete_download_entry,
            start_or_resume_download,
            pause_download,
            stop_all_downloads,
            open_download_file,
            open_download_folder,
            get_diagnostic_report
        ])
        .setup(move |app| {
            if start_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
            }

            let bootstrap_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let _ = sync_managed_tools_locked(&bootstrap_handle, false).await;
                loop {
                    tokio::time::sleep(Duration::from_secs(AUTO_UPDATE_INTERVAL_SECS)).await;
                    let state = bootstrap_handle.state::<AppState>();
                    if state.quitting.load(Ordering::SeqCst) {
                        break;
                    }
                    let _ = sync_managed_tools_locked(&bootstrap_handle, false).await;
                }
            });

            let show_item = MenuItem::with_id(app, "show", "Show HMDM", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit HMDM", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("HMDM — Hany Mansi Download Manager")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_or_create_main_window(app),
                    "quit" => {
                        let state = app.state::<AppState>();
                        state.quitting.store(true, Ordering::SeqCst);
                        if let Ok(mut jobs) = state.active_jobs.lock() {
                            for (_, tx) in jobs.drain() {
                                let _ = tx.send(true);
                            }
                        }
                        if let Ok(mut guard) = state.pipe_server.lock() {
                            if let Some(server) = guard.take() {
                                server.stop();
                            }
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_or_create_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            tray_builder.build(app)?;

            let app_handle = app.handle().clone();
            let pipe_for_server = pipe_name.clone();
            let server = tauri::async_runtime::block_on(async move {
                PipeServer::start(pipe_for_server, move |req| match req {
                    IpcRequest::Ping => IpcResponse::Pong,
                    IpcRequest::ShowMain => {
                        let h = app_handle.clone();
                        let _ = app_handle.run_on_main_thread(move || {
                            show_or_create_main_window(&h);
                        });
                        IpcResponse::Pong
                    }
                    IpcRequest::Hello { source, tab_url } => {
                        let state = app_handle.state::<AppState>();
                        let id = state.next_event_id.fetch_add(1, Ordering::SeqCst);
                        let payload = IpcEventPayload {
                            id,
                            source: source.clone(),
                            tab_url,
                            timestamp_ms: now_millis(),
                        };
                        if let Ok(mut guard) = state.recent_ipc_events.lock() {
                            push_recent_ipc_event(&mut guard, payload.clone());
                        }
                        let _ = app_handle.emit("hmdm://ipc-message", payload);
                        let h = app_handle.clone();
                        let _ = app_handle.run_on_main_thread(move || {
                            show_or_create_main_window(&h);
                        });
                        IpcResponse::Ack {
                            app: "HMDM".to_string(),
                            version: env!("CARGO_PKG_VERSION").to_string(),
                            message: format!("Connected to HMDM (source: {source})"),
                        }
                    }
                    IpcRequest::EnqueueDownload {
                        url,
                        page_url,
                        title,
                        filename,
                        source_kind,
                        format_preset,
                        headers,
                        cookies,
                        subtitles,
                        one_click,
                    } => {
                        let state = app_handle.state::<AppState>();
                        let (record_res, should_autostart) = {
                            let Ok(mut db_guard) = state.db.lock() else {
                                return IpcResponse::Error {
                                    message: "Database lock unavailable".to_string(),
                                };
                            };
                            let auto = one_click.unwrap_or_else(|| is_one_click_enabled(&db_guard));
                            let res = enqueue_download_record(
                                &mut db_guard,
                                None,
                                EnqueueParams {
                                    url,
                                    page_url,
                                    title,
                                    filename,
                                    source_kind,
                                    format_preset,
                                    format_selector: None,
                                    headers,
                                    cookies: cookies.clone(),
                                    subtitles,
                                },
                            );
                            (res, auto)
                        };

                        match record_res {
                            Ok(inserted) => {
                                let dl_id = inserted.download.id;
                                let _ = app_handle.emit("hmdm://downloads-changed", dl_id);
                                if should_autostart {
                                    spawn_download_job(&app_handle, dl_id, cookies);
                                } else {
                                    let dialog_payload = OpenDownloadDialogPayload {
                                        download_id: Some(dl_id),
                                        url: inserted.download.url.clone(),
                                        page_url: inserted.download.page_url.clone(),
                                        title: inserted.download.title.clone(),
                                        filename: Some(inserted.download.filename.clone()),
                                        source_kind: Some(inserted.download.source_kind),
                                    };
                                    if let Ok(mut pending) = state.pending_dialog.lock() {
                                        *pending = Some(dialog_payload.clone());
                                    }
                                    let h = app_handle.clone();
                                    let _ = app_handle.run_on_main_thread(move || {
                                        show_or_create_main_window(&h);
                                        let _ =
                                            h.emit("hmdm://open-download-dialog", &dialog_payload);
                                    });
                                }
                                IpcResponse::DownloadAccepted {
                                    download_id: dl_id,
                                    filename: inserted.download.filename,
                                    source_kind: inserted.download.source_kind,
                                }
                            }
                            Err(err) => IpcResponse::Error { message: err },
                        }
                    }
                })
            });

            match server {
                Ok(srv) => {
                    if let Ok(mut guard) = app.state::<AppState>().pipe_server.lock() {
                        *guard = Some(srv);
                    }
                }
                Err(err) => {
                    let signaled = tauri::async_runtime::block_on(send_pipe_request(
                        &pipe_name,
                        &IpcRequest::ShowMain,
                    ));
                    if signaled.is_ok() {
                        std::process::exit(0);
                    }
                    eprintln!("HMDM failed to bind Named Pipe: {err}");
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let _ = window.hide();
                    api.prevent_close();

                    let app_handle = window.app_handle().clone();
                    let gen = app_handle
                        .state::<AppState>()
                        .hide_generation
                        .fetch_add(1, Ordering::SeqCst)
                        + 1;
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(MAIN_WINDOW_DESTROY_DELAY_SECS))
                            .await;
                        let state = app_handle.state::<AppState>();
                        if state.hide_generation.load(Ordering::SeqCst) == gen
                            && !state.quitting.load(Ordering::SeqCst)
                        {
                            if let Some(win) = app_handle.get_webview_window("main") {
                                let _ = win.destroy();
                            }
                        }
                    });
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building HMDM Tauri application");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            let state = app_handle.state::<AppState>();
            if !state.quitting.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_ipc_events_keep_newest_first_and_cap_capacity() {
        let mut queue = VecDeque::new();
        for i in 1..=25u64 {
            push_recent_ipc_event(
                &mut queue,
                IpcEventPayload {
                    id: i,
                    source: "browser-mv3".to_string(),
                    tab_url: None,
                    timestamp_ms: u128::from(i),
                },
            );
        }
        assert_eq!(queue.len(), MAX_RECENT_IPC_EVENTS);
        assert_eq!(queue.front().map(|e| e.id), Some(25));
        assert_eq!(queue.back().map(|e| e.id), Some(6));
    }

    #[test]
    fn add_download_to_db_validates_url_sanitizes_name_and_infers_category() {
        let mut db = Database::open_in_memory().expect("in-memory DB");
        let base_dir = Path::new(r"C:\Users\Test\Videos\HMDM");

        assert!(add_download_to_db(&mut db, "--exec=calc.exe", None, base_dir).is_err());
        assert!(add_download_to_db(&mut db, "ftp://example.com/a.zip", None, base_dir).is_err());

        let item = add_download_to_db(
            &mut db,
            "https://cdn.example.com/watch/CON.mp4?t=1",
            None,
            base_dir,
        )
        .expect("valid URL must persist to SQLite");
        assert_eq!(item.download.filename, "_CON.mp4");
        assert_eq!(item.download.category_id.as_deref(), Some("video"));
        assert_eq!(item.download.format_preset, "mp4_720p");

        let audio = add_download_to_db(
            &mut db,
            "https://cdn.example.com/watch/clip.mp4",
            Some("audio_mp3"),
            base_dir,
        )
        .expect("audio_mp3 preset must persist");
        assert_eq!(audio.download.format_preset, "audio_mp3");
        assert_eq!(audio.download.category_id.as_deref(), Some("music"));
        assert_eq!(db.list_downloads().expect("list_downloads").len(), 2);
    }

    #[test]
    fn toast_xml_escapes_fields_and_embeds_open_video_action() {
        let xml = toast::build_completion_toast_xml(
            "اكتمل التحميل <HMDM>",
            "فيلم & حلقة 1.mp4",
            "افتح الفيديو",
            Path::new(r"C:\Users\Hany\Videos\HMDM\video & 1.mp4"),
        );
        assert!(xml.contains("&lt;HMDM&gt;"));
        assert!(xml.contains("فيلم &amp; حلقة 1.mp4"));
        assert!(xml.contains("افتح الفيديو"));
        assert!(xml.contains("file:///C:/Users/Hany/Videos/HMDM/video%20%26%201.mp4"));
    }

    #[test]
    fn enqueue_download_record_routes_encrypts_cookies_and_saves_subtitles() {
        let mut db = Database::open_in_memory().expect("in-memory DB");
        let base_dir = Path::new(r"C:\Users\Test\Videos\HMDM");
        let mut headers = BTreeMap::new();
        headers.insert(
            "Referer".to_string(),
            "https://cinema.example.com/watch".to_string(),
        );

        let inserted = enqueue_download_record(
            &mut db,
            Some(base_dir),
            EnqueueParams {
                url: "https://cdn.example.com/vod/master.m3u8?token=secret_tok".to_string(),
                page_url: Some("https://cinema.example.com/watch".to_string()),
                title: Some("حلقة 1 & التحدي".to_string()),
                filename: None,
                source_kind: None,
                format_preset: Some("mp4_1080p".to_string()),
                format_selector: None,
                headers,
                cookies: vec![IpcCookie {
                    domain: ".cinema.example.com".to_string(),
                    include_subdomains: true,
                    path: "/".to_string(),
                    secure: true,
                    expires_at: 1_900_000_000,
                    name: "SID".to_string(),
                    value: "super_secret_sid".to_string(),
                }],
                subtitles: vec![IpcSubtitle {
                    url: "https://cdn.example.com/subs/ar.vtt".to_string(),
                    language: Some("ar".to_string()),
                    label: Some("Arabic".to_string()),
                }],
            },
        )
        .expect("enqueue_download_record must succeed");

        assert_eq!(inserted.download.source_kind, DownloadSourceKind::Hls);
        assert_eq!(inserted.download.category_id.as_deref(), Some("video"));
        assert!(inserted.download.filename.ends_with(".mp4"));
        assert_eq!(db.list_streams(inserted.download.id).unwrap().len(), 1);
        let decrypted = db
            .decrypt_download_headers(inserted.download.id)
            .unwrap()
            .expect("headers should be DPAPI encrypted");
        assert!(decrypted.contains("super_secret_sid"));

        let info = AppInfo {
            name: "HMDM".to_string(),
            full_name: "Hany Mansi Download Manager".to_string(),
            version: "0.1.0".to_string(),
            pipe_name: r"\\.\pipe\hmdm-ipc-test".to_string(),
        };
        let _ = db.update_download_status(
            inserted.download.id,
            DownloadStatus::Failed,
            Some("ERR"),
            Some("Cookie: sid=leaked_value failed"),
        );
        let report = build_diagnostic_report(&db, &info, None, &BTreeMap::new());
        assert!(!report.contains("super_secret_sid"));
        assert!(!report.contains("leaked_value"));
        assert!(!report.contains("secret_tok"));
        assert!(report.contains("HMDM"));
    }

    #[test]
    fn resolve_effective_dir_and_http_settings_respect_config() {
        let db = Database::open_in_memory().expect("in-memory DB");
        assert_eq!(
            resolve_effective_download_dir(&db, Some("video")),
            default_download_dir()
        );
        assert_eq!(read_http_settings(&db), (16, None));

        db.set_setting_json("download_dir", &serde_json::json!(r"D:\Downloads\HMDM"))
            .unwrap();
        assert_eq!(
            resolve_effective_download_dir(&db, Some("video")),
            PathBuf::from(r"D:\Downloads\HMDM")
        );

        db.set_setting_json("use_category_subfolders", &serde_json::json!(true))
            .unwrap();
        assert_eq!(
            resolve_effective_download_dir(&db, Some("video")),
            PathBuf::from(r"D:\Downloads\HMDM").join("Video")
        );
        assert_eq!(
            resolve_effective_download_dir(&db, None),
            PathBuf::from(r"D:\Downloads\HMDM")
        );

        db.set_setting_json("max_connections", &serde_json::json!(99))
            .unwrap();
        db.set_setting_json("speed_limit_bps", &serde_json::json!(5_242_880))
            .unwrap();
        assert_eq!(read_http_settings(&db), (32, Some(5_242_880)));

        db.set_setting_json("max_connections", &serde_json::json!(0))
            .unwrap();
        db.set_setting_json("speed_limit_bps", &serde_json::json!(0))
            .unwrap();
        assert_eq!(read_http_settings(&db), (1, None));
    }
}
