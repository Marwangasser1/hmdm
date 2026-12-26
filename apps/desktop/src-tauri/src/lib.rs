mod browser_repair;
mod clipboard_watch;
mod toast;
mod win_dialogs;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_engine::app_updater::{
    evaluate_manifest_update, fetch_latest_manifest, is_auto_check_app_updates_enabled,
    release_page_url_for_version, AppUpdateCheckResult, AppUpdateStatus, UpdateActionKind,
    DEFAULT_UPDATER_ENDPOINT, GITHUB_RELEASES_LATEST_URL,
};
use core_engine::batch::{
    detect_numeric_sequence, expand_batch_pattern, parse_url_list,
    smart_probe_padding_with_options, DetectedBatchSequence, SmartProbeResult,
};
use core_engine::clipboard::{
    ClipboardCandidateKind, ClipboardMonitorConfig, ClipboardMonitorState,
};
use core_engine::content_safety::{
    check_masquerading_filename, check_url_safety, check_yt_dlp_age_limit, ContentSafetyDecision,
};
use core_engine::db::{
    current_is_portable, Database, DownloadDialogUpdate, DownloadRecord, DownloadSourceKind,
    DownloadStatus, DownloadWithSegments, NewDownload, QueueRecord, SegmentInput, SegmentRecord,
    SegmentState, SiteConnectionRecord, StreamInput, StreamType,
};
use core_engine::defender::{scan_file_with_defender, AvScanOutcome};
use core_engine::formats::FormatPreset;
use core_engine::grabber::{
    classify_link_category, crawl_site_links_with_options as run_site_crawler_with_options,
    GrabbedLink, GrabberRequest,
};
use core_engine::http_engine::{
    part_path_for, probe_direct_url_with_options, resolve_unique_final_path, run_http_download,
    HttpDownloadRequest, HttpEngineConfig, HttpEngineError, HttpProgressEvent,
};
use core_engine::ipc::{
    decode_base64, resolve_pipe_name, IpcBrowserSiteRule, IpcCookie, IpcMediaFormat, IpcPageLink,
    IpcRequest, IpcResponse, IpcSubtitle,
};
use core_engine::motw::apply_mark_of_the_web;
use core_engine::mp4_check::{
    strip_meta_byte_range_params, validate_image_magic, validate_mp4_file,
};
use core_engine::pipe::{send_pipe_request, PipeServer};
use core_engine::power::{
    abort_scheduled_shutdown as abort_system_shutdown, execute_system_power_action, PostAction,
};
use core_engine::preflight::{check_disk_preflight, SleepInhibitorGuard};
use core_engine::proxy::{
    decrypt_from_storage, encrypt_for_storage, librqbit_proxy_url, redact_proxy_secrets,
    to_safe_display_url, validate_proxy_config, ProxyConfig, ProxyMode, ProxyScheme,
    StoredProxyConfig,
};
use core_engine::router::{classify_download_route, EngineRoute};
use core_engine::sanitize::{build_safe_output_path, sanitize_filename};
use core_engine::scheduler::{
    current_local_weekday_bit_and_minutes, is_within_schedule_window, select_next_queued_ids,
};
use core_engine::secrets::redact_log_line;
use core_engine::security::{
    cookie_matches_url, is_account_lock_site, validate_download_or_magnet_url,
    validate_download_url,
};
use core_engine::sidecars::fast_video::{
    run_fast_video_download_with_options, FastVideoError, FastVideoRequest,
};
use core_engine::sidecars::ffmpeg_tools::{
    build_compress_args, build_convert_args, probe_media_codecs, run_ffmpeg_tool, CompressPreset,
    ConvertPreset,
};
use core_engine::sidecars::m3u8dl::{
    parse_m3u8dl_line, spawn_m3u8dl_with_proxy, M3u8Event, M3u8JobSpec,
};
use core_engine::sidecars::yt_dlp::{
    parse_yt_dlp_line, probe_yt_dlp_formats_with_proxy, spawn_yt_dlp_with_proxy,
    sweep_stale_cookie_files, NetscapeCookie, ProbedVideoFormat, TempCookiesFile, YtDlpEvent,
    YtDlpJobSpec,
};
use core_engine::site_rules::{normalize_host_pattern, validate_site_rule, NewSiteRule, SiteRule};
use core_engine::tools::{
    build_platform_http_client_with_options, check_and_update_yt_dlp, default_tools_base_dir,
    ensure_all_tools_installed, inspect_active_tools_status, resolve_active_tool_entrypoint,
    sha256_hex, AutoUpdateOutcome, HttpClientOptions, ToolBootstrapProgress, ToolStatus,
    ToolsManifest, YtDlpAutoUpdateConfig,
};
use core_engine::torrent::{
    TorrentError, TorrentManager, TorrentProbeInfo, TorrentProgressEvent, TorrentSource,
};
use core_engine::visual_nsfw::{
    ensure_visual_nsfw_assets_installed, inspect_visual_nsfw_status, is_scannable_image_path,
    is_visual_nsfw_filter_enabled, scan_image_file_if_ready, VisualNsfwStatus, VisualScanOutcome,
};
use core_engine::zip_preview::{
    download_remote_zip_entry_with_options, preview_remote_zip_with_options,
    sanitize_zip_entry_path, ZipPreviewEntry, ZipPreviewResult,
};
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_updater::UpdaterExt;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::sync::{mpsc, watch};
use win_dialogs::{
    get_autostart_enabled as read_autostart_enabled, list_drive_spaces, pick_folder_native,
    pick_torrent_file_native, set_autostart_enabled as write_autostart_enabled, DriveSpaceInfo,
};

const MAX_RECENT_IPC_EVENTS: usize = 20;
const MAIN_WINDOW_DESTROY_DELAY_SECS: u64 = 60;
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(200);
const AUTO_UPDATE_INTERVAL_SECS: u64 = 43_200;
const PROBE_CACHE_TTL: Duration = Duration::from_secs(300);
const MAX_PROBE_CACHE_ENTRIES: usize = 200;
const SCHEDULER_TICK_SECS: u64 = 15;
const APP_UPDATE_INITIAL_DELAY_SECS: u64 = 25;
const APP_UPDATE_CHECK_INTERVAL_SECS: u64 = 21_600;
const MAX_TORRENT_HTTP_BYTES: usize = 10 * 1024 * 1024;
const MAX_CONCURRENT_BLOB_TRANSFERS: usize = 4;
const PROXY_CONFIG_SETTING_KEY: &str = "proxy_config";
const ENABLE_HTTP2_SETTING_KEY: &str = "enable_http2";
const PROXY_TEST_ENDPOINTS: &[&str] = &[
    "https://www.msftconnecttest.com/connecttest.txt",
    "https://api.github.com/zen",
];
const MAX_BLOB_TRANSFER_BYTES: u64 = 256 * 1024 * 1024;
const BLOB_TRANSFER_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone)]
struct BlobTransferSession {
    part_path: PathBuf,
    final_dir: PathBuf,
    filename: String,
    mime_type: Option<String>,
    page_url: Option<String>,
    title: Option<String>,
    category_id: Option<String>,
    next_seq: u32,
    written_bytes: u64,
    updated_at: Instant,
}

#[derive(Debug)]
struct BlobChunkParams {
    transfer_id: String,
    seq: u32,
    is_last: bool,
    data_base64: String,
    filename: Option<String>,
    mime_type: Option<String>,
    page_url: Option<String>,
    title: Option<String>,
    category_hint: Option<String>,
}

#[derive(Debug)]
enum BlobChunkOutcome {
    Ack {
        transfer_id: String,
        seq: u32,
        received_bytes: u64,
    },
    Completed {
        download: Box<DownloadRecord>,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct AppInfo {
    pub name: String,
    pub full_name: String,
    pub version: String,
    pub pipe_name: String,
    pub is_portable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppUpdateProgressPayload {
    pub phase: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub message: Option<String>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peers_live: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upload_speed_bps: Option<f64>,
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
pub struct OpenPageLinksPayload {
    pub page_url: String,
    pub page_title: Option<String>,
    pub links: Vec<GrabbedLink>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AvScanUpdatedPayload {
    pub download_id: i64,
    pub status: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MediaToolProgressPayload {
    pub job_id: String,
    pub percent: f64,
    pub status: String,
    pub output_path: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShutdownCountdownPayload {
    pub seconds: u32,
    pub reason: String,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub torrent_info: Option<TorrentProbeInfo>,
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
    #[serde(default)]
    pub queue_id: Option<String>,
    #[serde(default)]
    pub max_connections_override: Option<i64>,
    #[serde(default)]
    pub post_action: Option<String>,
    #[serde(default)]
    pub torrent_selected_files: Option<Vec<usize>>,
    #[serde(default)]
    pub torrent_stop_seeding: Option<bool>,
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
    app_update_lock: Arc<tokio::sync::Mutex<()>>,
    tools_bootstrap: Arc<Mutex<ToolsBootstrapState>>,
    torrent_manager: Arc<TorrentManager>,
    probe_cache: Arc<Mutex<HashMap<String, (Instant, IpcResponse)>>>,
    pending_page_links: Mutex<Option<OpenPageLinksPayload>>,
    refresh_resume_ids: Arc<Mutex<HashSet<i64>>>,
    manual_stopped_queues: Arc<Mutex<HashSet<String>>>,
    next_media_job_id: AtomicU64,
    blob_transfers: Arc<Mutex<HashMap<String, BlobTransferSession>>>,
    clipboard_state: Arc<Mutex<ClipboardMonitorState>>,
}

#[tauri::command]
fn get_app_info(state: tauri::State<'_, AppState>) -> AppInfo {
    state.info.clone()
}

#[tauri::command]
fn get_active_download_count(state: tauri::State<'_, AppState>) -> usize {
    state.active_jobs.lock().map(|m| m.len()).unwrap_or(0)
}

fn clean_updater_no_release(err_text: &str) -> bool {
    let lower = err_text.to_ascii_lowercase();
    lower.contains("404")
        || lower.contains("not found")
        || lower.contains("could not find")
        || lower.contains("no release")
}

async fn run_app_update_check(app: &AppHandle, state: &AppState) -> AppUpdateCheckResult {
    let current = state.info.version.clone();
    let is_portable = state.info.is_portable;

    if is_portable {
        return match fetch_latest_manifest(DEFAULT_UPDATER_ENDPOINT).await {
            Ok(Some(manifest)) => evaluate_manifest_update(&current, &manifest, true),
            Ok(None) => AppUpdateCheckResult {
                status: AppUpdateStatus::NoReleaseYet,
                current_version: current,
                latest_version: None,
                notes: None,
                pub_date: None,
                is_portable: true,
                action: UpdateActionKind::None,
                release_url: GITHUB_RELEASES_LATEST_URL.to_string(),
                message: Some("No published GitHub Release found yet.".to_string()),
            },
            Err(err) => AppUpdateCheckResult {
                status: AppUpdateStatus::Error,
                current_version: current,
                latest_version: None,
                notes: None,
                pub_date: None,
                is_portable: true,
                action: UpdateActionKind::None,
                release_url: GITHUB_RELEASES_LATEST_URL.to_string(),
                message: Some(redact_log_line(&err)),
            },
        };
    }

    let updater = match app.updater() {
        Ok(u) => u,
        Err(err) => {
            return AppUpdateCheckResult {
                status: AppUpdateStatus::Error,
                current_version: current,
                latest_version: None,
                notes: None,
                pub_date: None,
                is_portable: false,
                action: UpdateActionKind::None,
                release_url: GITHUB_RELEASES_LATEST_URL.to_string(),
                message: Some(redact_log_line(&err.to_string())),
            };
        }
    };

    match updater.check().await {
        Ok(Some(update)) => AppUpdateCheckResult {
            status: AppUpdateStatus::Available,
            current_version: current,
            release_url: release_page_url_for_version(&update.version),
            latest_version: Some(update.version.clone()),
            notes: update.body.clone(),
            pub_date: update.date.map(|d| d.to_string()),
            is_portable: false,
            action: UpdateActionKind::InAppInstall,
            message: None,
        },
        Ok(None) => AppUpdateCheckResult {
            status: AppUpdateStatus::UpToDate,
            current_version: current,
            latest_version: None,
            notes: None,
            pub_date: None,
            is_portable: false,
            action: UpdateActionKind::None,
            release_url: GITHUB_RELEASES_LATEST_URL.to_string(),
            message: None,
        },
        Err(err) => {
            let msg = err.to_string();
            if clean_updater_no_release(&msg) {
                AppUpdateCheckResult {
                    status: AppUpdateStatus::NoReleaseYet,
                    current_version: current,
                    latest_version: None,
                    notes: None,
                    pub_date: None,
                    is_portable: false,
                    action: UpdateActionKind::None,
                    release_url: GITHUB_RELEASES_LATEST_URL.to_string(),
                    message: Some("No published GitHub Release found yet.".to_string()),
                }
            } else {
                AppUpdateCheckResult {
                    status: AppUpdateStatus::Error,
                    current_version: current,
                    latest_version: None,
                    notes: None,
                    pub_date: None,
                    is_portable: false,
                    action: UpdateActionKind::None,
                    release_url: GITHUB_RELEASES_LATEST_URL.to_string(),
                    message: Some(redact_log_line(&msg)),
                }
            }
        }
    }
}

#[tauri::command]
async fn check_app_update(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<AppUpdateCheckResult, String> {
    Ok(run_app_update_check(&app, state.inner()).await)
}

#[tauri::command]
async fn install_app_update(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    if state.info.is_portable {
        return Err(
            "Portable builds update via GitHub Releases download instead of the in-app installer."
                .to_string(),
        );
    }

    let _guard = state.app_update_lock.lock().await;
    let updater = app
        .updater()
        .map_err(|e| format!("Failed to initialize updater: {e}"))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("Failed to verify update: {e}"))?
    else {
        return Err("HMDM is already up to date.".to_string());
    };

    let _ = app.emit(
        "hmdm://app-update-progress",
        AppUpdateProgressPayload {
            phase: "downloading".to_string(),
            downloaded_bytes: 0,
            total_bytes: None,
            message: None,
        },
    );

    let downloaded = Arc::new(AtomicU64::new(0));
    let last_emitted = Arc::new(AtomicU64::new(0));
    let dl_app = app.clone();
    let dl_counter = Arc::clone(&downloaded);
    let emit_counter = Arc::clone(&last_emitted);

    // Download and verify Ed25519 signature BEFORE pausing any active downloads.
    let bytes = update
        .download(
            move |chunk_len, content_len| {
                let total_dl =
                    dl_counter.fetch_add(chunk_len as u64, Ordering::Relaxed) + (chunk_len as u64);
                let prev = emit_counter.load(Ordering::Relaxed);
                let hit_end = content_len.is_some_and(|t| total_dl >= t);
                if prev == 0 || hit_end || total_dl.saturating_sub(prev) >= 128 * 1024 {
                    emit_counter.store(total_dl, Ordering::Relaxed);
                    let _ = dl_app.emit(
                        "hmdm://app-update-progress",
                        AppUpdateProgressPayload {
                            phase: "downloading".to_string(),
                            downloaded_bytes: total_dl,
                            total_bytes: content_len,
                            message: None,
                        },
                    );
                }
            },
            || {},
        )
        .await
        .map_err(|e| format!("Update download or signature check failed: {e}"))?;

    // Pause active downloads cleanly and wait briefly for checkpoints to flush.
    let active_count = state.active_jobs.lock().map(|m| m.len()).unwrap_or(0);
    if active_count > 0 {
        let _ = app.emit(
            "hmdm://app-update-progress",
            AppUpdateProgressPayload {
                phase: "pausing_downloads".to_string(),
                downloaded_bytes: downloaded.load(Ordering::Relaxed),
                total_bytes: None,
                message: Some(format!(
                    "Pausing {active_count} active download(s) safely..."
                )),
            },
        );
        if let Ok(jobs) = state.active_jobs.lock() {
            for tx in jobs.values() {
                let _ = tx.send(true);
            }
        }
        let deadline = Instant::now() + Duration::from_secs(4);
        while Instant::now() < deadline {
            let remaining = state.active_jobs.lock().map(|m| m.len()).unwrap_or(0);
            if remaining == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    let _ = app.emit(
        "hmdm://app-update-progress",
        AppUpdateProgressPayload {
            phase: "installing".to_string(),
            downloaded_bytes: downloaded.load(Ordering::Relaxed),
            total_bytes: None,
            message: None,
        },
    );

    state.quitting.store(true, Ordering::SeqCst);
    update
        .install(bytes)
        .map_err(|e| format!("Failed to launch update installer: {e}"))?;
    app.restart();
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
    let mut settings = db.get_all_settings().map_err(|e| e.to_string())?;
    // Frontend reads proxy settings via `get_proxy_settings`; never dump DPAPI blob here.
    settings.remove(PROXY_CONFIG_SETTING_KEY);
    Ok(settings)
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ProxySettingsDto {
    mode: ProxyMode,
    scheme: ProxyScheme,
    host: String,
    port: u16,
    username: Option<String>,
    has_password: bool,
    no_proxy: Vec<String>,
    enable_http2: bool,
    safe_display_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct SaveProxySettingsInput {
    mode: ProxyMode,
    scheme: ProxyScheme,
    host: String,
    port: u16,
    username: Option<String>,
    password: Option<String>,
    #[serde(default)]
    clear_password: bool,
    #[serde(default)]
    no_proxy: Vec<String>,
    #[serde(default)]
    enable_http2: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ProxyTestResult {
    ok: bool,
    latency_ms: u64,
    message: String,
}

fn read_active_proxy_config(db: &Database) -> ProxyConfig {
    let Ok(Some(raw)) = db.get_setting_json(PROXY_CONFIG_SETTING_KEY) else {
        return ProxyConfig::default();
    };
    let Ok(stored) = serde_json::from_value::<StoredProxyConfig>(raw) else {
        return ProxyConfig::default();
    };
    decrypt_from_storage(&stored).unwrap_or_default()
}

fn is_http2_enabled(db: &Database) -> bool {
    matches!(
        db.get_setting_json(ENABLE_HTTP2_SETTING_KEY),
        Ok(Some(serde_json::Value::Bool(true)))
    )
}

fn read_active_http_client_options(db: &Database) -> HttpClientOptions {
    HttpClientOptions {
        proxy: Some(read_active_proxy_config(db)),
        enable_http2: is_http2_enabled(db),
        ..HttpClientOptions::default()
    }
}

fn read_active_http_client_options_with_timeout(
    db: &Database,
    connect_timeout: Duration,
) -> HttpClientOptions {
    HttpClientOptions {
        connect_timeout,
        proxy: Some(read_active_proxy_config(db)),
        enable_http2: is_http2_enabled(db),
    }
}

fn resolve_proxy_config_from_input(db: &Database, input: &SaveProxySettingsInput) -> ProxyConfig {
    let existing = read_active_proxy_config(db);
    let username = input
        .username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let password = if input.clear_password {
        None
    } else if let Some(raw_pw) = input.password.as_deref().filter(|p| !p.is_empty()) {
        Some(raw_pw.to_string())
    } else if username.is_some() {
        existing.password
    } else {
        None
    };
    let no_proxy = input
        .no_proxy
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    ProxyConfig {
        mode: input.mode,
        scheme: input.scheme,
        host: input.host.trim().to_string(),
        port: input.port,
        username,
        password,
        no_proxy,
    }
}

fn build_proxy_settings_dto(db: &Database) -> ProxySettingsDto {
    let cfg = read_active_proxy_config(db);
    let enable_http2 = is_http2_enabled(db);
    let has_password = cfg.password.as_deref().is_some_and(|p| !p.is_empty());
    let safe_display_url = to_safe_display_url(&cfg).ok().flatten();
    ProxySettingsDto {
        mode: cfg.mode,
        scheme: cfg.scheme,
        host: cfg.host,
        port: cfg.port,
        username: cfg.username,
        has_password,
        no_proxy: cfg.no_proxy,
        enable_http2,
        safe_display_url,
    }
}

fn save_proxy_settings_in_db(
    db: &Database,
    torrent_manager: &TorrentManager,
    input: SaveProxySettingsInput,
) -> Result<ProxySettingsDto, String> {
    let resolved = resolve_proxy_config_from_input(db, &input);
    validate_proxy_config(&resolved)
        .map_err(|e| redact_proxy_secrets(&e.to_string(), Some(&resolved)))?;
    let stored = encrypt_for_storage(&resolved)
        .map_err(|e| redact_proxy_secrets(&e.to_string(), Some(&resolved)))?;
    let stored_json = serde_json::to_value(&stored)
        .map_err(|e| redact_proxy_secrets(&e.to_string(), Some(&resolved)))?;
    db.set_setting_json(PROXY_CONFIG_SETTING_KEY, &stored_json)
        .map_err(|e| e.to_string())?;
    db.set_setting_json(
        ENABLE_HTTP2_SETTING_KEY,
        &serde_json::json!(input.enable_http2),
    )
    .map_err(|e| e.to_string())?;

    let rqbit_proxy = librqbit_proxy_url(&resolved)
        .map_err(|e| redact_proxy_secrets(&e.to_string(), Some(&resolved)))?;
    torrent_manager.set_proxy_url(rqbit_proxy);

    Ok(build_proxy_settings_dto(db))
}

async fn test_proxy_connection_with_endpoints(
    cfg: &ProxyConfig,
    enable_http2: bool,
    endpoints: &[&str],
) -> ProxyTestResult {
    if let Err(err) = validate_proxy_config(cfg) {
        return ProxyTestResult {
            ok: false,
            latency_ms: 0,
            message: redact_proxy_secrets(&err.to_string(), Some(cfg)),
        };
    }

    let client = match build_platform_http_client_with_options(&HttpClientOptions {
        connect_timeout: Duration::from_secs(10),
        proxy: Some(cfg.clone()),
        enable_http2,
    }) {
        Ok(c) => c,
        Err(err) => {
            return ProxyTestResult {
                ok: false,
                latency_ms: 0,
                message: redact_proxy_secrets(&err.to_string(), Some(cfg)),
            };
        }
    };

    let started = Instant::now();
    let mut last_error = "No connectivity probe endpoints configured".to_string();

    for &endpoint in endpoints {
        let head_res = client
            .head(endpoint)
            .timeout(Duration::from_secs(10))
            .send()
            .await;

        let final_res = match head_res {
            Ok(resp) if resp.status().is_success() || resp.status().is_redirection() => Ok(resp),
            Ok(resp) if matches!(resp.status().as_u16(), 405 | 501) => {
                client
                    .get(endpoint)
                    .timeout(Duration::from_secs(10))
                    .send()
                    .await
            }
            Ok(resp) => Ok(resp),
            Err(head_err) => {
                // Retry once with GET in case proxy or origin rejects HEAD.
                match client
                    .get(endpoint)
                    .timeout(Duration::from_secs(10))
                    .send()
                    .await
                {
                    Ok(resp) => Ok(resp),
                    Err(_) => Err(head_err),
                }
            }
        };

        match final_res {
            Ok(resp) if resp.status().is_success() || resp.status().is_redirection() => {
                let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                return ProxyTestResult {
                    ok: true,
                    latency_ms,
                    message: format!("Connected (HTTP {})", resp.status().as_u16()),
                };
            }
            Ok(resp) => {
                last_error = format!("HTTP {}", resp.status().as_u16());
            }
            Err(err) => {
                last_error = redact_proxy_secrets(&err.to_string(), Some(cfg));
            }
        }
    }

    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    ProxyTestResult {
        ok: false,
        latency_ms,
        message: redact_proxy_secrets(&last_error, Some(cfg)),
    }
}

#[tauri::command]
fn get_proxy_settings(state: tauri::State<'_, AppState>) -> Result<ProxySettingsDto, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    Ok(build_proxy_settings_dto(&db))
}

#[tauri::command]
fn save_proxy_settings(
    state: tauri::State<'_, AppState>,
    input: SaveProxySettingsInput,
) -> Result<ProxySettingsDto, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    save_proxy_settings_in_db(&db, &state.torrent_manager, input)
}

#[tauri::command]
async fn test_proxy_connection(
    state: tauri::State<'_, AppState>,
    input: SaveProxySettingsInput,
) -> Result<ProxyTestResult, String> {
    let resolved = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        resolve_proxy_config_from_input(&db, &input)
    };
    Ok(
        test_proxy_connection_with_endpoints(&resolved, input.enable_http2, PROXY_TEST_ENDPOINTS)
            .await,
    )
}

const CLIPBOARD_MONITOR_CONFIG_KEY: &str = "clipboard_monitor_config";
const CLIPBOARD_POLL_INTERVAL_MS: u64 = 800;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct ClipboardDetectedPayload {
    url: String,
    kind: ClipboardCandidateKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct SiteRuleDto {
    id: i64,
    host_pattern: String,
    enabled: bool,
    max_connections: Option<u32>,
    speed_limit_bps: Option<u64>,
    save_dir: Option<String>,
    has_custom_headers: bool,
    custom_header_keys: Vec<String>,
    disable_floating_button: bool,
    bypass_interception: bool,
    notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct UpsertSiteRuleInput {
    #[serde(default)]
    id: Option<i64>,
    host_pattern: String,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    max_connections: Option<u32>,
    #[serde(default)]
    speed_limit_bps: Option<u64>,
    #[serde(default)]
    save_dir: Option<String>,
    #[serde(default)]
    custom_headers_json: Option<String>,
    #[serde(default)]
    clear_custom_headers: bool,
    #[serde(default)]
    disable_floating_button: bool,
    #[serde(default)]
    bypass_interception: bool,
    #[serde(default)]
    notes: Option<String>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn read_clipboard_monitor_config(db: &Database) -> ClipboardMonitorConfig {
    let Ok(Some(val)) = db.get_setting_json(CLIPBOARD_MONITOR_CONFIG_KEY) else {
        return ClipboardMonitorConfig::default();
    };
    serde_json::from_value::<ClipboardMonitorConfig>(val).unwrap_or_default()
}

fn normalize_clipboard_monitor_config(cfg: &ClipboardMonitorConfig) -> ClipboardMonitorConfig {
    let mut ignored = Vec::new();
    for raw in &cfg.ignored_domains {
        let trimmed = raw.trim().to_ascii_lowercase();
        if !trimmed.is_empty() && !ignored.contains(&trimmed) {
            ignored.push(trimmed);
        }
    }
    ClipboardMonitorConfig {
        enabled: cfg.enabled,
        capture_direct_files: cfg.capture_direct_files,
        capture_media_urls: cfg.capture_media_urls,
        capture_magnets: cfg.capture_magnets,
        ignored_domains: ignored,
        dedupe_ttl_secs: cfg.dedupe_ttl_secs.min(86_400),
    }
}

fn save_clipboard_monitor_config_in_db(
    db: &Database,
    cfg: &ClipboardMonitorConfig,
) -> Result<ClipboardMonitorConfig, String> {
    let normalized = normalize_clipboard_monitor_config(cfg);
    let val = serde_json::to_value(&normalized).map_err(|e| e.to_string())?;
    db.set_setting_json(CLIPBOARD_MONITOR_CONFIG_KEY, &val)
        .map_err(|e| e.to_string())?;
    Ok(normalized)
}

fn evaluate_clipboard_candidates_for_dispatch(
    db: &Database,
    state: &mut ClipboardMonitorState,
    text: &str,
    now_secs: u64,
    cfg: &ClipboardMonitorConfig,
) -> Vec<ClipboardDetectedPayload> {
    if !cfg.enabled {
        return Vec::new();
    }
    let candidates = state.evaluate_text(text, now_secs, cfg);
    let mut out = Vec::new();
    for cand in candidates {
        // Always-On Content Safety Shield before prompting clipboard URLs.
        if enforce_content_safety(&cand.url, None, None, None).is_err() {
            continue;
        }
        // Respect per-site rule bypass_interception.
        if let Ok(Some(rule)) = db.match_site_rule_for_url(&cand.url) {
            if rule.bypass_interception {
                continue;
            }
        }
        out.push(ClipboardDetectedPayload {
            url: cand.url,
            kind: cand.kind,
        });
    }
    out
}

fn parse_custom_headers_map(json_opt: Option<&str>) -> BTreeMap<String, String> {
    let Some(raw) = json_opt.map(str::trim).filter(|s| !s.is_empty()) else {
        return BTreeMap::new();
    };
    serde_json::from_str::<BTreeMap<String, String>>(raw).unwrap_or_default()
}

fn site_rule_to_dto(rule: &SiteRule) -> SiteRuleDto {
    let parsed_headers = parse_custom_headers_map(rule.custom_headers_json.as_deref());
    let custom_header_keys: Vec<String> = parsed_headers.keys().cloned().collect();
    let has_custom_headers = !custom_header_keys.is_empty();
    SiteRuleDto {
        id: rule.id,
        host_pattern: rule.host_pattern.clone(),
        enabled: rule.enabled,
        max_connections: rule.max_connections,
        speed_limit_bps: rule.speed_limit_bps,
        save_dir: rule.save_dir.clone(),
        has_custom_headers,
        custom_header_keys,
        disable_floating_button: rule.disable_floating_button,
        bypass_interception: rule.bypass_interception,
        notes: rule.notes.clone(),
    }
}

fn list_site_rules_in_db(db: &Database) -> Result<Vec<SiteRuleDto>, String> {
    let rules = db
        .list_site_rules()
        .map_err(|e| format!("Failed to load site rules: {e}"))?;
    Ok(rules.iter().map(site_rule_to_dto).collect())
}

fn upsert_site_rule_in_db(
    db: &Database,
    input: UpsertSiteRuleInput,
) -> Result<SiteRuleDto, String> {
    let existing_rules = db
        .list_site_rules()
        .map_err(|e| format!("Failed to read existing site rules: {e}"))?;
    let normalized_host = normalize_host_pattern(&input.host_pattern).map_err(|e| e.to_string())?;

    let existing_by_id = input
        .id
        .and_then(|id| existing_rules.iter().find(|r| r.id == id));
    let existing_by_host = existing_rules
        .iter()
        .find(|r| r.host_pattern == normalized_host);

    let effective_headers_json = if input.clear_custom_headers {
        None
    } else if let Some(raw) = input
        .custom_headers_json
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw.to_string())
    } else {
        existing_by_id
            .or(existing_by_host)
            .and_then(|r| r.custom_headers_json.clone())
    };

    let candidate = NewSiteRule {
        host_pattern: normalized_host,
        enabled: input.enabled,
        max_connections: input.max_connections,
        speed_limit_bps: input.speed_limit_bps.filter(|&v| v > 0),
        save_dir: input.save_dir,
        custom_headers_json: effective_headers_json,
        disable_floating_button: input.disable_floating_button,
        bypass_interception: input.bypass_interception,
        notes: input.notes,
    };

    let validated = validate_site_rule(&candidate).map_err(|e| e.to_string())?;
    let new_id = db
        .upsert_site_rule(&validated)
        .map_err(|e| format!("Failed to save site rule: {e}"))?;

    // If editing an existing rule and its host_pattern changed to a new row, delete the old row.
    if let Some(old_id) = input.id {
        if old_id != new_id {
            let _ = db.delete_site_rule(old_id);
        }
    }

    let refreshed = db
        .list_site_rules()
        .map_err(|e| format!("Failed to reload site rules: {e}"))?;
    refreshed
        .iter()
        .find(|r| r.id == new_id)
        .map(site_rule_to_dto)
        .ok_or_else(|| "Saved site rule could not be reloaded".to_string())
}

fn delete_site_rule_in_db(db: &Database, id: i64) -> Result<bool, String> {
    db.delete_site_rule(id)
        .map_err(|e| format!("Failed to delete site rule: {e}"))
}

fn list_ipc_browser_site_rules(db: &Database) -> Vec<IpcBrowserSiteRule> {
    db.list_site_rules()
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r.enabled)
        .map(|r| IpcBrowserSiteRule {
            host_pattern: r.host_pattern,
            disable_floating_button: r.disable_floating_button,
            bypass_interception: r.bypass_interception,
        })
        .collect()
}

fn match_site_rule_for_download(
    db: &Database,
    url: &str,
    page_url: Option<&str>,
) -> Option<SiteRule> {
    db.match_site_rule_for_url(url).ok().flatten().or_else(|| {
        page_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|p| db.match_site_rule_for_url(p).ok().flatten())
    })
}

fn merge_site_rule_headers(
    headers: &mut BTreeMap<String, String>,
    rule: &SiteRule,
    target_url: &str,
) {
    let custom = parse_custom_headers_map(rule.custom_headers_json.as_deref());
    for (k, v) in custom {
        let existing_key = headers
            .keys()
            .find(|ek| ek.eq_ignore_ascii_case(&k))
            .cloned();
        if let Some(ek) = existing_key {
            headers.remove(&ek);
        }
        headers.insert(k, v);
    }
    if is_account_lock_site(target_url) {
        headers.retain(|k, _| {
            matches!(
                k.trim().to_ascii_lowercase().as_str(),
                "user-agent" | "referer" | "accept-language"
            )
        });
    }
}

fn resolve_http_job_site_overrides(
    default_conns: usize,
    global_speed_limit_bps: Option<u64>,
    rec_max_conn_override: Option<i64>,
    site_rule: Option<&SiteRule>,
    target_url: &str,
    headers: &mut BTreeMap<String, String>,
) -> (usize, Option<u64>) {
    let max_connections = if let Some(job_conns) = rec_max_conn_override {
        job_conns.clamp(1, 32) as usize
    } else if let Some(rule_conns) = site_rule.and_then(|r| r.max_connections) {
        rule_conns.clamp(1, 32) as usize
    } else {
        default_conns
    };

    let speed_limit_bps = site_rule
        .and_then(|r| r.speed_limit_bps)
        .filter(|&v| v > 0)
        .or(global_speed_limit_bps);

    if let Some(rule) = site_rule {
        merge_site_rule_headers(headers, rule, target_url);
    } else if is_account_lock_site(target_url) {
        headers.retain(|k, _| {
            matches!(
                k.trim().to_ascii_lowercase().as_str(),
                "user-agent" | "referer" | "accept-language"
            )
        });
    }

    (max_connections, speed_limit_bps)
}

#[tauri::command]
fn get_clipboard_monitor_config(
    state: tauri::State<'_, AppState>,
) -> Result<ClipboardMonitorConfig, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    Ok(read_clipboard_monitor_config(&db))
}

#[tauri::command]
fn save_clipboard_monitor_config(
    state: tauri::State<'_, AppState>,
    config: ClipboardMonitorConfig,
) -> Result<ClipboardMonitorConfig, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    save_clipboard_monitor_config_in_db(&db, &config)
}

#[tauri::command]
fn mark_internal_clipboard_copy(
    state: tauri::State<'_, AppState>,
    url: String,
) -> Result<(), String> {
    let mut guard = state.clipboard_state.lock().map_err(|e| e.to_string())?;
    guard.mark_internal_copy(&url, now_unix_secs());
    Ok(())
}

#[tauri::command]
fn list_site_rules(state: tauri::State<'_, AppState>) -> Result<Vec<SiteRuleDto>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    list_site_rules_in_db(&db)
}

#[tauri::command]
fn upsert_site_rule(
    state: tauri::State<'_, AppState>,
    input: UpsertSiteRuleInput,
) -> Result<SiteRuleDto, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    upsert_site_rule_in_db(&db, input)
}

#[tauri::command]
fn delete_site_rule(state: tauri::State<'_, AppState>, id: i64) -> Result<bool, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    delete_site_rule_in_db(&db, id)
}

#[tauri::command]
async fn list_downloads(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<DownloadWithSegments>, String> {
    let db_arc = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        let db = db_arc.lock().map_err(|e| e.to_string())?;
        db.list_downloads_light().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("list_downloads task failed: {e}"))?
}

#[tauri::command]
async fn get_download_segments(
    state: tauri::State<'_, AppState>,
    id: i64,
) -> Result<Vec<SegmentRecord>, String> {
    let db_arc = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        let db = db_arc.lock().map_err(|e| e.to_string())?;
        db.list_segments(id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("get_download_segments task failed: {e}"))?
}

#[tauri::command]
async fn clear_stale_queued_downloads(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<usize, String> {
    let db_arc = Arc::clone(&state.db);
    let removed = tokio::task::spawn_blocking(move || {
        let db = db_arc.lock().map_err(|e| e.to_string())?;
        db.delete_stale_queued_downloads()
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("clear_stale_queued_downloads task failed: {e}"))??;
    let _ = app.emit("hmdm://downloads-changed", 0i64);
    Ok(removed)
}

fn default_download_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Downloads").join("HMDM"))
        .unwrap_or_else(std::env::temp_dir)
}

fn category_subfolder_name(category_id: &str) -> Option<&'static str> {
    match category_id.trim().to_ascii_lowercase().as_str() {
        "video" => Some("Video"),
        "images" => Some("Images"),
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
        // 0 means Auto Smart Dynamic (scales automatically up to 32 with time-bounded leases).
        Ok(Some(serde_json::Value::Number(n))) => match n.as_u64() {
            Some(0) | None => 32,
            Some(v) => v.clamp(1, 32) as usize,
        },
        Ok(Some(serde_json::Value::String(s))) if s.eq_ignore_ascii_case("auto") => 32,
        _ => 32,
    };
    let speed_limit_bps = match db.get_setting_json("speed_limit_bps") {
        Ok(Some(serde_json::Value::Number(n))) => n.as_u64().filter(|&v| v > 0),
        _ => None,
    };
    (max_connections, speed_limit_bps)
}

fn emit_download_upserted(app: &AppHandle, db_arc: &Arc<Mutex<Database>>, download_id: i64) {
    let row_opt = db_arc.lock().ok().and_then(|db| {
        let download = db.get_download(download_id).ok().flatten()?;
        let segments = db.list_segments(download_id).unwrap_or_default();
        Some(DownloadWithSegments { download, segments })
    });
    if let Some(row) = row_opt {
        let _ = app.emit("hmdm://download-upserted", &row);
    }
}

fn is_auto_update_tools_enabled(db: &Database) -> bool {
    !matches!(
        db.get_setting_json("auto_update_tools"),
        Ok(Some(serde_json::Value::Bool(false)))
    )
}

fn read_debrid_timeout_secs(db: &Database) -> u64 {
    let primary = match db.get_setting_json("debrid_slow_timeout_secs") {
        Ok(Some(serde_json::Value::Number(n))) => n.as_u64(),
        _ => None,
    };
    let legacy = match db.get_setting_json("debrid_timeout_secs") {
        Ok(Some(serde_json::Value::Number(n))) => n.as_u64(),
        _ => None,
    };
    let chosen = match (primary, legacy) {
        (Some(120), Some(alt)) if alt != 120 => alt,
        (Some(p), _) => p,
        (None, Some(alt)) => alt,
        (None, None) => 120,
    };
    chosen.clamp(15, 600)
}

fn read_max_concurrent_downloads(db: &Database) -> usize {
    match db.get_setting_json("max_concurrent_downloads") {
        Ok(Some(serde_json::Value::Number(n))) => n.as_u64().unwrap_or(3).clamp(1, 20) as usize,
        _ => 3,
    }
}

fn is_av_scan_enabled(db: &Database) -> bool {
    !matches!(
        db.get_setting_json("av_scan_enabled"),
        Ok(Some(serde_json::Value::Bool(false)))
    )
}

fn is_torrent_stop_seeding_default(db: &Database) -> bool {
    !matches!(
        db.get_setting_json("torrent_stop_seeding_default"),
        Ok(Some(serde_json::Value::Bool(false)))
    )
}

fn normalize_db_category_id(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim().to_ascii_lowercase();
    match trimmed.as_str() {
        "video" | "images" | "compressed" | "documents" | "music" | "programs" => Some(trimmed),
        _ => None,
    }
}

fn resolve_existing_queue_id(db: &Database, raw: Option<&str>) -> String {
    let candidate = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("main");
    if candidate == "main" {
        return "main".to_string();
    }
    if let Ok(queues) = db.list_queues() {
        if queues.iter().any(|q| q.id == candidate) {
            return candidate.to_string();
        }
    }
    "main".to_string()
}

fn is_valid_local_torrent_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.chars().any(char::is_control)
        || !trimmed.to_ascii_lowercase().ends_with(".torrent")
    {
        return None;
    }
    let path = PathBuf::from(trimmed);
    if path.is_file() {
        Some(path)
    } else {
        None
    }
}

fn decode_percent_value(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn extract_magnet_display_name(magnet: &str) -> Option<String> {
    let query = magnet.split_once('?')?.1;
    for pair in query.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        if k.eq_ignore_ascii_case("dn") && !v.trim().is_empty() {
            let decoded = decode_percent_value(v);
            let trimmed = decoded.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

async fn resolve_torrent_source(
    raw: &str,
    client_opts: &HttpClientOptions,
) -> Result<TorrentSource, String> {
    let trimmed = raw.trim();
    if trimmed.len() >= 8 && trimmed[..8].eq_ignore_ascii_case("magnet:?") {
        return Ok(TorrentSource::Magnet(trimmed.to_string()));
    }
    if let Ok(parsed) = validate_download_url(trimmed) {
        let client = build_platform_http_client_with_options(client_opts)
            .map_err(|e| redact_proxy_secrets(&e.to_string(), client_opts.proxy.as_ref()))?;
        let resp = client
            .get(parsed)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| {
                redact_proxy_secrets(
                    &format!("Failed to fetch .torrent URL: {e}"),
                    client_opts.proxy.as_ref(),
                )
            })?;
        if !resp.status().is_success() {
            return Err(format!(
                "Failed to fetch .torrent URL: HTTP {}",
                resp.status()
            ));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Failed to read .torrent response body: {e}"))?;
        if bytes.is_empty() {
            return Err("Downloaded .torrent file is empty".to_string());
        }
        if bytes.len() > MAX_TORRENT_HTTP_BYTES {
            return Err("Downloaded .torrent file exceeds 10 MB limit".to_string());
        }
        return Ok(TorrentSource::FileBytes(bytes.to_vec()));
    }
    let path = PathBuf::from(trimmed);
    if path.is_file() {
        return Ok(TorrentSource::FilePath(path));
    }
    Err(format!("Invalid or missing torrent source: {trimmed}"))
}

fn convert_ipc_page_links(links: Vec<IpcPageLink>) -> Vec<GrabbedLink> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(links.len());
    for link in links {
        let Ok(parsed) = validate_download_url(link.url.trim()) else {
            continue;
        };
        let url_str = parsed.as_str().to_string();
        if !seen.insert(url_str.clone()) {
            continue;
        }
        let fallback_name = parsed
            .path_segments()
            .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
            .map(decode_percent_value)
            .unwrap_or_default();
        let filename = link
            .filename
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or(fallback_name);
        let extension = link
            .ext
            .as_deref()
            .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|e| {
                !e.is_empty() && e.len() <= 16 && e.bytes().all(|b| b.is_ascii_alphanumeric())
            })
            .or_else(|| {
                filename
                    .rfind('.')
                    .filter(|&dot| dot > 0 && dot + 1 < filename.len())
                    .map(|dot| &filename[dot + 1..])
                    .filter(|e| e.len() <= 16 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
                    .map(str::to_ascii_lowercase)
            })
            .unwrap_or_default();
        let category = classify_link_category(&extension).to_string();
        let link_text = link.text.unwrap_or_default();
        let source_tag = link
            .tag
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("a")
            .to_string();
        out.push(GrabbedLink {
            url: url_str,
            filename,
            extension,
            link_text,
            category,
            source_tag,
            size_bytes: None,
        });
    }
    out
}

fn normalize_smart_probe_wildcard(pattern: &str) -> Result<String, String> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return Err("Pattern URL is empty".to_string());
    }
    if trimmed.contains('*') {
        if trimmed.matches('*').count() != 1 {
            return Err("Wildcard URL must contain exactly one '*'".to_string());
        }
        return Ok(trimmed.to_string());
    }
    // Replace a path bracket expression (e.g. `[01-10]`) with `*` while preserving IPv6 hosts.
    let authority_end = trimmed
        .find("://")
        .map(|idx| {
            let rest = &trimmed[idx + 3..];
            rest.find('/').map(|s| idx + 3 + s).unwrap_or(trimmed.len())
        })
        .unwrap_or(0);
    if authority_end < trimmed.len() {
        if let Some(rel_open) = trimmed[authority_end..].find('[') {
            let open_idx = authority_end + rel_open;
            if let Some(rel_close) = trimmed[open_idx + 1..].find(']') {
                let close_idx = open_idx + 1 + rel_close;
                return Ok(format!(
                    "{}*{}",
                    &trimmed[..open_idx],
                    &trimmed[close_idx + 1..]
                ));
            }
        }
    }
    if let Some(seq) = detect_numeric_sequence(trimmed) {
        return Ok(format!("{}*{}", seq.prefix, seq.suffix));
    }
    Err("Could not detect a sequence placeholder. Use '*' or a numbered URL.".to_string())
}

fn parse_media_tool_spec(
    mode: &str,
    preset: &str,
    input: &Path,
) -> Result<(Vec<String>, PathBuf), String> {
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("media");
    let norm_mode = mode.trim().to_ascii_lowercase();
    let norm_preset = preset.trim().to_ascii_lowercase();

    match norm_mode.as_str() {
        "convert" => {
            let conv = match norm_preset.as_str() {
                "mp4_h264" | "mp4_h264_aac" => ConvertPreset::Mp4H264Aac,
                "mkv_copy" => ConvertPreset::MkvCopy,
                "mp3_192k" => ConvertPreset::Mp3_192k,
                "m4a_aac" => ConvertPreset::M4aAac,
                other => return Err(format!("Unsupported convert preset: {other}")),
            };
            let raw_name = format!("{stem}_converted.{}", conv.output_extension());
            let safe = build_safe_output_path(parent, &raw_name).map_err(|e| e.to_string())?;
            let output = resolve_unique_final_path(&safe);
            let args = build_convert_args(input, &output, conv);
            Ok((args, output))
        }
        "compress" => {
            let comp = match norm_preset.as_str() {
                "crf23_light" | "light_crf23" => CompressPreset::LightCrf23,
                "crf28_balanced" | "balanced_crf28" => CompressPreset::BalancedCrf28,
                "whatsapp_720p" | "whats_app720p_crf30" | "whatsapp_720p_crf30" => {
                    CompressPreset::WhatsApp720pCrf30
                }
                other => return Err(format!("Unsupported compress preset: {other}")),
            };
            let raw_name = format!("{stem}_compressed.mp4");
            let safe = build_safe_output_path(parent, &raw_name).map_err(|e| e.to_string())?;
            let output = resolve_unique_final_path(&safe);
            let args = build_compress_args(input, &output, comp);
            Ok((args, output))
        }
        other => Err(format!("Unsupported media tool mode: {other}")),
    }
}

#[tauri::command]
async fn pick_download_folder(initial_dir: Option<String>) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || {
        let init = initial_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let picked = pick_folder_native(init.as_deref(), "HMDM — Select Download Folder")?;
        Ok(picked.map(|p| p.display().to_string()))
    })
    .await
    .map_err(|e| format!("Folder picker task failed: {e}"))?
}

#[tauri::command]
async fn get_drive_spaces() -> Result<Vec<DriveSpaceInfo>, String> {
    tokio::task::spawn_blocking(list_drive_spaces)
        .await
        .map_err(|e| format!("Drive scan task failed: {e}"))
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
async fn open_default_download_folder(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let dir = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        resolve_effective_download_dir(&db, None)
    };
    tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        toast::open_folder_in_explorer(&dir)
    })
    .await
    .map_err(|e| format!("Open folder task failed: {e}"))?
}

#[tauri::command]
async fn get_autostart_enabled() -> Result<bool, String> {
    tokio::task::spawn_blocking(read_autostart_enabled)
        .await
        .map_err(|e| format!("Autostart read task failed: {e}"))
}

#[tauri::command]
async fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        write_autostart_enabled(enabled, &exe)
    })
    .await
    .map_err(|e| format!("Autostart write task failed: {e}"))?
}

#[tauri::command]
fn take_pending_dialog(state: tauri::State<'_, AppState>) -> Option<OpenDownloadDialogPayload> {
    state.pending_dialog.lock().ok().and_then(|mut g| g.take())
}

fn infer_category_id(filename: &str) -> Option<String> {
    let ext = filename.rsplit('.').next()?.to_ascii_lowercase();
    if ["mp4", "mkv", "webm", "avi", "mov", "m4v", "flv", "ts"].contains(&ext.as_str()) {
        Some("video".to_string())
    } else if [
        "jpg", "jpeg", "png", "webp", "gif", "avif", "bmp", "svg", "heic",
    ]
    .contains(&ext.as_str())
    {
        Some("images".to_string())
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

fn extension_for_blob_mime(mime_type: Option<&str>, category_id: Option<&str>) -> &'static str {
    let base = mime_type
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match base.as_str() {
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        "video/x-matroska" => "mkv",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/avif" => "avif",
        "image/bmp" => "bmp",
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/mp4" | "audio/x-m4a" => "m4a",
        "audio/ogg" | "audio/opus" => "opus",
        _ if category_id == Some("images") => "jpg",
        _ => "mp4",
    }
}

fn is_valid_transfer_id(raw: &str) -> bool {
    let len = raw.len();
    (1..=64).contains(&len)
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn derive_meta_media_filename(
    url: &str,
    page_url: Option<&str>,
    explicit_filename: Option<String>,
) -> Option<String> {
    if explicit_filename
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        return explicit_filename;
    }
    let parsed_media = validate_download_url(url).ok()?;
    let host = parsed_media.host_str()?.to_ascii_lowercase();
    let is_meta_cdn = host == "fbcdn.net"
        || host.ends_with(".fbcdn.net")
        || host == "cdninstagram.com"
        || host.ends_with(".cdninstagram.com");
    if !is_meta_cdn {
        return None;
    }
    let seg = parsed_media
        .path_segments()
        .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
        .unwrap_or("");
    if !(seg.starts_with("AQ") && seg.len() >= 28) {
        return None;
    }
    let ext = seg
        .rsplit('.')
        .next()
        .filter(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "mp4" | "jpg" | "jpeg" | "webp" | "png"
            )
        })
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| "mp4".to_string());
    let parsed_page = page_url.and_then(|u| validate_download_url(u).ok())?;
    let p_host = parsed_page.host_str()?.to_ascii_lowercase();
    if !(p_host == "instagram.com"
        || p_host.ends_with(".instagram.com")
        || p_host == "instagr.am"
        || p_host.ends_with(".instagr.am"))
    {
        return None;
    }
    let parts: Vec<&str> = parsed_page
        .path_segments()
        .map(|it| it.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stem = match parts.as_slice() {
        ["stories", user, id, ..] => format!("instagram_{user}_{id}"),
        ["stories", user, ..] => format!("instagram_{user}_{ts}"),
        ["reel" | "reels", id, ..] => format!("instagram_reel_{id}"),
        ["p", id, ..] => format!("instagram_post_{id}"),
        _ => format!("instagram_{ts}"),
    };
    Some(sanitize_filename(&format!("{stem}.{ext}")))
}

fn process_blob_chunk(
    db_arc: &Arc<Mutex<Database>>,
    transfers_arc: &Arc<Mutex<HashMap<String, BlobTransferSession>>>,
    base_dir_override: Option<&Path>,
    params: BlobChunkParams,
) -> Result<BlobChunkOutcome, String> {
    use std::io::Write;

    if !is_valid_transfer_id(&params.transfer_id) {
        return Err("Invalid blob transfer_id".to_string());
    }
    let bytes = decode_base64(&params.data_base64).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BLOB_TRANSFER_BYTES {
        return Err("Blob chunk exceeds maximum allowed transfer size".to_string());
    }

    let mut sessions = transfers_arc
        .lock()
        .map_err(|_| "Blob transfer lock poisoned".to_string())?;
    // Prune stale abandoned transfers and remove orphan temp files.
    let stale_keys: Vec<String> = sessions
        .iter()
        .filter(|(_, s)| s.updated_at.elapsed() > BLOB_TRANSFER_TTL)
        .map(|(k, _)| k.clone())
        .collect();
    for k in stale_keys {
        if let Some(old) = sessions.remove(&k) {
            let _ = std::fs::remove_file(old.part_path);
        }
    }

    if params.seq == 0 {
        if sessions.contains_key(&params.transfer_id) {
            return Err("Duplicate transfer_id for seq 0".to_string());
        }
        if sessions.len() >= MAX_CONCURRENT_BLOB_TRANSFERS {
            return Err("Too many concurrent blob transfers".to_string());
        }
        let hinted_cat = normalize_db_category_id(params.category_hint.as_deref());
        let raw_name = params
            .filename
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| {
                let ext =
                    extension_for_blob_mime(params.mime_type.as_deref(), hinted_cat.as_deref());
                format!("media_{}.{}", params.transfer_id, ext)
            });
        let sanitized = sanitize_filename(&raw_name);
        let category_id = hinted_cat.or_else(|| infer_category_id(&sanitized));
        let final_dir = match base_dir_override {
            Some(dir) => dir.to_path_buf(),
            None => {
                let db = db_arc.lock().map_err(|e| e.to_string())?;
                resolve_effective_download_dir(&db, category_id.as_deref())
            }
        };
        std::fs::create_dir_all(&final_dir).map_err(|e| e.to_string())?;
        let temp_name = sanitize_filename(&format!("blob_{}.bin", params.transfer_id));
        let temp_target =
            build_safe_output_path(&final_dir, &temp_name).map_err(|e| e.to_string())?;
        let part_path = part_path_for(&temp_target).map_err(|e| e.to_string())?;

        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&part_path)
            .map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| {
            let _ = std::fs::remove_file(&part_path);
            e.to_string()
        })?;
        file.flush().map_err(|e| {
            let _ = std::fs::remove_file(&part_path);
            e.to_string()
        })?;
        if params.is_last {
            let _ = file.sync_data();
        }

        sessions.insert(
            params.transfer_id.clone(),
            BlobTransferSession {
                part_path,
                final_dir,
                filename: sanitized,
                mime_type: params.mime_type,
                page_url: params.page_url,
                title: params.title,
                category_id,
                next_seq: 1,
                written_bytes: bytes.len() as u64,
                updated_at: Instant::now(),
            },
        );
    } else {
        let Some(session) = sessions.get_mut(&params.transfer_id) else {
            return Err("Unknown or expired blob transfer_id".to_string());
        };
        if session.next_seq != params.seq {
            let orphan = sessions.remove(&params.transfer_id);
            if let Some(s) = orphan {
                let _ = std::fs::remove_file(s.part_path);
            }
            return Err("Out-of-order blob chunk sequence".to_string());
        }
        let next_total = session.written_bytes.saturating_add(bytes.len() as u64);
        if next_total > MAX_BLOB_TRANSFER_BYTES {
            let orphan = sessions.remove(&params.transfer_id);
            if let Some(s) = orphan {
                let _ = std::fs::remove_file(s.part_path);
            }
            return Err("Blob transfer exceeds 256 MB limit".to_string());
        }
        let write_res = (|| -> Result<(), std::io::Error> {
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&session.part_path)?;
            file.write_all(&bytes)?;
            file.flush()?;
            if params.is_last {
                let _ = file.sync_data();
            }
            Ok(())
        })();
        if let Err(err) = write_res {
            let orphan = sessions.remove(&params.transfer_id);
            if let Some(s) = orphan {
                let _ = std::fs::remove_file(s.part_path);
            }
            return Err(err.to_string());
        }
        session.next_seq = params.seq.saturating_add(1);
        session.written_bytes = next_total;
        session.updated_at = Instant::now();
    }

    if !params.is_last {
        let received = sessions
            .get(&params.transfer_id)
            .map(|s| s.written_bytes)
            .unwrap_or(0);
        return Ok(BlobChunkOutcome::Ack {
            transfer_id: params.transfer_id,
            seq: params.seq,
            received_bytes: received,
        });
    }

    let session = sessions
        .remove(&params.transfer_id)
        .ok_or_else(|| "Blob session missing on finalize".to_string())?;
    drop(sessions);

    // Validate media structure BEFORE moving/recording so broken/0xc00d36c4 files never land in Downloads.
    let lower_name = session.filename.to_ascii_lowercase();
    let lower_mime = session
        .mime_type
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_mp4 = lower_name.ends_with(".mp4")
        || lower_name.ends_with(".m4v")
        || lower_mime.contains("video/mp4");
    let is_image = session.category_id.as_deref() == Some("images")
        || lower_mime.starts_with("image/")
        || lower_name.ends_with(".jpg")
        || lower_name.ends_with(".jpeg")
        || lower_name.ends_with(".png")
        || lower_name.ends_with(".webp")
        || lower_name.ends_with(".gif");
    if is_mp4 {
        if let Err(err) = validate_mp4_file(&session.part_path) {
            let _ = std::fs::remove_file(&session.part_path);
            return Err(format!("Incomplete or corrupt MP4 video: {err}"));
        }
    } else if is_image {
        let mut head = [0u8; 32];
        let read_len = std::fs::File::open(&session.part_path)
            .and_then(|mut f| std::io::Read::read(&mut f, &mut head))
            .unwrap_or(0);
        if let Err(err) = validate_image_magic(&head[..read_len]) {
            let _ = std::fs::remove_file(&session.part_path);
            return Err(format!("Invalid image data: {err}"));
        }
    }

    let safe_target =
        build_safe_output_path(&session.final_dir, &session.filename).map_err(|e| {
            let _ = std::fs::remove_file(&session.part_path);
            e.to_string()
        })?;
    let final_path = resolve_unique_final_path(&safe_target);
    if let Err(err) = std::fs::rename(&session.part_path, &final_path) {
        let _ = std::fs::remove_file(&session.part_path);
        return Err(format!("Failed to finalize blob file: {err}"));
    }

    let motw_url = session
        .page_url
        .as_deref()
        .filter(|u| validate_download_url(u).is_ok())
        .unwrap_or("https://local-blob.invalid/media");
    let _ = apply_mark_of_the_web(&final_path, motw_url, session.page_url.as_deref());

    let final_name = final_path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or(session.filename);
    let total_i64 = i64::try_from(session.written_bytes).unwrap_or(i64::MAX);

    let db = db_arc.lock().map_err(|e| e.to_string())?;
    let dl_id = db
        .insert_download(&NewDownload {
            url: motw_url.to_string(),
            final_url: None,
            page_url: session.page_url,
            source_kind: DownloadSourceKind::Direct,
            title: session.title,
            filename: final_name,
            save_path: final_path.display().to_string(),
            category_id: session.category_id,
            queue_id: Some("main".to_string()),
            priority: 0,
            total_bytes: Some(total_i64),
            expected_size_estimated: false,
            etag: None,
            last_modified: None,
            supports_range: false,
            format_preset: None,
            format_selector: None,
            headers_json: None,
            ..Default::default()
        })
        .map_err(|e| e.to_string())?;
    let _ = db.update_download_progress_direct(dl_id, total_i64, Some(total_i64));
    let _ = db.update_download_status(dl_id, DownloadStatus::Completed, None, None);
    let download = db
        .get_download(dl_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Finalized blob download row missing".to_string())?;
    Ok(BlobChunkOutcome::Completed {
        download: Box::new(download),
    })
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
    queue_id: Option<String>,
    format_preset: Option<String>,
    format_selector: Option<String>,
    headers: BTreeMap<String, String>,
    cookies: Vec<IpcCookie>,
    subtitles: Vec<IpcSubtitle>,
}

fn format_safety_decision_error(decision: &ContentSafetyDecision) -> String {
    let en = decision
        .user_message_en
        .as_deref()
        .unwrap_or("Blocked by HMDM Content Safety Shield.");
    let ar = decision
        .user_message_ar
        .as_deref()
        .unwrap_or("تم الحظر بواسطة درع الأمان المدمج في HMDM.");
    format!("{en} | {ar}")
}

fn header_referer(headers: &BTreeMap<String, String>) -> Option<&str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
        .map(|(_, v)| v.as_str())
}

fn enforce_content_safety(
    url: &str,
    page_url: Option<&str>,
    referrer: Option<&str>,
    filename: Option<&str>,
) -> Result<(), String> {
    let url_decision = check_url_safety(url, page_url, referrer);
    if url_decision.blocked {
        return Err(format_safety_decision_error(&url_decision));
    }
    if let Some(name) = filename.filter(|s| !s.trim().is_empty()) {
        let file_decision = check_masquerading_filename(name);
        if file_decision.blocked {
            return Err(format_safety_decision_error(&file_decision));
        }
    }
    Ok(())
}

fn enqueue_download_record(
    db: &mut Database,
    base_dir_override: Option<&Path>,
    params: EnqueueParams,
) -> Result<DownloadWithSegments, String> {
    let trimmed_url = params.url.trim();
    let referer = header_referer(&params.headers);
    enforce_content_safety(
        trimmed_url,
        params.page_url.as_deref(),
        referer,
        params.filename.as_deref(),
    )?;
    let (stored_url, kind, parsed_http_url, local_torrent_path) =
        if let Ok(validated) = validate_download_or_magnet_url(trimmed_url) {
            let (_route, detected_kind) = classify_download_route(&validated, params.source_kind);
            let parsed_http = validate_download_url(&validated).ok();
            (validated, detected_kind, parsed_http, None)
        } else if let Some(torrent_path) = is_valid_local_torrent_path(trimmed_url) {
            (
                torrent_path.display().to_string(),
                DownloadSourceKind::Torrent,
                None,
                Some(torrent_path),
            )
        } else {
            return Err(format!("Invalid or disallowed download URL: {trimmed_url}"));
        };

    let preset = resolve_effective_format_preset(db, params.format_preset.as_deref());

    let raw_seg = parsed_http_url
        .as_ref()
        .and_then(|u| {
            u.path_segments()
                .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
        })
        .map(decode_percent_value)
        .unwrap_or_else(|| "download.bin".to_string());

    let chosen_raw =
        if let Some(explicit_name) = params.filename.as_deref().filter(|s| !s.trim().is_empty()) {
            explicit_name.to_string()
        } else if kind == DownloadSourceKind::Torrent {
            if let Some(t) = params.title.as_deref().filter(|s| !s.trim().is_empty()) {
                t.to_string()
            } else if let Some(dn) = extract_magnet_display_name(&stored_url) {
                dn
            } else if let Some(ref p) = local_torrent_path {
                p.file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("torrent")
                    .to_string()
            } else {
                raw_seg
                    .strip_suffix(".torrent")
                    .or_else(|| raw_seg.strip_suffix(".TORRENT"))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("torrent")
                    .to_string()
            }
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
            raw_seg
        };

    let safe_name = sanitize_filename(&chosen_raw);
    enforce_content_safety(
        &stored_url,
        params.page_url.as_deref(),
        referer,
        Some(&chosen_raw),
    )?;
    let preliminary_category = if kind == DownloadSourceKind::Torrent {
        None
    } else if preset.is_audio_only() {
        Some("music".to_string())
    } else if matches!(
        kind,
        DownloadSourceKind::Hls | DownloadSourceKind::Dash | DownloadSourceKind::Platform
    ) {
        Some("video".to_string())
    } else {
        infer_category_id(&safe_name)
    };
    let site_rule = match_site_rule_for_download(db, &stored_url, params.page_url.as_deref());
    let effective_base_dir = base_dir_override
        .map(Path::to_path_buf)
        .or_else(|| {
            site_rule
                .as_ref()
                .and_then(|r| r.save_dir.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| resolve_effective_download_dir(db, preliminary_category.as_deref()));

    let safe_path =
        build_safe_output_path(&effective_base_dir, &safe_name).map_err(|e| e.to_string())?;
    let stored_name = safe_path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or(safe_name);

    let category_id = if kind == DownloadSourceKind::Torrent {
        None
    } else if preset.is_audio_only() {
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
    if let Some(ref rule) = site_rule {
        merge_site_rule_headers(&mut headers_map, rule, &stored_url);
    }
    if is_account_lock_site(&stored_url) {
        headers_map.retain(|k, _| {
            matches!(
                k.trim().to_ascii_lowercase().as_str(),
                "user-agent" | "referer" | "accept-language"
            )
        });
    } else if !params.cookies.is_empty()
        && !headers_map.keys().any(|k| k.eq_ignore_ascii_case("cookie"))
    {
        // C1: Keep strictly cookies matching target URL host/path and never lock-site cookies.
        let filtered_cookies = filter_cookies_for_url(&params.cookies, &stored_url);
        let cookie_pair_str: String = filtered_cookies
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

    let effective_queue_id = resolve_existing_queue_id(db, params.queue_id.as_deref());
    let stop_seeding_default = is_torrent_stop_seeding_default(db);

    let id = db
        .insert_download(&NewDownload {
            url: stored_url,
            final_url: None,
            page_url: params.page_url,
            source_kind: kind,
            title: params.title,
            filename: stored_name,
            save_path: safe_path.display().to_string(),
            category_id,
            queue_id: Some(effective_queue_id),
            priority: 0,
            total_bytes: None,
            expected_size_estimated: matches!(
                kind,
                DownloadSourceKind::Hls | DownloadSourceKind::Dash
            ),
            etag: None,
            last_modified: None,
            supports_range: kind == DownloadSourceKind::Torrent,
            format_preset: Some(preset.as_str().to_string()),
            format_selector: params.format_selector,
            headers_json,
            torrent_stop_seeding: stop_seeding_default,
            ..Default::default()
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
            queue_id: None,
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
    let cleaned_url = strip_meta_byte_range_params(&raw_url);
    let mut db = state.db.lock().map_err(|e| e.to_string())?;
    let base_dir = resolve_effective_download_dir(&db, None);
    add_download_to_db(&mut db, &cleaned_url, format_preset.as_deref(), &base_dir)
}

#[tauri::command]
async fn probe_download_url(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    url: String,
    download_id: Option<i64>,
) -> Result<UrlProbeResult, String> {
    let trimmed = url.trim();
    enforce_content_safety(trimmed, None, None, None)?;
    let (validated, local_torrent) = if let Ok(v) = validate_download_or_magnet_url(trimmed) {
        (v, false)
    } else if let Some(p) = is_valid_local_torrent_path(trimmed) {
        (p.display().to_string(), true)
    } else {
        return Err(format!("Invalid or disallowed download URL: {trimmed}"));
    };

    let db_arc = Arc::clone(&state.db);
    let (route, kind) = if local_torrent {
        (EngineRoute::Torrent, DownloadSourceKind::Torrent)
    } else {
        classify_download_route(&validated, None)
    };

    let (raw_headers, stored_title, active_proxy, active_http_opts) = {
        let guard = db_arc.lock().map_err(|e| e.to_string())?;
        let proxy = read_active_proxy_config(&guard);
        let http_opts = read_active_http_client_options(&guard);
        if let Some(id) = download_id {
            let hdrs = decrypt_headers_map(&guard, id);
            let title = guard.get_download(id).ok().flatten().and_then(|r| r.title);
            (hdrs, title, proxy, http_opts)
        } else {
            (BTreeMap::new(), None, proxy, http_opts)
        }
    };

    if route == EngineRoute::Torrent {
        let src = match resolve_torrent_source(&validated, &active_http_opts).await {
            Ok(s) => s,
            Err(err) => {
                return Ok(UrlProbeResult {
                    route: "torrent",
                    suggested_filename: sanitize_filename(
                        stored_title.as_deref().unwrap_or("torrent"),
                    ),
                    category_id: Some("torrent".to_string()),
                    title: stored_title,
                    duration_secs: None,
                    total_bytes: None,
                    supports_range: true,
                    content_type: None,
                    is_drm: false,
                    formats: Vec::new(),
                    probe_error: Some(err),
                    torrent_info: None,
                });
            }
        };
        let tm = Arc::clone(&state.torrent_manager);
        return match tm.probe_torrent(src).await {
            Ok(info) => Ok(UrlProbeResult {
                route: "torrent",
                suggested_filename: sanitize_filename(&info.name),
                category_id: Some("torrent".to_string()),
                title: Some(info.name.clone()),
                duration_secs: None,
                total_bytes: Some(info.total_bytes),
                supports_range: true,
                content_type: None,
                is_drm: false,
                formats: Vec::new(),
                probe_error: None,
                torrent_info: Some(info),
            }),
            Err(err) => {
                let fallback_name = stored_title
                    .clone()
                    .or_else(|| extract_magnet_display_name(&validated))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "torrent".to_string());
                Ok(UrlProbeResult {
                    route: "torrent",
                    suggested_filename: sanitize_filename(&fallback_name),
                    category_id: Some("torrent".to_string()),
                    title: stored_title,
                    duration_secs: None,
                    total_bytes: None,
                    supports_range: true,
                    content_type: None,
                    is_drm: false,
                    formats: Vec::new(),
                    probe_error: Some(err.to_string()),
                    torrent_info: None,
                })
            }
        };
    }

    let parsed = validate_download_url(&validated).map_err(|e| e.to_string())?;
    let url_seg = parsed
        .path_segments()
        .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
        .unwrap_or("download.bin");

    match route {
        EngineRoute::RustHttp => match probe_direct_url_with_options(
            parsed.as_str(),
            &raw_headers,
            false,
            &active_http_opts,
        )
        .await
        {
            Ok(p) => {
                enforce_content_safety(
                    &p.final_url,
                    None,
                    header_referer(&raw_headers),
                    Some(&p.filename),
                )?;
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
                    torrent_info: None,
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
                    probe_error: Some(redact_proxy_secrets(&err.to_string(), Some(&active_proxy))),
                    torrent_info: None,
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
                        torrent_info: None,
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
                        torrent_info: None,
                    });
                }
            };

            let protect_account = is_account_lock_site(parsed.as_str());
            let netscape = if protect_account {
                Vec::new()
            } else {
                netscape_cookies_from_ipc(&[], &raw_headers, parsed.as_str())
            };
            let clean_headers: BTreeMap<String, String> = raw_headers
                .into_iter()
                .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
                .collect();
            let temp_dir = std::env::temp_dir();
            let cookie_guard = if !protect_account && !netscape.is_empty() {
                TempCookiesFile::create_in(&temp_dir, &netscape).ok()
            } else {
                None
            };

            match probe_yt_dlp_formats_with_proxy(
                parsed.as_str(),
                &deno_exe,
                &yt_exe,
                cookie_guard.as_ref().map(|c| c.path()),
                &clean_headers,
                None,
                Some(&active_proxy),
            )
            .await
            {
                Ok(info) => {
                    let age_decision = check_yt_dlp_age_limit(info.age_limit);
                    if age_decision.blocked {
                        return Err(format_safety_decision_error(&age_decision));
                    }
                    if let Some(wp) = info.webpage_url.as_deref() {
                        enforce_content_safety(wp, None, None, None)?;
                    }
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
                        torrent_info: None,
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
                    probe_error: Some(redact_proxy_secrets(&err.to_string(), Some(&active_proxy))),
                    torrent_info: None,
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
                torrent_info: None,
            })
        }
        EngineRoute::Torrent => unreachable!("torrent route handled above"),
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
        let raw_req_category = req
            .category_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase());
        let selected_files_json = req
            .torrent_selected_files
            .as_ref()
            .and_then(|files| serde_json::to_string(files).ok());
        let stop_seeding = req
            .torrent_stop_seeding
            .unwrap_or_else(|| is_torrent_stop_seeding_default(&db));
        let post_action_opt = req
            .post_action
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
            .map(|s| PostAction::from_str_opt(Some(s)).as_str());
        let effective_queue_id = resolve_existing_queue_id(&db, req.queue_id.as_deref());

        if let Some(existing_id) = req.download_id {
            let existing = db
                .get_download(existing_id)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Download entry not found".to_string())?;
            let preset = resolve_effective_format_preset(&db, req.format_preset.as_deref());
            let effective_raw_cat = raw_req_category.clone().or(existing.category_id.clone());
            let db_category_id = normalize_db_category_id(effective_raw_cat.as_deref());
            let target_dir = explicit_dir
                .clone()
                .unwrap_or_else(|| resolve_effective_download_dir(&db, db_category_id.as_deref()));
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

            db.update_download_dialog_options(
                existing_id,
                &DownloadDialogUpdate {
                    filename: &final_name,
                    save_path: &safe_path.display().to_string(),
                    category_id: db_category_id.as_deref(),
                    queue_id: Some(&effective_queue_id),
                    format_preset: preset.as_str(),
                    format_selector: req.format_selector.as_deref(),
                    max_connections_override: req.max_connections_override,
                    post_action: post_action_opt,
                    torrent_selected_files_json: selected_files_json.as_deref(),
                    torrent_stop_seeding: stop_seeding,
                },
            )
            .map_err(|e| e.to_string())?;

            if let (Some(ref custom_dir), Some(ref cat)) = (&explicit_dir, &effective_raw_cat) {
                let _ = db.set_category_last_dir(cat, &custom_dir.display().to_string());
            }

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
                    queue_id: Some(effective_queue_id.clone()),
                    format_preset: req.format_preset.clone(),
                    format_selector: req.format_selector.clone(),
                    headers: BTreeMap::new(),
                    cookies: Vec::new(),
                    subtitles: Vec::new(),
                },
            )?;
            let effective_raw_cat = raw_req_category
                .clone()
                .or(item.download.category_id.clone());
            let db_category_id = normalize_db_category_id(effective_raw_cat.as_deref());
            db.update_download_dialog_options(
                item.download.id,
                &DownloadDialogUpdate {
                    filename: &item.download.filename,
                    save_path: &item.download.save_path,
                    category_id: db_category_id.as_deref(),
                    queue_id: Some(&effective_queue_id),
                    format_preset: &item.download.format_preset,
                    format_selector: item.download.format_selector.as_deref(),
                    max_connections_override: req.max_connections_override,
                    post_action: post_action_opt,
                    torrent_selected_files_json: selected_files_json.as_deref(),
                    torrent_stop_seeding: stop_seeding,
                },
            )
            .map_err(|e| e.to_string())?;

            if let (Some(ref custom_dir), Some(ref cat)) = (&explicit_dir, &effective_raw_cat) {
                let _ = db.set_category_last_dir(cat, &custom_dir.display().to_string());
            }

            if let Ok(Some(refreshed)) = db.get_download(item.download.id) {
                item.download = refreshed;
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
async fn delete_download_entry(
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
    if let Ok(mut refreshed) = state.refresh_resume_ids.lock() {
        refreshed.remove(&id);
    }
    if let Ok(mut pending) = state.pending_dialog.lock() {
        if pending.as_ref().and_then(|p| p.download_id) == Some(id) {
            *pending = None;
        }
    }

    let (save_path_opt, is_torrent, protected_dirs) = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let existing = db.get_download(id).ok().flatten();
        let is_torrent = existing
            .as_ref()
            .is_some_and(|r| r.source_kind == DownloadSourceKind::Torrent);
        let path_opt = existing.map(|r| PathBuf::from(r.save_path));
        let mut protected = vec![
            default_download_dir(),
            resolve_effective_download_dir(&db, None),
        ];
        for cat in [
            "video",
            "images",
            "compressed",
            "documents",
            "music",
            "programs",
            "torrent",
        ] {
            protected.push(resolve_effective_download_dir(&db, Some(cat)));
            if let Ok(Some(last)) = db.get_category_last_dir(cat) {
                protected.push(PathBuf::from(last));
            }
        }
        let deleted = db.delete_download(id).map_err(|e| e.to_string())?;
        if !deleted {
            return Ok(false);
        }
        (path_opt, is_torrent, protected)
    };

    // Wait briefly for the cancelled worker to release Windows file handles on `.hmdm.part`.
    let wait_deadline = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < wait_deadline {
        let still_active = state
            .active_jobs
            .lock()
            .ok()
            .is_some_and(|jobs| jobs.contains_key(&id));
        if !still_active {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let remove_disk = delete_file == Some(true);
    if is_torrent {
        let tm = Arc::clone(&state.torrent_manager);
        let _ = tm.delete_download(id, remove_disk).await;
    }

    if remove_disk {
        if let Some(save_path) = save_path_opt {
            if save_path.is_file() {
                let _ = std::fs::remove_file(&save_path);
            } else if is_torrent
                && save_path.is_dir()
                && is_safe_torrent_dir_to_remove(&save_path, &protected_dirs)
            {
                let _ = std::fs::remove_dir_all(&save_path);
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
async fn pause_download(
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

    let is_torrent = state
        .db
        .lock()
        .ok()
        .and_then(|db| db.get_download(id).ok().flatten())
        .is_some_and(|r| r.source_kind == DownloadSourceKind::Torrent);

    if is_torrent {
        let tm = Arc::clone(&state.torrent_manager);
        let _ = tm.pause_download(id).await;
    }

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
async fn open_download_file(state: tauri::State<'_, AppState>, id: i64) -> Result<(), String> {
    let save_path = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let rec = db
            .get_download(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Download entry not found".to_string())?;
        PathBuf::from(rec.save_path)
    };
    tokio::task::spawn_blocking(move || toast::open_file_default_app(&save_path))
        .await
        .map_err(|e| format!("Open file task failed: {e}"))?
}

#[tauri::command]
async fn open_download_folder(state: tauri::State<'_, AppState>, id: i64) -> Result<(), String> {
    let save_path = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let rec = db
            .get_download(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Download entry not found".to_string())?;
        PathBuf::from(rec.save_path)
    };
    tokio::task::spawn_blocking(move || toast::reveal_in_explorer(&save_path))
        .await
        .map_err(|e| format!("Reveal folder task failed: {e}"))?
}

// ---------------------------------------------------------------------------
// Phase 3 v0.3 Tauri Commands
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_category_last_dir(
    state: tauri::State<'_, AppState>,
    category_id: String,
) -> Result<Option<String>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.get_category_last_dir(category_id.trim())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_site_connection_limit(
    state: tauri::State<'_, AppState>,
    url: String,
) -> Result<Option<usize>, String> {
    let Ok(parsed) = validate_download_url(url.trim()) else {
        return Ok(None);
    };
    let Some(host) = parsed.host_str() else {
        return Ok(None);
    };
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.get_site_max_connections(host).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_site_connections(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<SiteConnectionRecord>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_site_connections().map_err(|e| e.to_string())
}

#[tauri::command]
fn clear_site_connection(state: tauri::State<'_, AppState>, host: String) -> Result<bool, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.clear_site_connection(&host).map_err(|e| e.to_string())
}

#[tauri::command]
async fn diagnose_browsers() -> Result<Vec<browser_repair::BrowserDiagnostic>, String> {
    tokio::task::spawn_blocking(browser_repair::diagnose_browsers)
        .await
        .map_err(|e| format!("Browser diagnostics task failed: {e}"))
}

#[tauri::command]
async fn repair_browser_integration(
    browser_id: Option<String>,
) -> Result<Vec<browser_repair::BrowserDiagnostic>, String> {
    tokio::task::spawn_blocking(move || browser_repair::repair_browser_integration(browser_id))
        .await
        .map_err(|e| format!("Browser repair task failed: {e}"))?
}

#[tauri::command]
async fn repair_all_browsers() -> Result<Vec<browser_repair::BrowserDiagnostic>, String> {
    tokio::task::spawn_blocking(move || browser_repair::repair_browser_integration(None))
        .await
        .map_err(|e| format!("Browser repair task failed: {e}"))?
}

#[tauri::command]
async fn open_extension_folder() -> Result<String, String> {
    tokio::task::spawn_blocking(browser_repair::open_extension_folder)
        .await
        .map_err(|e| format!("Open extension folder task failed: {e}"))?
}

#[tauri::command]
async fn add_custom_extension_id(
    extension_id: String,
) -> Result<Vec<browser_repair::BrowserDiagnostic>, String> {
    tokio::task::spawn_blocking(move || {
        browser_repair::add_custom_chromium_extension_id(&extension_id)
    })
    .await
    .map_err(|e| format!("Add extension ID task failed: {e}"))?
}

#[tauri::command]
async fn probe_torrent(
    state: tauri::State<'_, AppState>,
    source: String,
) -> Result<TorrentProbeInfo, String> {
    enforce_content_safety(source.trim(), None, None, None)?;
    let client_opts = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        read_active_http_client_options(&db)
    };
    let torrent_source = resolve_torrent_source(&source, &client_opts).await?;
    let tm = Arc::clone(&state.torrent_manager);
    tm.probe_torrent(torrent_source)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_torrent_file() -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(|| {
        let picked = pick_torrent_file_native(None, "HMDM — Select BitTorrent File")?;
        Ok(picked.map(|p| p.display().to_string()))
    })
    .await
    .map_err(|e| format!("Torrent picker task failed: {e}"))?
}

#[tauri::command]
fn list_queues(state: tauri::State<'_, AppState>) -> Result<Vec<QueueRecord>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_queues().map_err(|e| e.to_string())
}

#[tauri::command]
fn upsert_queue(
    state: tauri::State<'_, AppState>,
    mut queue: QueueRecord,
) -> Result<QueueRecord, String> {
    queue.id = queue.id.trim().to_string();
    queue.name = queue.name.trim().to_string();
    if queue.id.is_empty() {
        return Err("Queue ID must not be empty".to_string());
    }
    if queue.name.is_empty() {
        queue.name = queue.id.clone();
    }
    queue.max_concurrent = queue.max_concurrent.clamp(1, 20);
    queue.retry_count = queue.retry_count.clamp(0, 50);
    queue.days_mask &= 0x7f;

    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.upsert_queue(&queue).map_err(|e| e.to_string())?;
    let saved = db
        .list_queues()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|q| q.id == queue.id)
        .unwrap_or(queue);
    Ok(saved)
}

#[tauri::command]
fn delete_queue(state: tauri::State<'_, AppState>, queue_id: String) -> Result<bool, String> {
    let trimmed = queue_id.trim();
    if let Ok(mut stopped) = state.manual_stopped_queues.lock() {
        stopped.remove(trimmed);
    }
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.delete_queue(trimmed).map_err(|e| e.to_string())
}

#[tauri::command]
fn start_queue(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    queue_id: String,
) -> Result<usize, String> {
    let target_queue = queue_id.trim().to_string();
    if let Ok(mut stopped) = state.manual_stopped_queues.lock() {
        stopped.remove(&target_queue);
    }

    let ids_to_start = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let queue = db
            .list_queues()
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|q| q.id == target_queue)
            .ok_or_else(|| format!("Queue not found: {target_queue}"))?;
        let downloads = db.list_downloads().map_err(|e| e.to_string())?;
        let global_max = read_max_concurrent_downloads(&db);

        let mut active_global = 0usize;
        let mut active_in_queue = 0usize;
        let mut candidates: Vec<(i64, i64, i64)> = Vec::new();
        for item in &downloads {
            let dl = &item.download;
            if dl.status == DownloadStatus::Downloading {
                active_global += 1;
                if dl.queue_id.as_deref().unwrap_or("main") == target_queue {
                    active_in_queue += 1;
                }
            } else if matches!(dl.status, DownloadStatus::Queued | DownloadStatus::Paused)
                && dl.queue_id.as_deref().unwrap_or("main") == target_queue
            {
                candidates.push((dl.priority, dl.created_at, dl.id));
            }
        }
        // Higher priority first, then oldest created_at / lowest id first.
        candidates.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        let candidate_ids: Vec<i64> = candidates.into_iter().map(|(_, _, id)| id).collect();
        let queue_selected = select_next_queued_ids(&queue, active_in_queue, &candidate_ids);
        let global_slots = global_max.saturating_sub(active_global);
        queue_selected
            .into_iter()
            .take(global_slots)
            .collect::<Vec<i64>>()
    };

    let started = ids_to_start.len();
    for id in ids_to_start {
        spawn_download_job(&app, id, Vec::new());
    }
    Ok(started)
}

#[tauri::command]
async fn stop_queue(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    queue_id: String,
) -> Result<usize, String> {
    let target_queue = queue_id.trim().to_string();
    if let Ok(mut stopped) = state.manual_stopped_queues.lock() {
        stopped.insert(target_queue.clone());
    }

    let targets: Vec<(i64, bool)> = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let downloads = db.list_downloads().map_err(|e| e.to_string())?;
        downloads
            .into_iter()
            .filter(|item| {
                item.download.status == DownloadStatus::Downloading
                    && item.download.queue_id.as_deref().unwrap_or("main") == target_queue
            })
            .map(|item| {
                (
                    item.download.id,
                    item.download.source_kind == DownloadSourceKind::Torrent,
                )
            })
            .collect()
    };

    let mut stopped_count = 0usize;
    for (id, is_torrent) in targets {
        let signaled = if let Ok(jobs) = state.active_jobs.lock() {
            if let Some(tx) = jobs.get(&id) {
                let _ = tx.send(true);
                true
            } else {
                false
            }
        } else {
            false
        };
        if is_torrent {
            let tm = Arc::clone(&state.torrent_manager);
            let _ = tm.pause_download(id).await;
        }
        if !signaled {
            if let Ok(db) = state.db.lock() {
                let _ = db.update_download_status(id, DownloadStatus::Paused, None, None);
                emit_status_snapshot(&app, &db, id, ProgressSnapshot::default());
            }
        }
        stopped_count += 1;
    }
    Ok(stopped_count)
}

#[tauri::command]
fn detect_batch_sequence(url: String) -> Option<DetectedBatchSequence> {
    detect_numeric_sequence(url.trim())
}

#[tauri::command]
fn expand_batch_pattern_cmd(pattern: String) -> Result<Vec<String>, String> {
    expand_batch_pattern(&pattern).map_err(|e| e.to_string())
}

#[tauri::command]
async fn smart_probe_batch(
    state: tauri::State<'_, AppState>,
    pattern: String,
) -> Result<SmartProbeResult, String> {
    let wildcard = normalize_smart_probe_wildcard(&pattern)?;
    let client_opts = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        read_active_http_client_options_with_timeout(&db, Duration::from_secs(10))
    };
    smart_probe_padding_with_options(&wildcard, &BTreeMap::new(), &client_opts)
        .await
        .map_err(|e| redact_proxy_secrets(&e.to_string(), client_opts.proxy.as_ref()))
}

#[tauri::command]
fn enqueue_batch_downloads(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    urls: Vec<String>,
    save_dir: String,
    queue_id: String,
) -> Result<usize, String> {
    let joined = urls.join("\n");
    let valid_urls = parse_url_list(&joined);
    if valid_urls.is_empty() {
        return Err("No valid HTTP(S) or magnet URLs provided".to_string());
    }
    for url in &valid_urls {
        enforce_content_safety(url, None, None, None)?;
    }

    let explicit_dir = {
        let trimmed = save_dir.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        }
    };

    let (inserted_ids, to_start) = {
        let mut db = state.db.lock().map_err(|e| e.to_string())?;
        let effective_queue_id = resolve_existing_queue_id(&db, Some(&queue_id));
        let mut ids = Vec::with_capacity(valid_urls.len());
        for url in valid_urls {
            let item = enqueue_download_record(
                &mut db,
                explicit_dir.as_deref(),
                EnqueueParams {
                    url,
                    page_url: None,
                    title: None,
                    filename: None,
                    source_kind: None,
                    queue_id: Some(effective_queue_id.clone()),
                    format_preset: None,
                    format_selector: None,
                    headers: BTreeMap::new(),
                    cookies: Vec::new(),
                    subtitles: Vec::new(),
                },
            )?;
            ids.push(item.download.id);
        }

        let manually_stopped = state
            .manual_stopped_queues
            .lock()
            .ok()
            .is_some_and(|s| s.contains(&effective_queue_id));
        let start_ids = if manually_stopped {
            Vec::new()
        } else {
            let queue = db
                .list_queues()
                .ok()
                .and_then(|qs| qs.into_iter().find(|q| q.id == effective_queue_id));
            let downloads = db.list_downloads().unwrap_or_default();
            let global_max = read_max_concurrent_downloads(&db);
            let active_global = downloads
                .iter()
                .filter(|d| d.download.status == DownloadStatus::Downloading)
                .count();
            let active_in_queue = downloads
                .iter()
                .filter(|d| {
                    d.download.status == DownloadStatus::Downloading
                        && d.download.queue_id.as_deref().unwrap_or("main") == effective_queue_id
                })
                .count();
            let selected = match queue {
                Some(ref q) => select_next_queued_ids(q, active_in_queue, &ids),
                None => ids.iter().copied().take(global_max).collect(),
            };
            selected
                .into_iter()
                .take(global_max.saturating_sub(active_global))
                .collect()
        };

        (ids, start_ids)
    };

    if let Some(&last_id) = inserted_ids.last() {
        let _ = app.emit("hmdm://downloads-changed", last_id);
    }
    for id in to_start {
        spawn_download_job(&app, id, Vec::new());
    }
    Ok(inserted_ids.len())
}

#[tauri::command]
async fn crawl_site_links(
    state: tauri::State<'_, AppState>,
    url: String,
    depth: u8,
) -> Result<Vec<GrabbedLink>, String> {
    let root = url.trim();
    enforce_content_safety(root, None, None, None)?;
    let client_opts = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        read_active_http_client_options_with_timeout(&db, Duration::from_secs(15))
    };
    let (_cancel_tx, cancel_rx) = watch::channel(false);
    let req = GrabberRequest {
        root_url: root.to_string(),
        max_depth: depth.min(2),
        max_pages: 40,
        allowed_extensions: Vec::new(),
        same_origin_only: true,
        headers: BTreeMap::new(),
    };
    let links = run_site_crawler_with_options(req, &client_opts, cancel_rx)
        .await
        .map_err(|e| redact_proxy_secrets(&e.to_string(), client_opts.proxy.as_ref()))?;
    Ok(links
        .into_iter()
        .filter(|link| {
            enforce_content_safety(&link.url, Some(root), None, Some(&link.filename)).is_ok()
        })
        .collect())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZipSelectiveExtractReport {
    pub extracted_count: usize,
    pub failed_count: usize,
    pub saved_paths: Vec<String>,
    pub errors: Vec<String>,
}

fn derive_zip_archive_stem(url: &str) -> String {
    let raw_seg = validate_download_url(url)
        .ok()
        .and_then(|u| {
            u.path_segments()
                .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
                .map(decode_percent_value)
        })
        .unwrap_or_default();

    let trimmed = raw_seg.trim();
    let without_ext = if trimmed.len() > 4
        && trimmed.is_char_boundary(trimmed.len() - 4)
        && trimmed[trimmed.len() - 4..].eq_ignore_ascii_case(".zip")
    {
        &trimmed[..trimmed.len() - 4]
    } else {
        trimmed
    };

    let stem = sanitize_filename(without_ext);
    if stem.is_empty() || stem == "." || stem == ".." {
        "zip_archive".to_string()
    } else {
        stem
    }
}

fn resolve_zip_entry_destination_path(
    archive_root: &Path,
    entry: &ZipPreviewEntry,
) -> Result<PathBuf, String> {
    if entry.is_dir {
        return Err(format!("ZIP entry '{}' is a directory", entry.raw_name));
    }
    if entry.is_encrypted {
        return Err(format!(
            "Encrypted ZIP entry '{}' is not supported",
            entry.raw_name
        ));
    }

    // Defense-in-depth validation on both raw_name and safe_relative_path against Zip Slip.
    sanitize_zip_entry_path(&entry.raw_name).map_err(|e| e.to_string())?;
    let safe_rel = sanitize_zip_entry_path(&entry.safe_relative_path).map_err(|e| e.to_string())?;

    // Reject masquerading executables (including Bidi-override spoofs in raw_name).
    let raw_decision = check_masquerading_filename(&entry.raw_name);
    if raw_decision.blocked {
        return Err(format_safety_decision_error(&raw_decision));
    }

    let segments: Vec<&str> = safe_rel.split('/').filter(|s| !s.is_empty()).collect();
    let (leaf, parent_dirs) = segments
        .split_last()
        .ok_or_else(|| format!("Invalid empty ZIP entry path '{}'", entry.raw_name))?;

    let leaf_decision = check_masquerading_filename(leaf);
    if leaf_decision.blocked {
        return Err(format_safety_decision_error(&leaf_decision));
    }

    let mut current_dir = archive_root.to_path_buf();
    for dir_seg in parent_dirs {
        current_dir = build_safe_output_path(&current_dir, dir_seg).map_err(|e| e.to_string())?;
    }

    let safe_target = build_safe_output_path(&current_dir, leaf).map_err(|e| e.to_string())?;
    let unique_path = resolve_unique_final_path(&safe_target);

    if !unique_path.starts_with(archive_root) {
        return Err(format!(
            "Unsafe ZIP entry path '{}' escaped destination folder",
            entry.raw_name
        ));
    }

    Ok(unique_path)
}

#[tauri::command]
async fn preview_remote_zip(
    state: tauri::State<'_, AppState>,
    url: String,
    headers: Option<BTreeMap<String, String>>,
) -> Result<ZipPreviewResult, String> {
    let trimmed = url.trim().to_string();
    let headers_map = headers.unwrap_or_default();
    let referer = header_referer(&headers_map);
    enforce_content_safety(&trimmed, None, referer, None)?;

    let client_opts = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        read_active_http_client_options(&db)
    };

    preview_remote_zip_with_options(&trimmed, &headers_map, false, &client_opts)
        .await
        .map_err(|e| redact_proxy_secrets(&e.to_string(), client_opts.proxy.as_ref()))
}

#[tauri::command]
async fn download_remote_zip_entries(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    url: String,
    entry_indices: Vec<usize>,
    save_dir: Option<String>,
    headers: Option<BTreeMap<String, String>>,
) -> Result<ZipSelectiveExtractReport, String> {
    let trimmed = url.trim().to_string();
    let headers_map = headers.unwrap_or_default();
    let referer = header_referer(&headers_map).map(str::to_string);
    enforce_content_safety(&trimmed, None, referer.as_deref(), None)?;

    if entry_indices.is_empty() {
        return Err("No ZIP entries selected for extraction.".to_string());
    }

    let (client_opts, effective_base_dir, visual_nsfw_enabled, av_enabled) = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let opts = read_active_http_client_options(&db);
        let base_dir = match save_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => resolve_effective_download_dir(&db, Some("compressed")),
        };
        (
            opts,
            base_dir,
            is_visual_nsfw_filter_enabled(&db),
            is_av_scan_enabled(&db),
        )
    };

    let preview = preview_remote_zip_with_options(&trimmed, &headers_map, false, &client_opts)
        .await
        .map_err(|e| redact_proxy_secrets(&e.to_string(), client_opts.proxy.as_ref()))?;

    enforce_content_safety(&preview.url, None, referer.as_deref(), None)?;

    let archive_stem = derive_zip_archive_stem(&preview.url);
    let archive_root =
        build_safe_output_path(&effective_base_dir, &archive_stem).map_err(|e| e.to_string())?;

    let mut seen_indices = HashSet::new();
    let unique_indices: Vec<usize> = entry_indices
        .into_iter()
        .filter(|idx| seen_indices.insert(*idx))
        .collect();

    let mut report = ZipSelectiveExtractReport {
        extracted_count: 0,
        failed_count: 0,
        saved_paths: Vec::new(),
        errors: Vec::new(),
    };

    for idx in unique_indices {
        let Some(entry) = preview.entries.iter().find(|e| e.index == idx) else {
            report.failed_count += 1;
            report
                .errors
                .push(format!("ZIP entry index {idx} not found in archive."));
            continue;
        };

        if entry.is_dir || entry.is_encrypted {
            continue;
        }

        if let Err(err) = enforce_content_safety(
            &preview.url,
            None,
            referer.as_deref(),
            Some(&entry.safe_relative_path),
        ) {
            report.failed_count += 1;
            report
                .errors
                .push(format!("{}: {err}", entry.safe_relative_path));
            continue;
        }

        let dest_path = match resolve_zip_entry_destination_path(&archive_root, entry) {
            Ok(p) => p,
            Err(err) => {
                report.failed_count += 1;
                report
                    .errors
                    .push(format!("{}: {err}", entry.safe_relative_path));
                continue;
            }
        };

        let written_bytes = match download_remote_zip_entry_with_options(
            &preview.url,
            &headers_map,
            entry,
            &dest_path,
            referer.as_deref(),
            false,
            &client_opts,
        )
        .await
        {
            Ok(bytes) => bytes,
            Err(err) => {
                report.failed_count += 1;
                let clean = redact_proxy_secrets(&err.to_string(), client_opts.proxy.as_ref());
                report
                    .errors
                    .push(format!("{}: {clean}", entry.safe_relative_path));
                continue;
            }
        };

        if visual_nsfw_enabled && is_scannable_image_path(&dest_path) {
            if let Some(tools_base_dir) = default_tools_base_dir() {
                let scan_path = dest_path.clone();
                let outcome = tokio::task::spawn_blocking(move || {
                    scan_image_file_if_ready(&scan_path, &tools_base_dir)
                })
                .await
                .ok();
                if let Some(VisualScanOutcome::BlockedNsfw {
                    message_ar,
                    message_en,
                    ..
                }) = outcome
                {
                    let _ = std::fs::remove_file(&dest_path);
                    let bilingual_msg = format!("{message_en} | {message_ar}");
                    report.failed_count += 1;
                    report
                        .errors
                        .push(format!("{}: {bilingual_msg}", entry.safe_relative_path));
                    continue;
                }
            }
        }

        let final_name = dest_path
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| sanitize_filename(&entry.safe_relative_path));
        let total_i64 = i64::try_from(written_bytes).unwrap_or(i64::MAX);
        let category_id = infer_category_id(&final_name).or_else(|| Some("compressed".to_string()));
        let saved_str = dest_path.display().to_string();

        let inserted_id = match state.db.lock() {
            Ok(db) => match db.insert_download(&NewDownload {
                url: preview.url.clone(),
                final_url: Some(preview.url.clone()),
                page_url: referer.clone(),
                source_kind: DownloadSourceKind::Direct,
                title: Some(entry.safe_relative_path.clone()),
                filename: final_name,
                save_path: saved_str.clone(),
                category_id,
                queue_id: Some("main".to_string()),
                priority: 0,
                total_bytes: Some(total_i64),
                expected_size_estimated: false,
                etag: None,
                last_modified: None,
                supports_range: true,
                format_preset: None,
                format_selector: None,
                headers_json: None,
                ..Default::default()
            }) {
                Ok(dl_id) => {
                    let _ = db.update_download_progress_direct(dl_id, total_i64, Some(total_i64));
                    let _ = db.update_download_status(dl_id, DownloadStatus::Completed, None, None);
                    if av_enabled {
                        let _ = db.update_av_scan_result(dl_id, "pending", None);
                        let _ = app.emit(
                            "hmdm://av-scan-updated",
                            AvScanUpdatedPayload {
                                download_id: dl_id,
                                status: "pending".to_string(),
                                detail: None,
                            },
                        );
                    }
                    Some(dl_id)
                }
                Err(e) => {
                    report.errors.push(format!(
                        "{}: saved on disk, DB record error: {}",
                        entry.safe_relative_path,
                        redact_proxy_secrets(&e.to_string(), client_opts.proxy.as_ref())
                    ));
                    None
                }
            },
            Err(e) => {
                report.errors.push(format!(
                    "{}: saved on disk, DB lock error: {}",
                    entry.safe_relative_path,
                    redact_proxy_secrets(&e.to_string(), client_opts.proxy.as_ref())
                ));
                None
            }
        };

        if let Some(dl_id) = inserted_id {
            let _ = app.emit("hmdm://downloads-changed", dl_id);
            if av_enabled {
                let scan_app = app.clone();
                let scan_db = Arc::clone(&state.db);
                let scan_path = dest_path.clone();
                tauri::async_runtime::spawn(async move {
                    let res = scan_file_with_defender(&scan_path).await;
                    let (status_str, detail) = match res {
                        AvScanOutcome::Clean => ("clean", None),
                        AvScanOutcome::ThreatDetected { detail } => {
                            ("threat_detected", Some(detail))
                        }
                        AvScanOutcome::Skipped { reason } => ("skipped", Some(reason)),
                        AvScanOutcome::Error { detail } => ("error", Some(detail)),
                    };
                    if let Ok(guard) = scan_db.lock() {
                        let _ = guard.update_av_scan_result(dl_id, status_str, detail.as_deref());
                    }
                    let _ = scan_app.emit(
                        "hmdm://av-scan-updated",
                        AvScanUpdatedPayload {
                            download_id: dl_id,
                            status: status_str.to_string(),
                            detail,
                        },
                    );
                });
            }
        }

        report.extracted_count += 1;
        report.saved_paths.push(saved_str);
    }

    Ok(report)
}

#[tauri::command]
fn get_visual_nsfw_status() -> Result<VisualNsfwStatus, String> {
    let base_dir = default_tools_base_dir()
        .ok_or_else(|| "Unable to resolve managed tools directory".to_string())?;
    Ok(inspect_visual_nsfw_status(&base_dir))
}

#[tauri::command]
async fn install_visual_nsfw_model() -> Result<VisualNsfwStatus, String> {
    let base_dir = default_tools_base_dir()
        .ok_or_else(|| "Unable to resolve managed tools directory".to_string())?;
    ensure_visual_nsfw_assets_installed(&base_dir)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn take_pending_page_links(state: tauri::State<'_, AppState>) -> Option<OpenPageLinksPayload> {
    state
        .pending_page_links
        .lock()
        .ok()
        .and_then(|mut g| g.take())
}

#[tauri::command]
fn refresh_download_link(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    id: i64,
    new_url: String,
) -> Result<(), String> {
    enforce_content_safety(new_url.trim(), None, None, None)?;
    let parsed = validate_download_url(new_url.trim()).map_err(|e| e.to_string())?;
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let exists = db.get_download(id).map_err(|e| e.to_string())?.is_some();
        if !exists {
            return Err("Download entry not found".to_string());
        }
        db.refresh_download_link(id, parsed.as_str(), None)
            .map_err(|e| e.to_string())?;
    }
    if let Ok(mut refreshed) = state.refresh_resume_ids.lock() {
        refreshed.insert(id);
    }
    let _ = app.emit("hmdm://downloads-changed", id);
    spawn_download_job(&app, id, Vec::new());
    Ok(())
}

#[tauri::command]
fn set_download_post_action(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    id: i64,
    action: Option<String>,
) -> Result<(), String> {
    let normalized = action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
        .map(|s| PostAction::from_str_opt(Some(s)).as_str());
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.update_download_post_action(id, normalized)
            .map_err(|e| e.to_string())?;
    }
    let _ = app.emit("hmdm://downloads-changed", id);
    Ok(())
}

#[tauri::command]
fn abort_scheduled_shutdown() -> Result<(), String> {
    abort_system_shutdown()
}

#[tauri::command]
async fn open_external_url(url: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || toast::open_external_url(&url))
        .await
        .map_err(|e| format!("Open URL task failed: {e}"))?
}

#[tauri::command]
async fn open_path_in_explorer(path: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || toast::reveal_in_explorer(Path::new(path.trim())))
        .await
        .map_err(|e| format!("Reveal path task failed: {e}"))?
}

#[tauri::command]
async fn run_media_tool(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    input_path: String,
    mode: String,
    preset: String,
) -> Result<String, String> {
    let input = PathBuf::from(input_path.trim());
    if !input.is_file() {
        return Err(format!("Input media file not found: {}", input.display()));
    }

    let db_arc = Arc::clone(&state.db);
    let ffmpeg_exe = ensure_tool_ready(&app, &db_arc, "ffmpeg").await?;
    let (args, output_path) = parse_media_tool_spec(&mode, &preset, &input)?;

    let ffprobe_exe = ffmpeg_exe.with_file_name("ffprobe.exe");
    let total_duration_secs = if ffprobe_exe.is_file() {
        probe_media_codecs(&ffprobe_exe, &input)
            .await
            .ok()
            .and_then(|info| info.duration_secs)
    } else {
        None
    };

    let job_num = state.next_media_job_id.fetch_add(1, Ordering::SeqCst);
    let job_id = format!("media-{job_num}");
    let task_job_id = job_id.clone();
    let app_handle = app.clone();

    tauri::async_runtime::spawn(async move {
        let _ = app_handle.emit(
            "hmdm://media-tool-progress",
            MediaToolProgressPayload {
                job_id: task_job_id.clone(),
                percent: 0.0,
                status: "running".to_string(),
                output_path: None,
                error: None,
            },
        );

        let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<f64>();
        let (_cancel_tx, cancel_rx) = watch::channel(false);
        let prog_app = app_handle.clone();
        let prog_job_id = task_job_id.clone();
        let forwarder = tokio::spawn(async move {
            let mut last_emit = Instant::now() - PROGRESS_EMIT_INTERVAL;
            while let Some(pct) = prog_rx.recv().await {
                if pct >= 100.0 || last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
                    last_emit = Instant::now();
                    let _ = prog_app.emit(
                        "hmdm://media-tool-progress",
                        MediaToolProgressPayload {
                            job_id: prog_job_id.clone(),
                            percent: pct.clamp(0.0, 99.9),
                            status: "running".to_string(),
                            output_path: None,
                            error: None,
                        },
                    );
                }
            }
        });

        let res = run_ffmpeg_tool(
            &ffmpeg_exe,
            &args,
            total_duration_secs,
            Some(prog_tx),
            cancel_rx,
        )
        .await;
        let _ = forwarder.await;

        match res {
            Ok(()) => {
                let _ = app_handle.emit(
                    "hmdm://media-tool-progress",
                    MediaToolProgressPayload {
                        job_id: task_job_id,
                        percent: 100.0,
                        status: "completed".to_string(),
                        output_path: Some(output_path.display().to_string()),
                        error: None,
                    },
                );
            }
            Err(err) => {
                let _ = app_handle.emit(
                    "hmdm://media-tool-progress",
                    MediaToolProgressPayload {
                        job_id: task_job_id,
                        percent: 0.0,
                        status: "failed".to_string(),
                        output_path: None,
                        error: Some(err.to_string()),
                    },
                );
            }
        }
    });

    Ok(job_id)
}

fn compute_mini_window_position(
    work_x: f64,
    work_y: f64,
    work_w: f64,
    work_h: f64,
    win_w: f64,
    win_h: f64,
    margin: f64,
) -> (f64, f64) {
    let min_x = work_x + margin;
    let min_y = work_y + margin;
    let x = (work_x + work_w - win_w - margin).max(min_x);
    let y = (work_y + work_h - win_h - margin).max(min_y);
    (x, y)
}

#[tauri::command]
async fn show_main_window(app: AppHandle) {
    let _ = tokio::task::spawn_blocking(move || {
        show_or_create_main_window(&app);
    })
    .await;
}

#[tauri::command]
async fn toggle_mini_window(app: AppHandle) -> Result<bool, String> {
    if let Some(mini) = app.get_webview_window("mini") {
        let _ = mini.close();
        let _ = app.emit("hmdm://mini-window-changed", false);
        return Ok(false);
    }

    let win_w = 360.0;
    let win_h = 134.0;
    let margin = 18.0;

    let app_for_build = app.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let (pos_x, pos_y) = app_for_build
            .primary_monitor()
            .ok()
            .flatten()
            .map(|m| {
                let scale = if m.scale_factor() > 0.0 {
                    m.scale_factor()
                } else {
                    1.0
                };
                let wa = m.work_area();
                compute_mini_window_position(
                    f64::from(wa.position.x) / scale,
                    f64::from(wa.position.y) / scale,
                    f64::from(wa.size.width) / scale,
                    f64::from(wa.size.height) / scale,
                    win_w,
                    win_h,
                    margin,
                )
            })
            .unwrap_or((900.0, 580.0));

        WebviewWindowBuilder::new(
            &app_for_build,
            "mini",
            tauri::WebviewUrl::App("index.html?view=mini".into()),
        )
        .title("HMDM Mini")
        .inner_size(win_w, win_h)
        .position(pos_x, pos_y)
        .resizable(false)
        .decorations(false)
        .shadow(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .background_color(tauri::window::Color(20, 21, 26, 255))
        .build()
        .map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| format!("Mini window task failed: {e}"))??;

    // Fallback reveal in case frontend mount callback is delayed.
    let app_for_reveal = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(700)).await;
        if let Some(mini) = app_for_reveal.get_webview_window("mini") {
            if !mini.is_visible().unwrap_or(true) {
                let _ = mini.show();
            }
        }
    });

    let _ = app.emit("hmdm://mini-window-changed", true);
    Ok(true)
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
            let err_msg = d
                .download
                .error_message
                .as_deref()
                .map(|m| redact_proxy_secrets(&redact_log_line(m), None));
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

    let proxy_cfg = read_active_proxy_config(db);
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
            "proxy_mode": proxy_cfg.mode,
            "enable_http2": is_http2_enabled(db),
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
    let db_arc = Arc::clone(&state.db);
    let client_opts = db_arc
        .lock()
        .map(|db| read_active_http_client_options(&db))
        .unwrap_or_default();
    let client = build_platform_http_client_with_options(&client_opts)
        .map_err(|e| redact_proxy_secrets(&e.to_string(), client_opts.proxy.as_ref()))?;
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
    let client_opts = db_arc
        .lock()
        .map(|db| read_active_http_client_options(&db))
        .unwrap_or_default();
    let client = build_platform_http_client_with_options(&client_opts).ok()?;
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
    peers_live: Option<usize>,
    upload_speed_bps: Option<f64>,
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
                peers_live: snap.peers_live,
                upload_speed_bps: snap.upload_speed_bps,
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

async fn check_and_enforce_visual_nsfw(
    app: &AppHandle,
    db_arc: &Arc<Mutex<Database>>,
    rec: &DownloadRecord,
) -> Option<String> {
    let final_path = PathBuf::from(&rec.save_path);
    if !is_scannable_image_path(&final_path) {
        return None;
    }
    let enabled = db_arc
        .lock()
        .ok()
        .is_some_and(|g| is_visual_nsfw_filter_enabled(&g));
    if !enabled {
        return None;
    }
    let tools_base_dir = default_tools_base_dir()?;
    let scan_path = final_path.clone();
    let outcome =
        tokio::task::spawn_blocking(move || scan_image_file_if_ready(&scan_path, &tools_base_dir))
            .await
            .ok()?;

    if let VisualScanOutcome::BlockedNsfw {
        message_ar,
        message_en,
        ..
    } = outcome
    {
        let _ = std::fs::remove_file(&final_path);
        let bilingual_msg = format!("{message_en} | {message_ar}");
        let lang = if let Ok(guard) = db_arc.lock() {
            let _ = guard.update_download_status(
                rec.id,
                DownloadStatus::Failed,
                Some("CONTENT_SAFETY_VISUAL_NSFW"),
                Some(&bilingual_msg),
            );
            emit_status_snapshot(app, &guard, rec.id, ProgressSnapshot::default());
            current_ui_lang(&guard)
        } else {
            "en".to_string()
        };
        emit_download_upserted(app, db_arc, rec.id);
        let _ = app.emit("hmdm://downloads-changed", rec.id);
        let (toast_title, toast_body) = if lang == "ar" {
            ("درع الأمان البصري — HMDM", message_ar.as_str())
        } else {
            ("Visual Safety Shield — HMDM", message_en.as_str())
        };
        let _ = toast::show_alert_toast(toast_title, toast_body);
        return Some(bilingual_msg);
    }
    None
}

fn decrypt_headers_map(db: &Database, download_id: i64) -> BTreeMap<String, String> {
    if let Ok(Some(raw)) = db.decrypt_download_headers(download_id) {
        if let Ok(map) = serde_json::from_str::<BTreeMap<String, String>>(&raw) {
            return map;
        }
    }
    BTreeMap::new()
}

fn filter_cookies_for_url(cookies: &[IpcCookie], target_url: &str) -> Vec<IpcCookie> {
    cookies
        .iter()
        .filter(|c| {
            !c.name.trim().is_empty()
                && cookie_matches_url(
                    &c.domain,
                    &c.path,
                    c.secure,
                    c.include_subdomains,
                    target_url,
                )
        })
        .cloned()
        .collect()
}

fn is_safe_torrent_dir_to_remove(candidate: &Path, protected_dirs: &[PathBuf]) -> bool {
    let norm = |p: &Path| {
        std::fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_ascii_lowercase()
    };
    let cand = norm(candidate);
    if cand.is_empty() || cand.len() <= 3 {
        return false;
    }
    // Must be strictly deeper than every protected download root (never equal or an ancestor).
    !protected_dirs.iter().any(|root| {
        let r = norm(root);
        !r.is_empty() && (cand == r || r.starts_with(&format!("{cand}\\")))
    })
}

fn build_probe_cache_key(url: &str, filtered_cookies: &[IpcCookie]) -> String {
    let mut pairs: Vec<String> = filtered_cookies
        .iter()
        .map(|c| format!("{}={}", c.name.trim(), c.value.trim()))
        .collect();
    pairs.sort();
    let material = format!("{}\n{}", url.trim(), pairs.join(";"));
    sha256_hex(material.as_bytes())
}

fn netscape_cookies_from_ipc(
    cookies: &[IpcCookie],
    headers: &BTreeMap<String, String>,
    url: &str,
) -> Vec<NetscapeCookie> {
    if is_account_lock_site(url) {
        return Vec::new();
    }
    let matched = filter_cookies_for_url(cookies, url);
    if !matched.is_empty() {
        return matched
            .into_iter()
            .map(|c| NetscapeCookie {
                domain: c.domain,
                include_subdomains: c.include_subdomains,
                path: c.path,
                secure: c.secure,
                expires_at: c.expires_at,
                name: c.name,
                value: c.value,
            })
            .collect();
    }

    // Never rewrite cross-domain merged cookies onto another host; only parse a stored
    // Cookie header when it was already captured for this exact non-lock URL host.
    let _ = headers;
    Vec::new()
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
    let protect_account = is_account_lock_site(&rec.url);
    let netscape = if protect_account {
        Vec::new()
    } else {
        netscape_cookies_from_ipc(cookies, &raw_headers, &rec.url)
    };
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
        let _cookie_guard = if !protect_account && use_cookies_file && !netscape.is_empty() {
            // H2: Always store ephemeral Netscape cookie jars in OS temp dir (never synced Downloads).
            Some(
                TempCookiesFile::create_in(&std::env::temp_dir(), &netscape)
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

        let proxy_cfg = db_arc
            .lock()
            .map(|g| read_active_proxy_config(&g))
            .unwrap_or_default();

        let started_at = SystemTime::now();
        let (job_guard, mut child) = spawn_yt_dlp_with_proxy(&spec, &yt_dlp_exe, Some(&proxy_cfg))
            .map_err(|e| {
                (
                    DownloadStatus::Failed,
                    "SIDECAR_SPAWN",
                    redact_proxy_secrets(&e.to_string(), Some(&proxy_cfg)),
                )
            })?;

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
                                last_line_err =
                                    redact_proxy_secrets(&redact_log_line(&line), Some(&proxy_cfg));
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

    let proxy_cfg = db_arc
        .lock()
        .map(|g| read_active_proxy_config(&g))
        .unwrap_or_default();

    let started_at = SystemTime::now();
    let (job_guard, mut child) = spawn_m3u8dl_with_proxy(&spec, &m3u8_exe, Some(&proxy_cfg))
        .map_err(|e| {
            (
                DownloadStatus::Failed,
                "SIDECAR_SPAWN",
                redact_proxy_secrets(&e.to_string(), Some(&proxy_cfg)),
            )
        })?;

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

    let (max_connections, speed_limit_bps, mut headers, client_opts) = {
        let guard = db_arc.lock().map_err(|_| {
            (
                DownloadStatus::Failed,
                "DB_ERROR",
                "db lock poisoned".into(),
            )
        })?;
        let _ = guard.update_download_status(rec.id, DownloadStatus::Downloading, None, None);
        emit_status_snapshot(app, &guard, rec.id, ProgressSnapshot::default());
        let (default_conns, global_limit) = read_http_settings(&guard);
        let opts = read_active_http_client_options(&guard);
        let mut db_headers = decrypt_headers_map(&guard, rec.id)
            .into_iter()
            .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
            .collect::<BTreeMap<String, String>>();
        let site_rule = match_site_rule_for_download(&guard, &rec.url, rec.page_url.as_deref());
        let (conns, limit) = resolve_http_job_site_overrides(
            default_conns,
            global_limit,
            rec.max_connections_override,
            site_rule.as_ref(),
            &rec.url,
            &mut db_headers,
        );
        (conns, limit, db_headers, opts)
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
                            ..Default::default()
                        },
                    );
                }
            }
        }
    });

    let res = run_fast_video_download_with_options(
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
        &client_opts,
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

async fn execute_torrent_worker(
    app: &AppHandle,
    db_arc: &Arc<Mutex<Database>>,
    torrent_manager: &Arc<TorrentManager>,
    rec: &DownloadRecord,
    cancel_rx: &watch::Receiver<bool>,
) -> Result<(), (DownloadStatus, &'static str, String)> {
    let client_opts = db_arc
        .lock()
        .map(|g| read_active_http_client_options(&g))
        .unwrap_or_default();
    let source = resolve_torrent_source(&rec.url, &client_opts)
        .await
        .map_err(|e| (DownloadStatus::Failed, "TORRENT_SOURCE_ERROR", e))?;

    let save_path = PathBuf::from(&rec.save_path);
    let save_dir = if save_path.is_dir() {
        save_path.clone()
    } else {
        save_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    };
    std::fs::create_dir_all(&save_dir)
        .map_err(|e| (DownloadStatus::Failed, "IO_ERROR", e.to_string()))?;

    let _sleep_guard = SleepInhibitorGuard::acquire()
        .map_err(|e| (DownloadStatus::Failed, "PREFLIGHT_FAILED", e.to_string()))?;

    let selected_indices: Option<Vec<usize>> = rec
        .torrent_selected_files_json
        .as_deref()
        .and_then(|raw| serde_json::from_str::<Vec<usize>>(raw).ok())
        .filter(|v| !v.is_empty());
    let stop_seeding = rec.torrent_stop_seeding;

    if let Ok(guard) = db_arc.lock() {
        let _ = guard.update_download_status(rec.id, DownloadStatus::Downloading, None, None);
        emit_status_snapshot(app, &guard, rec.id, ProgressSnapshot::default());
    }

    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<TorrentProgressEvent>();
    let app_for_prog = app.clone();
    let db_for_prog = Arc::clone(db_arc);
    let selected_json_clone = rec.torrent_selected_files_json.clone();
    let forwarder = tokio::spawn(async move {
        let mut last_emit = Instant::now() - PROGRESS_EMIT_INTERVAL;
        let mut hash_saved = false;
        while let Some(evt) = prog_rx.recv().await {
            if evt.finished || last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
                last_emit = Instant::now();
                let remaining = evt.total_bytes.saturating_sub(evt.downloaded_bytes);
                let eta = if evt.finished {
                    Some(0)
                } else if evt.download_speed_bps > 1.0 {
                    Some((remaining as f64 / evt.download_speed_bps).ceil() as u64)
                } else {
                    None
                };
                if let Ok(guard) = db_for_prog.lock() {
                    if !hash_saved && !evt.info_hash.is_empty() {
                        let _ = guard.update_download_torrent_meta(
                            evt.download_id,
                            &evt.info_hash,
                            selected_json_clone.as_deref(),
                            stop_seeding,
                        );
                        hash_saved = true;
                    }
                    let _ = guard.update_download_progress_direct(
                        evt.download_id,
                        evt.downloaded_bytes as i64,
                        (evt.total_bytes > 0).then_some(evt.total_bytes as i64),
                    );
                    emit_status_snapshot(
                        &app_for_prog,
                        &guard,
                        evt.download_id,
                        ProgressSnapshot {
                            speed: Some(evt.download_speed_bps),
                            eta,
                            peers_live: Some(evt.peers_live),
                            upload_speed_bps: Some(evt.upload_speed_bps),
                            ..Default::default()
                        },
                    );
                }
            }
        }
    });

    let res = torrent_manager
        .start_torrent(
            rec.id,
            source,
            save_dir.clone(),
            selected_indices,
            stop_seeding,
            prog_tx,
            cancel_rx.clone(),
        )
        .await;
    let _ = forwarder.await;

    match res {
        Ok(probe_info) => {
            // C2: Always resolve inside the torrent's dedicated isolated subfolder — never shared Downloads root.
            let isolated_dir = probe_info
                .output_dir
                .clone()
                .unwrap_or_else(|| save_dir.join(sanitize_filename(&probe_info.name)));
            let resolved_path = if probe_info.files.len() == 1 {
                let candidate = isolated_dir.join(&probe_info.files[0].path);
                if candidate.is_file() {
                    candidate
                } else {
                    isolated_dir.join(&probe_info.name)
                }
            } else {
                isolated_dir
            };

            if resolved_path.is_file() {
                let motw_url = if validate_download_url(&rec.url).is_ok() {
                    rec.url.clone()
                } else if let Some(ref page) = rec.page_url {
                    if validate_download_url(page).is_ok() {
                        page.clone()
                    } else {
                        format!("https://bittorrent.invalid/{}", probe_info.info_hash)
                    }
                } else {
                    format!("https://bittorrent.invalid/{}", probe_info.info_hash)
                };
                let _ = apply_mark_of_the_web(&resolved_path, &motw_url, rec.page_url.as_deref());
            }

            if let Ok(guard) = db_arc.lock() {
                let final_name = sanitize_filename(&probe_info.name);
                let total_i64 = i64::try_from(probe_info.total_bytes).ok();
                let _ = guard.update_download_torrent_meta(
                    rec.id,
                    &probe_info.info_hash,
                    rec.torrent_selected_files_json.as_deref(),
                    stop_seeding,
                );
                let _ = guard.update_download_metadata(
                    rec.id,
                    None,
                    &final_name,
                    &resolved_path.display().to_string(),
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
        Err(TorrentError::Paused) => Err((DownloadStatus::Paused, "PAUSED", String::new())),
        Err(err) => Err((DownloadStatus::Failed, "TORRENT_ERROR", err.to_string())),
    }
}

fn spawn_download_job(app: &AppHandle, download_id: i64, cookies: Vec<IpcCookie>) {
    let state = app.state::<AppState>();
    let db_arc = Arc::clone(&state.db);
    let active_jobs_arc = Arc::clone(&state.active_jobs);
    let fast_video_plans_arc = Arc::clone(&state.fast_video_plans);
    let torrent_manager_arc = Arc::clone(&state.torrent_manager);
    let refresh_resume_ids_arc = Arc::clone(&state.refresh_resume_ids);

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
                let maybe_plan = fast_video_plans_arc
                    .lock()
                    .ok()
                    .and_then(|m| m.get(&download_id).cloned());
                let paired_res = if let Some(plan) = maybe_plan {
                    match execute_fast_video_worker(&app_handle, &db_arc, &rec, plan, &cancel_rx)
                        .await
                    {
                        Ok(()) => {
                            if let Ok(mut map) = fast_video_plans_arc.lock() {
                                map.remove(&download_id);
                            }
                            Some(Ok(()))
                        }
                        Err((DownloadStatus::Paused, c, m)) => {
                            Some(Err((DownloadStatus::Paused, c, m)))
                        }
                        Err(_) => {
                            if let Ok(mut map) = fast_video_plans_arc.lock() {
                                map.remove(&download_id);
                            }
                            if let Ok(guard) = db_arc.lock() {
                                let _ = guard.clear_segments(download_id);
                            }
                            None
                        }
                    }
                } else {
                    None
                };

                if let Some(res) = paired_res {
                    res
                } else {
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
                                            ..Default::default()
                                        },
                                    );
                                }
                            }
                        }
                    });

                    let (
                        default_conns,
                        global_speed_limit_bps,
                        debrid_timeout_secs,
                        mut headers,
                        proxy_cfg,
                        enable_http2,
                        site_rule,
                    ) = db_arc
                        .lock()
                        .map(|guard| {
                            let (conns, limit) = read_http_settings(&guard);
                            let timeout = read_debrid_timeout_secs(&guard);
                            let hdrs = decrypt_headers_map(&guard, rec.id);
                            let proxy = read_active_proxy_config(&guard);
                            let h2 = is_http2_enabled(&guard);
                            let rule = match_site_rule_for_download(
                                &guard,
                                &rec.url,
                                rec.page_url.as_deref(),
                            );
                            (conns, limit, timeout, hdrs, proxy, h2, rule)
                        })
                        .unwrap_or_else(|_| {
                            (
                                16,
                                None,
                                120,
                                BTreeMap::new(),
                                ProxyConfig::default(),
                                false,
                                None,
                            )
                        });
                    let (max_connections, speed_limit_bps) = resolve_http_job_site_overrides(
                        default_conns,
                        global_speed_limit_bps,
                        rec.max_connections_override,
                        site_rule.as_ref(),
                        &rec.url,
                        &mut headers,
                    );
                    let refresh_resume = refresh_resume_ids_arc
                        .lock()
                        .ok()
                        .is_some_and(|mut set| set.remove(&download_id));

                    if let Some(ref page) = rec.page_url {
                        if !headers.keys().any(|k| k.eq_ignore_ascii_case("referer")) {
                            headers.insert("Referer".to_string(), page.clone());
                        }
                    }
                    if is_account_lock_site(&rec.url) {
                        headers.retain(|k, _| {
                            matches!(
                                k.trim().to_ascii_lowercase().as_str(),
                                "user-agent" | "referer" | "accept-language"
                            )
                        });
                    } else if !cookies.is_empty()
                        && !headers.keys().any(|k| k.eq_ignore_ascii_case("cookie"))
                    {
                        let filtered_cookies = filter_cookies_for_url(&cookies, &rec.url);
                        let cookie_pair: String = filtered_cookies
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
                            response_header_timeout: Duration::from_secs(debrid_timeout_secs),
                            refresh_resume,
                            proxy: Some(proxy_cfg.clone()),
                            enable_http2,
                            ..HttpEngineConfig::default()
                        },
                        cancel_rx.clone(),
                        Some(prog_tx),
                    )
                    .await;
                    let _ = forwarder.await;

                    match http_res {
                        Ok(outcome) => {
                            if outcome.peak_workers_used > 0 {
                                if let Ok(db_guard) = db_arc.lock() {
                                    let _ = db_guard.set_setting_json(
                                        "last_used_connections",
                                        &serde_json::json!(outcome.peak_workers_used),
                                    );
                                }
                            }
                            emit_download_upserted(&app_handle, &db_arc, download_id);
                            Ok(())
                        }
                        Err(HttpEngineError::ContentSafetyBlocked(reason)) => {
                            Err((DownloadStatus::Failed, "CONTENT_SAFETY_BLOCKED", reason))
                        }
                        Err(HttpEngineError::Paused) => {
                            Err((DownloadStatus::Paused, "PAUSED", String::new()))
                        }
                        Err(HttpEngineError::PermanentHttp {
                            status: 404,
                            reason,
                            downloaded_zero: true,
                        }) => Err((
                            DownloadStatus::Failed,
                            "ONE_TIME_LINK_404",
                            format!("HTTP 404: {reason}"),
                        )),
                        Err(HttpEngineError::PermanentHttp {
                            status: 410,
                            reason,
                            downloaded_zero: true,
                        }) => Err((
                            DownloadStatus::Failed,
                            "ONE_TIME_LINK_410",
                            format!("HTTP 410: {reason}"),
                        )),
                        Err(HttpEngineError::PermanentHttp { status, reason, .. }) => Err((
                            DownloadStatus::Failed,
                            "HTTP_PERMANENT",
                            format!("HTTP {status}: {reason}"),
                        )),
                        Err(HttpEngineError::RefreshContentMismatch { reason }) => {
                            Err((DownloadStatus::NeedsRefresh, "REFRESH_MISMATCH", reason))
                        }
                        Err(HttpEngineError::BlockedOrExpired { status, reason }) => {
                            if rec.downloaded_bytes == 0
                                && resolve_verified_tool(&db_arc, "yt-dlp").is_ok()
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
                        Err(err) => Err((
                            DownloadStatus::Failed,
                            "HTTP_ERROR",
                            redact_proxy_secrets(&err.to_string(), Some(&proxy_cfg)),
                        )),
                    }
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
                        let (raw_headers, proxy_cfg) = db_arc
                            .lock()
                            .map(|g| {
                                (
                                    decrypt_headers_map(&g, rec.id),
                                    read_active_proxy_config(&g),
                                )
                            })
                            .unwrap_or_else(|_| (BTreeMap::new(), ProxyConfig::default()));
                        let protect_account = is_account_lock_site(&rec.url);
                        let netscape = if protect_account {
                            Vec::new()
                        } else {
                            netscape_cookies_from_ipc(&cookies, &raw_headers, &rec.url)
                        };
                        let clean_headers: BTreeMap<String, String> = raw_headers
                            .into_iter()
                            .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
                            .collect();
                        let temp_dir = std::env::temp_dir();
                        let cookie_guard = if !protect_account && !netscape.is_empty() {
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
                            res = probe_yt_dlp_formats_with_proxy(
                                &rec.url,
                                &deno_exe,
                                &yt_exe,
                                cookie_guard.as_ref().map(|c| c.path()),
                                &clean_headers,
                                None,
                                Some(&proxy_cfg),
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
            EngineRoute::Torrent => {
                execute_torrent_worker(&app_handle, &db_arc, &torrent_manager_arc, &rec, &cancel_rx)
                    .await
            }
        };

        let visual_nsfw_blocked = if outcome.is_ok() {
            let maybe_rec = db_arc
                .lock()
                .ok()
                .and_then(|g| g.get_download(download_id).ok().flatten());
            if let Some(dl_rec) = maybe_rec {
                check_and_enforce_visual_nsfw(&app_handle, &db_arc, &dl_rec)
                    .await
                    .is_some()
            } else {
                false
            }
        } else {
            false
        };

        let completed_post: Option<(DownloadRecord, bool)> = if visual_nsfw_blocked {
            if let Ok(mut map) = fast_video_plans_arc.lock() {
                map.remove(&download_id);
            }
            None
        } else if let Ok(guard) = db_arc.lock() {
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
                        let av_enabled = is_av_scan_enabled(&guard);
                        if av_enabled {
                            let _ = guard.update_av_scan_result(download_id, "pending", None);
                            let _ = app_handle.emit(
                                "hmdm://av-scan-updated",
                                AvScanUpdatedPayload {
                                    download_id,
                                    status: "pending".to_string(),
                                    detail: None,
                                },
                            );
                        }
                        Some((updated, av_enabled))
                    } else {
                        None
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
                    None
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
                    None
                }
            }
        } else {
            None
        };

        if let Some((completed_rec, av_enabled)) = completed_post {
            if av_enabled {
                let scan_app = app_handle.clone();
                let scan_db = Arc::clone(&db_arc);
                let scan_path = PathBuf::from(&completed_rec.save_path);
                tauri::async_runtime::spawn(async move {
                    let outcome = scan_file_with_defender(&scan_path).await;
                    let (status_str, detail) = match outcome {
                        AvScanOutcome::Clean => ("clean", None),
                        AvScanOutcome::ThreatDetected { detail } => {
                            ("threat_detected", Some(detail))
                        }
                        AvScanOutcome::Skipped { reason } => ("skipped", Some(reason)),
                        AvScanOutcome::Error { detail } => ("error", Some(detail)),
                    };
                    if let Ok(db) = scan_db.lock() {
                        let _ =
                            db.update_av_scan_result(download_id, status_str, detail.as_deref());
                    }
                    let _ = scan_app.emit(
                        "hmdm://av-scan-updated",
                        AvScanUpdatedPayload {
                            download_id,
                            status: status_str.to_string(),
                            detail,
                        },
                    );
                });
            }

            let action = PostAction::from_str_opt(completed_rec.post_action.as_deref());
            match action {
                PostAction::None => {}
                PostAction::OpenFile => {
                    let _ = toast::open_file_default_app(Path::new(&completed_rec.save_path));
                }
                PostAction::OpenFolder => {
                    let _ = toast::reveal_in_explorer(Path::new(&completed_rec.save_path));
                }
                PostAction::Lock | PostAction::Sleep | PostAction::Hibernate => {
                    let _ = execute_system_power_action(action, 0);
                }
                PostAction::Shutdown => {
                    if execute_system_power_action(PostAction::Shutdown, 30).is_ok() {
                        let _ = app_handle.emit(
                            "hmdm://shutdown-countdown",
                            ShutdownCountdownPayload {
                                seconds: 30,
                                reason: completed_rec.filename.clone(),
                            },
                        );
                    }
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
        Some(path) => match Database::open_or_recover(&path) {
            Ok((db, None)) => db,
            Ok((db, Some(bak))) => {
                eprintln!(
                    "HMDM recovered corrupted SQLite DB ({}); backup saved to {}",
                    path.display(),
                    bak.display()
                );
                db
            }
            Err(err) => {
                eprintln!(
                    "HMDM SQLite open/recover failed ({}): {err}",
                    path.display()
                );
                Database::open_in_memory().expect("in-memory SQLite DB")
            }
        },
        None => Database::open_in_memory().expect("in-memory SQLite DB"),
    };
    let db_arc = Arc::new(Mutex::new(db));
    let client_opts = db_arc
        .lock()
        .map(|g| read_active_http_client_options(&g))
        .unwrap_or_default();
    let client = match build_platform_http_client_with_options(&client_opts) {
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

async fn handle_ipc_request(app_handle: AppHandle, req: IpcRequest) -> IpcResponse {
    match req {
        IpcRequest::Ping => IpcResponse::Pong,
        IpcRequest::ShowMain => {
            let h = app_handle.clone();
            tauri::async_runtime::spawn_blocking(move || {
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
            tauri::async_runtime::spawn_blocking(move || {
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
            audio_url,
            page_url,
            title,
            filename,
            source_kind,
            format_preset,
            format_selector,
            headers,
            cookies,
            subtitles,
            one_click,
        } => {
            let state = app_handle.state::<AppState>();
            let url = strip_meta_byte_range_params(&url);
            let audio_url = audio_url.map(|a| strip_meta_byte_range_params(&a));
            let clean_filename = derive_meta_media_filename(&url, page_url.as_deref(), filename);
            if let Err(err) = enforce_content_safety(
                &url,
                page_url.as_deref(),
                header_referer(&headers),
                clean_filename.as_deref(),
            ) {
                return IpcResponse::Error { message: err };
            }
            if let Some(aud) = audio_url.as_deref().filter(|s| !s.trim().is_empty()) {
                if let Err(err) =
                    enforce_content_safety(aud, page_url.as_deref(), header_referer(&headers), None)
                {
                    return IpcResponse::Error { message: err };
                }
            }
            let plan_headers: BTreeMap<String, String> = headers
                .iter()
                .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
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
                        filename: clean_filename,
                        source_kind,
                        queue_id: None,
                        format_preset,
                        format_selector,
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
                    if let Some(aud) = audio_url
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        if validate_download_url(aud).is_ok() {
                            if let Ok(mut plans) = state.fast_video_plans.lock() {
                                plans.insert(
                                    dl_id,
                                    FastVideoPlan {
                                        video_url: inserted.download.url.clone(),
                                        audio_url: Some(aud.to_string()),
                                        headers: plan_headers,
                                    },
                                );
                            }
                        }
                    }
                    emit_download_upserted(&app_handle, &state.db, dl_id);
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
                        tauri::async_runtime::spawn_blocking(move || {
                            show_or_create_main_window(&h);
                            let _ = h.emit("hmdm://open-download-dialog", &dialog_payload);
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
        IpcRequest::SaveBlobChunk {
            transfer_id,
            seq,
            is_last,
            data_base64,
            filename,
            mime_type,
            page_url,
            title,
            category_hint,
        } => {
            let state = app_handle.state::<AppState>();
            if let Err(err) = enforce_content_safety(
                page_url.as_deref().unwrap_or(""),
                page_url.as_deref(),
                None,
                filename.as_deref(),
            ) {
                return IpcResponse::Error { message: err };
            }
            let db_arc = Arc::clone(&state.db);
            let transfers_arc = Arc::clone(&state.blob_transfers);
            let params = BlobChunkParams {
                transfer_id,
                seq,
                is_last,
                data_base64,
                filename,
                mime_type,
                page_url,
                title,
                category_hint,
            };
            let outcome = tokio::task::spawn_blocking(move || {
                process_blob_chunk(&db_arc, &transfers_arc, None, params)
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r);

            match outcome {
                Ok(BlobChunkOutcome::Ack {
                    transfer_id,
                    seq,
                    received_bytes,
                }) => IpcResponse::BlobChunkAck {
                    transfer_id,
                    seq,
                    received_bytes,
                },
                Ok(BlobChunkOutcome::Completed { download }) => {
                    let dl_id = download.id;
                    if let Some(blocked_msg) =
                        check_and_enforce_visual_nsfw(&app_handle, &state.db, &download).await
                    {
                        return IpcResponse::Error {
                            message: blocked_msg,
                        };
                    }
                    let _ = app_handle.emit("hmdm://downloads-changed", dl_id);
                    if let Ok(db) = state.db.lock() {
                        notify_completion(&app_handle, &db, &download);
                        let av_enabled = is_av_scan_enabled(&db);
                        if av_enabled {
                            let _ = db.update_av_scan_result(dl_id, "pending", None);
                            let _ = app_handle.emit(
                                "hmdm://av-scan-updated",
                                AvScanUpdatedPayload {
                                    download_id: dl_id,
                                    status: "pending".to_string(),
                                    detail: None,
                                },
                            );
                            let scan_app = app_handle.clone();
                            let scan_db = Arc::clone(&state.db);
                            let scan_path = PathBuf::from(&download.save_path);
                            tauri::async_runtime::spawn(async move {
                                let res = scan_file_with_defender(&scan_path).await;
                                let (status_str, detail) = match res {
                                    AvScanOutcome::Clean => ("clean", None),
                                    AvScanOutcome::ThreatDetected { detail } => {
                                        ("threat_detected", Some(detail))
                                    }
                                    AvScanOutcome::Skipped { reason } => ("skipped", Some(reason)),
                                    AvScanOutcome::Error { detail } => ("error", Some(detail)),
                                };
                                if let Ok(guard) = scan_db.lock() {
                                    let _ = guard.update_av_scan_result(
                                        dl_id,
                                        status_str,
                                        detail.as_deref(),
                                    );
                                }
                                let _ = scan_app.emit(
                                    "hmdm://av-scan-updated",
                                    AvScanUpdatedPayload {
                                        download_id: dl_id,
                                        status: status_str.to_string(),
                                        detail,
                                    },
                                );
                            });
                        }
                    }
                    IpcResponse::DownloadAccepted {
                        download_id: dl_id,
                        filename: download.filename,
                        source_kind: download.source_kind,
                    }
                }
                Err(err) => IpcResponse::Error { message: err },
            }
        }
        IpcRequest::ProbeMedia {
            url,
            page_url,
            headers,
            cookies,
        } => {
            let trimmed = url.trim().to_string();
            if let Err(err) = enforce_content_safety(
                &trimmed,
                page_url.as_deref(),
                header_referer(&headers),
                None,
            ) {
                return IpcResponse::ProbeResult {
                    title: None,
                    is_drm: false,
                    formats: Vec::new(),
                    direct_size: None,
                    error: Some(err),
                };
            }
            let state = app_handle.state::<AppState>();
            let probe_cache = Arc::clone(&state.probe_cache);
            let db_arc = Arc::clone(&state.db);

            let parsed = match validate_download_url(&trimmed) {
                Ok(u) => u,
                Err(err) => {
                    return IpcResponse::ProbeResult {
                        title: None,
                        is_drm: false,
                        formats: Vec::new(),
                        direct_size: None,
                        error: Some(err.to_string()),
                    };
                }
            };

            let protect_account = is_account_lock_site(parsed.as_str());
            let matched_cookies = if protect_account {
                Vec::new()
            } else {
                filter_cookies_for_url(&cookies, parsed.as_str())
            };
            // M5: Key cache by URL + filtered cookie fingerprint so auth contexts never leak.
            let cache_key = build_probe_cache_key(parsed.as_str(), &matched_cookies);

            if let Ok(mut cache) = probe_cache.lock() {
                cache.retain(|_, (ts, _)| ts.elapsed() < PROBE_CACHE_TTL);
                if let Some((_, cached_resp)) = cache.get(&cache_key) {
                    return cached_resp.clone();
                }
            }

            let (route, _) = classify_download_route(parsed.as_str(), None);
            let cacheable = matches!(route, EngineRoute::YtDlp | EngineRoute::RustHttp);
            let resp = match route {
                EngineRoute::YtDlp => {
                    let yt_exe = match ensure_tool_ready(&app_handle, &db_arc, "yt-dlp").await {
                        Ok(p) => p,
                        Err(err) => {
                            return IpcResponse::ProbeResult {
                                title: None,
                                is_drm: false,
                                formats: Vec::new(),
                                direct_size: None,
                                error: Some(err),
                            };
                        }
                    };
                    let deno_exe = match ensure_tool_ready(&app_handle, &db_arc, "deno").await {
                        Ok(p) => p,
                        Err(err) => {
                            return IpcResponse::ProbeResult {
                                title: None,
                                is_drm: false,
                                formats: Vec::new(),
                                direct_size: None,
                                error: Some(err),
                            };
                        }
                    };

                    let netscape = if protect_account {
                        Vec::new()
                    } else {
                        netscape_cookies_from_ipc(&matched_cookies, &headers, parsed.as_str())
                    };
                    let clean_headers: BTreeMap<String, String> = headers
                        .into_iter()
                        .filter(|(k, _)| {
                            if protect_account {
                                matches!(
                                    k.trim().to_ascii_lowercase().as_str(),
                                    "user-agent" | "referer" | "accept-language"
                                )
                            } else {
                                !k.eq_ignore_ascii_case("cookie")
                            }
                        })
                        .collect();
                    let temp_dir = std::env::temp_dir();
                    let cookie_guard = if !protect_account && !netscape.is_empty() {
                        TempCookiesFile::create_in(&temp_dir, &netscape).ok()
                    } else {
                        None
                    };

                    let proxy_cfg = db_arc
                        .lock()
                        .map(|g| read_active_proxy_config(&g))
                        .unwrap_or_default();

                    match probe_yt_dlp_formats_with_proxy(
                        parsed.as_str(),
                        &deno_exe,
                        &yt_exe,
                        cookie_guard.as_ref().map(|c| c.path()),
                        &clean_headers,
                        None,
                        Some(&proxy_cfg),
                    )
                    .await
                    {
                        Ok(info) => {
                            let age_decision = check_yt_dlp_age_limit(info.age_limit);
                            if age_decision.blocked {
                                IpcResponse::ProbeResult {
                                    title: None,
                                    is_drm: false,
                                    formats: Vec::new(),
                                    direct_size: None,
                                    error: Some(format_safety_decision_error(&age_decision)),
                                }
                            } else if let Some(err) = info
                                .webpage_url
                                .as_deref()
                                .and_then(|wp| enforce_content_safety(wp, None, None, None).err())
                            {
                                IpcResponse::ProbeResult {
                                    title: None,
                                    is_drm: false,
                                    formats: Vec::new(),
                                    direct_size: None,
                                    error: Some(err),
                                }
                            } else {
                                let formats = info
                                    .formats
                                    .into_iter()
                                    .map(|f| IpcMediaFormat {
                                        id: f.id,
                                        label: f.label,
                                        container: f.container,
                                        height: f.height,
                                        fps: f.fps.map(|v| v.round() as u32),
                                        vcodec: f.vcodec,
                                        acodec: f.acodec,
                                        filesize_bytes: f.filesize_bytes,
                                        is_audio_only: f.is_audio_only,
                                        yt_dlp_selector: f.yt_dlp_selector,
                                    })
                                    .collect();
                                IpcResponse::ProbeResult {
                                    title: Some(info.title),
                                    is_drm: info.is_drm,
                                    formats,
                                    direct_size: None,
                                    error: None,
                                }
                            }
                        }
                        Err(err) => IpcResponse::ProbeResult {
                            title: None,
                            is_drm: false,
                            formats: Vec::new(),
                            direct_size: None,
                            error: Some(redact_proxy_secrets(&err.to_string(), Some(&proxy_cfg))),
                        },
                    }
                }
                EngineRoute::RustHttp => {
                    let client_opts = db_arc
                        .lock()
                        .map(|g| read_active_http_client_options(&g))
                        .unwrap_or_default();
                    match probe_direct_url_with_options(
                        parsed.as_str(),
                        &headers,
                        false,
                        &client_opts,
                    )
                    .await
                    {
                        Ok(p) => IpcResponse::ProbeResult {
                            title: Some(p.filename),
                            is_drm: false,
                            formats: Vec::new(),
                            direct_size: p.total_bytes,
                            error: None,
                        },
                        Err(err) => IpcResponse::ProbeResult {
                            title: None,
                            is_drm: false,
                            formats: Vec::new(),
                            direct_size: None,
                            error: Some(redact_proxy_secrets(
                                &err.to_string(),
                                client_opts.proxy.as_ref(),
                            )),
                        },
                    }
                }
                EngineRoute::M3u8Dl | EngineRoute::Torrent => IpcResponse::ProbeResult {
                    title: page_url,
                    is_drm: false,
                    formats: Vec::new(),
                    direct_size: None,
                    error: None,
                },
            };

            if cacheable && matches!(&resp, IpcResponse::ProbeResult { error: None, .. }) {
                if let Ok(mut cache) = probe_cache.lock() {
                    cache.retain(|_, (ts, _)| ts.elapsed() < PROBE_CACHE_TTL);
                    if cache.len() >= MAX_PROBE_CACHE_ENTRIES {
                        if let Some(oldest_key) = cache
                            .iter()
                            .min_by_key(|(_, (ts, _))| *ts)
                            .map(|(k, _)| k.clone())
                        {
                            cache.remove(&oldest_key);
                        }
                    }
                    cache.insert(cache_key, (Instant::now(), resp.clone()));
                }
            }

            resp
        }
        IpcRequest::OpenPageLinks {
            page_url,
            page_title,
            links,
        } => {
            if let Err(err) =
                enforce_content_safety(page_url.trim(), Some(page_url.trim()), None, None)
            {
                return IpcResponse::Error { message: err };
            }
            let converted: Vec<GrabbedLink> = convert_ipc_page_links(links)
                .into_iter()
                .filter(|link| {
                    enforce_content_safety(
                        &link.url,
                        Some(page_url.trim()),
                        None,
                        Some(&link.filename),
                    )
                    .is_ok()
                })
                .collect();
            let count = converted.len();
            let safe_page_url = validate_download_url(page_url.trim())
                .map(|u| u.as_str().to_string())
                .unwrap_or_else(|_| page_url.trim().to_string());
            let payload = OpenPageLinksPayload {
                page_url: safe_page_url,
                page_title,
                links: converted,
            };

            let state = app_handle.state::<AppState>();
            if let Ok(mut pending) = state.pending_page_links.lock() {
                *pending = Some(payload.clone());
            }
            let h = app_handle.clone();
            tauri::async_runtime::spawn_blocking(move || {
                show_or_create_main_window(&h);
                let _ = h.emit("hmdm://open-page-links", &payload);
            });
            IpcResponse::PageLinksAccepted { count }
        }
        IpcRequest::GetSiteRules => {
            let state = app_handle.state::<AppState>();
            let rules = state
                .db
                .lock()
                .map(|db| list_ipc_browser_site_rules(&db))
                .unwrap_or_default();
            IpcResponse::SiteRules { rules }
        }
    }
}

async fn run_scheduler_tick(app_handle: &AppHandle) {
    let state = app_handle.state::<AppState>();
    let (queues, downloads, global_max) = {
        let Ok(db) = state.db.lock() else { return };
        let Ok(qs) = db.list_queues() else { return };
        let Ok(dls) = db.list_downloads() else {
            return;
        };
        let gmax = read_max_concurrent_downloads(&db);
        (qs, dls, gmax)
    };

    let manual_stopped: HashSet<String> = state
        .manual_stopped_queues
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let (weekday_bit, now_minutes) = current_local_weekday_bit_and_minutes();

    let db_active_global = downloads
        .iter()
        .filter(|d| d.download.status == DownloadStatus::Downloading)
        .count();
    let jobs_active_global = state.active_jobs.lock().map(|j| j.len()).unwrap_or(0);
    let mut global_active = db_active_global.max(jobs_active_global);

    let mut ids_to_start: Vec<i64> = Vec::new();
    let mut ids_to_pause: Vec<(i64, bool)> = Vec::new();

    for queue in &queues {
        if !queue.schedule_enabled || manual_stopped.contains(&queue.id) {
            continue;
        }
        if is_within_schedule_window(weekday_bit, now_minutes, queue) {
            let active_in_queue = downloads
                .iter()
                .filter(|d| {
                    d.download.status == DownloadStatus::Downloading
                        && d.download.queue_id.as_deref().unwrap_or("main") == queue.id
                })
                .count();
            let mut queued_candidates: Vec<(i64, i64, i64)> = downloads
                .iter()
                .filter(|d| {
                    d.download.status == DownloadStatus::Queued
                        && d.download.queue_id.as_deref().unwrap_or("main") == queue.id
                })
                .map(|d| (d.download.priority, d.download.created_at, d.download.id))
                .collect();
            queued_candidates.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| a.1.cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
            });
            let queued_ids: Vec<i64> = queued_candidates.into_iter().map(|(_, _, id)| id).collect();
            let per_queue = select_next_queued_ids(queue, active_in_queue, &queued_ids);
            let global_budget = global_max.saturating_sub(global_active);
            for id in per_queue.into_iter().take(global_budget) {
                ids_to_start.push(id);
                global_active += 1;
            }
        } else {
            for item in &downloads {
                if item.download.status == DownloadStatus::Downloading
                    && item.download.queue_id.as_deref().unwrap_or("main") == queue.id
                {
                    ids_to_pause.push((
                        item.download.id,
                        item.download.source_kind == DownloadSourceKind::Torrent,
                    ));
                }
            }
        }
    }

    for (id, is_torrent) in ids_to_pause {
        let signaled = if let Ok(jobs) = state.active_jobs.lock() {
            if let Some(tx) = jobs.get(&id) {
                let _ = tx.send(true);
                true
            } else {
                false
            }
        } else {
            false
        };
        if is_torrent {
            let tm = Arc::clone(&state.torrent_manager);
            let _ = tm.pause_download(id).await;
        }
        if !signaled {
            if let Ok(db) = state.db.lock() {
                let _ = db.update_download_status(id, DownloadStatus::Paused, None, None);
                emit_status_snapshot(app_handle, &db, id, ProgressSnapshot::default());
            }
        }
    }

    for id in ids_to_start {
        spawn_download_job(app_handle, id, Vec::new());
    }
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
        Some(path) => match Database::open_or_recover(&path) {
            Ok((db, None)) => db,
            Ok((db, Some(bak))) => {
                eprintln!(
                    "HMDM recovered corrupted SQLite DB ({}); backup saved to {}",
                    path.display(),
                    bak.display()
                );
                db
            }
            Err(err) => {
                eprintln!(
                    "HMDM SQLite open/recover failed ({}): {err}; falling back to in-memory DB",
                    path.display()
                );
                Database::open_in_memory().expect("in-memory SQLite DB")
            }
        },
        None => Database::open_in_memory().expect("in-memory SQLite DB"),
    };
    let _ = db.reset_interrupted_downloads();
    let _ = sweep_stale_cookie_files(&std::env::temp_dir());
    let initial_torrent_proxy = librqbit_proxy_url(&read_active_proxy_config(&db))
        .ok()
        .flatten();

    let app_state = AppState {
        info: AppInfo {
            name: "HMDM".to_string(),
            full_name: "Hany Mansi Download Manager".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            pipe_name: pipe_name.clone(),
            is_portable: current_is_portable(),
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
        app_update_lock: Arc::new(tokio::sync::Mutex::new(())),
        tools_bootstrap: Arc::new(Mutex::new(ToolsBootstrapState::default())),
        torrent_manager: Arc::new(TorrentManager::new_with_proxy(
            default_download_dir(),
            initial_torrent_proxy,
        )),
        probe_cache: Arc::new(Mutex::new(HashMap::new())),
        pending_page_links: Mutex::new(None),
        refresh_resume_ids: Arc::new(Mutex::new(HashSet::new())),
        manual_stopped_queues: Arc::new(Mutex::new(HashSet::new())),
        next_media_job_id: AtomicU64::new(1),
        blob_transfers: Arc::new(Mutex::new(HashMap::new())),
        clipboard_state: Arc::new(Mutex::new(ClipboardMonitorState::new())),
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_active_download_count,
            check_app_update,
            install_app_update,
            get_tools_manifest,
            get_recent_ipc_events,
            get_tools_status,
            get_tools_bootstrap_state,
            trigger_tools_sync,
            get_settings,
            set_setting,
            get_proxy_settings,
            save_proxy_settings,
            test_proxy_connection,
            get_clipboard_monitor_config,
            save_clipboard_monitor_config,
            mark_internal_clipboard_copy,
            list_site_rules,
            upsert_site_rule,
            delete_site_rule,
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
            get_download_segments,
            clear_stale_queued_downloads,
            add_download_url,
            delete_download_entry,
            start_or_resume_download,
            pause_download,
            stop_all_downloads,
            open_download_file,
            open_download_folder,
            get_diagnostic_report,
            get_category_last_dir,
            get_site_connection_limit,
            list_site_connections,
            clear_site_connection,
            diagnose_browsers,
            repair_browser_integration,
            repair_all_browsers,
            open_extension_folder,
            add_custom_extension_id,
            probe_torrent,
            pick_torrent_file,
            list_queues,
            upsert_queue,
            delete_queue,
            start_queue,
            stop_queue,
            detect_batch_sequence,
            expand_batch_pattern_cmd,
            smart_probe_batch,
            enqueue_batch_downloads,
            crawl_site_links,
            preview_remote_zip,
            download_remote_zip_entries,
            get_visual_nsfw_status,
            install_visual_nsfw_model,
            take_pending_page_links,
            refresh_download_link,
            set_download_post_action,
            abort_scheduled_shutdown,
            open_external_url,
            open_path_in_explorer,
            run_media_tool,
            show_main_window,
            toggle_mini_window
        ])
        .setup(move |app| {
            if start_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
            }

            tauri::async_runtime::spawn_blocking(browser_repair::ensure_startup_browser_sync);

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

            let scheduler_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(SCHEDULER_TICK_SECS)).await;
                    let state = scheduler_handle.state::<AppState>();
                    if state.quitting.load(Ordering::SeqCst) {
                        break;
                    }
                    run_scheduler_tick(&scheduler_handle).await;
                }
            });

            // Lightweight opt-in Win32 clipboard watcher (800ms tick; ZERO clipboard reads when disabled).
            let clipboard_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut was_enabled = false;
                let mut last_seq = clipboard_watch::clipboard_sequence_number();
                loop {
                    tokio::time::sleep(Duration::from_millis(CLIPBOARD_POLL_INTERVAL_MS)).await;
                    let state = clipboard_handle.state::<AppState>();
                    if state.quitting.load(Ordering::SeqCst) {
                        break;
                    }
                    let cfg = state
                        .db
                        .lock()
                        .map(|db| read_clipboard_monitor_config(&db))
                        .unwrap_or_default();
                    if !cfg.enabled {
                        was_enabled = false;
                        continue;
                    }
                    let seq = clipboard_watch::clipboard_sequence_number();
                    if !was_enabled {
                        // Snapshot sequence number on opt-in enable so pre-existing clipboard text doesn't pop up.
                        last_seq = seq;
                        was_enabled = true;
                        continue;
                    }
                    if seq == last_seq {
                        continue;
                    }
                    last_seq = seq;

                    let text_opt =
                        tokio::task::spawn_blocking(clipboard_watch::read_clipboard_unicode_text)
                            .await
                            .ok()
                            .flatten();
                    let Some(text) = text_opt else {
                        continue;
                    };

                    let now_secs = now_unix_secs();
                    let detected = {
                        let Ok(db) = state.db.lock() else {
                            continue;
                        };
                        let Ok(mut cb_state) = state.clipboard_state.lock() else {
                            continue;
                        };
                        evaluate_clipboard_candidates_for_dispatch(
                            &db,
                            &mut cb_state,
                            &text,
                            now_secs,
                            &cfg,
                        )
                    };
                    for payload in detected {
                        let _ = clipboard_handle.emit("hmdm://clipboard-url-detected", &payload);
                    }
                }
            });

            // Quiet zero-telemetry check for app updates against static GitHub Releases latest.json.
            let updater_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(APP_UPDATE_INITIAL_DELAY_SECS)).await;
                loop {
                    let state = updater_handle.state::<AppState>();
                    if state.quitting.load(Ordering::SeqCst) {
                        break;
                    }
                    let auto_enabled = state
                        .db
                        .lock()
                        .map(|db| is_auto_check_app_updates_enabled(&db))
                        .unwrap_or(true);
                    if auto_enabled {
                        let result = run_app_update_check(&updater_handle, state.inner()).await;
                        if result.status == AppUpdateStatus::Available {
                            let _ = updater_handle.emit("hmdm://app-update-available", &result);
                        }
                    }
                    tokio::time::sleep(Duration::from_secs(APP_UPDATE_CHECK_INTERVAL_SECS)).await;
                }
            });

            let show_item = MenuItem::with_id(app, "show", "Show HMDM", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit HMDM", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("HMDM — Hany Mansi Download Manager")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        let h = app.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            show_or_create_main_window(&h);
                        });
                    }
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
                        let h = tray.app_handle().clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            show_or_create_main_window(&h);
                        });
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            tray_builder.build(app)?;

            let app_handle = app.handle().clone();
            let pipe_for_server = pipe_name.clone();
            let server = tauri::async_runtime::block_on(async move {
                PipeServer::start_async(pipe_for_server, move |req| {
                    let h = app_handle.clone();
                    async move { handle_ipc_request(h, req).await }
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
            } else if window.label() == "mini" {
                if let WindowEvent::Destroyed = event {
                    let _ = window
                        .app_handle()
                        .emit("hmdm://mini-window-changed", false);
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
                queue_id: None,
                format_preset: Some("mp4_1080p".to_string()),
                format_selector: None,
                headers,
                cookies: vec![
                    IpcCookie {
                        domain: ".cdn.example.com".to_string(),
                        include_subdomains: true,
                        path: "/".to_string(),
                        secure: true,
                        expires_at: 1_900_000_000,
                        name: "SID".to_string(),
                        value: "super_secret_sid".to_string(),
                    },
                    IpcCookie {
                        domain: ".cinema.example.com".to_string(),
                        include_subdomains: true,
                        path: "/".to_string(),
                        secure: true,
                        expires_at: 1_900_000_000,
                        name: "CROSS".to_string(),
                        value: "must_not_leak".to_string(),
                    },
                    IpcCookie {
                        domain: ".instagram.com".to_string(),
                        include_subdomains: true,
                        path: "/".to_string(),
                        secure: true,
                        expires_at: 1_900_000_000,
                        name: "IGSID".to_string(),
                        value: "ig_must_not_leak".to_string(),
                    },
                ],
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
        assert!(!decrypted.contains("must_not_leak"));
        assert!(!decrypted.contains("ig_must_not_leak"));

        let info = AppInfo {
            name: "HMDM".to_string(),
            full_name: "Hany Mansi Download Manager".to_string(),
            version: "0.1.0".to_string(),
            pipe_name: r"\\.\pipe\hmdm-ipc-test".to_string(),
            is_portable: false,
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
        assert_eq!(read_http_settings(&db), (32, None));

        db.set_setting_json("max_connections", &serde_json::json!(4))
            .unwrap();
        assert_eq!(read_http_settings(&db), (4, None));
    }

    #[test]
    fn normalize_smart_probe_wildcard_handles_star_brackets_and_numbers() {
        assert_eq!(
            normalize_smart_probe_wildcard("https://cdn.example.com/lec-*.mp4").unwrap(),
            "https://cdn.example.com/lec-*.mp4"
        );
        assert_eq!(
            normalize_smart_probe_wildcard("https://cdn.example.com/lec-[001-010].mp4").unwrap(),
            "https://cdn.example.com/lec-*.mp4"
        );
        assert_eq!(
            normalize_smart_probe_wildcard("https://cdn.example.com/lec-007.mp4").unwrap(),
            "https://cdn.example.com/lec-*.mp4"
        );
        assert_eq!(
            normalize_smart_probe_wildcard("http://[::1]:8080/ch-[01-05].zip").unwrap(),
            "http://[::1]:8080/ch-*.zip"
        );
        assert!(normalize_smart_probe_wildcard("https://cdn.example.com/a-*-*.mp4").is_err());
        assert!(normalize_smart_probe_wildcard("https://cdn.example.com/nodigits.mp4").is_err());
    }

    #[test]
    fn open_external_url_command_rejects_unsafe_schemes() {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        assert!(rt
            .block_on(open_external_url("javascript:alert(1)".to_string()))
            .is_err());
        assert!(rt
            .block_on(open_external_url("file:///C:/Windows/win.ini".to_string()))
            .is_err());
        assert!(rt
            .block_on(open_external_url("cmd.exe".to_string()))
            .is_err());
    }

    #[test]
    fn enqueue_download_record_handles_magnet_uri_and_fk_safe_category() {
        let mut db = Database::open_in_memory().expect("in-memory DB");
        let base_dir = Path::new(r"C:\Users\Test\Downloads\HMDM");
        let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Ubuntu+24.04+Desktop.iso";

        let inserted = enqueue_download_record(
            &mut db,
            Some(base_dir),
            EnqueueParams {
                url: magnet.to_string(),
                page_url: None,
                title: None,
                filename: None,
                source_kind: None,
                queue_id: Some("nonexistent_queue".to_string()),
                format_preset: None,
                format_selector: None,
                headers: BTreeMap::new(),
                cookies: Vec::new(),
                subtitles: Vec::new(),
            },
        )
        .expect("magnet URI must persist cleanly");

        assert_eq!(inserted.download.source_kind, DownloadSourceKind::Torrent);
        assert_eq!(inserted.download.filename, "Ubuntu 24.04 Desktop.iso");
        assert_eq!(inserted.download.queue_id.as_deref(), Some("main"));
        assert!(inserted.download.torrent_stop_seeding);
        assert_eq!(inserted.download.category_id, None);
    }

    #[test]
    fn convert_ipc_page_links_sanitizes_deduplicates_and_classifies() {
        let converted = convert_ipc_page_links(vec![
            IpcPageLink {
                url: "javascript:void(0)".to_string(),
                filename: None,
                text: None,
                tag: Some("a".to_string()),
                ext: None,
            },
            IpcPageLink {
                url: "https://example.com/files/lecture_01.pdf".to_string(),
                filename: None,
                text: Some("Lecture 1".to_string()),
                tag: Some("a".to_string()),
                ext: None,
            },
            IpcPageLink {
                url: "https://example.com/files/lecture_01.pdf".to_string(),
                filename: Some("dup.pdf".to_string()),
                text: None,
                tag: None,
                ext: Some("pdf".to_string()),
            },
            IpcPageLink {
                url: "https://example.com/media/clip.mp4".to_string(),
                filename: Some("clip.mp4".to_string()),
                text: None,
                tag: Some("video".to_string()),
                ext: Some(".MP4".to_string()),
            },
        ]);
        assert_eq!(converted.len(), 2);
        assert_eq!(converted[0].filename, "lecture_01.pdf");
        assert_eq!(converted[0].extension, "pdf");
        assert_eq!(converted[0].category, "documents");
        assert_eq!(converted[1].extension, "mp4");
        assert_eq!(converted[1].category, "video");
    }

    #[test]
    fn parse_media_tool_spec_accepts_frontend_and_snake_case_presets() {
        let base = std::env::temp_dir().join(format!("hmdm_media_spec_{}", std::process::id()));
        let input = base.join("sample.mkv");

        let (args1, out1) =
            parse_media_tool_spec("convert", "mp4_h264", &input).expect("frontend mp4_h264");
        assert!(out1.ends_with("sample_converted.mp4"));
        assert!(args1.iter().any(|a| a == "libx264"));

        let (args2, out2) = parse_media_tool_spec("convert", "mp3_192k", &input).expect("mp3_192k");
        assert!(out2.ends_with("sample_converted.mp3"));
        assert!(args2.iter().any(|a| a == "libmp3lame"));

        let (args3, out3) = parse_media_tool_spec("compress", "whatsapp_720p", &input)
            .expect("frontend whatsapp_720p");
        assert!(out3.ends_with("sample_compressed.mp4"));
        assert!(args3.iter().any(|a| a == "30"));

        let (_args4, out4) = parse_media_tool_spec("compress", "balanced_crf28", &input)
            .expect("snake_case balanced_crf28");
        assert!(out4.ends_with("sample_compressed.mp4"));

        assert!(parse_media_tool_spec("convert", "unknown", &input).is_err());
        assert!(parse_media_tool_spec("invalid", "mp4_h264", &input).is_err());
    }

    #[test]
    fn compute_mini_window_position_places_bottom_right_and_clamps_small_screens() {
        let (x1, y1) = compute_mini_window_position(0.0, 0.0, 1920.0, 1040.0, 360.0, 134.0, 18.0);
        assert_eq!((x1, y1), (1542.0, 888.0));

        // Scaled HiDPI monitor work area with non-zero origin (secondary display)
        let (x2, y2) = compute_mini_window_position(100.0, 40.0, 1280.0, 720.0, 360.0, 134.0, 18.0);
        assert_eq!((x2, y2), (1002.0, 608.0));

        // Tiny screen clamps cleanly to origin + margin
        let (x3, y3) = compute_mini_window_position(0.0, 0.0, 300.0, 120.0, 360.0, 134.0, 18.0);
        assert_eq!((x3, y3), (18.0, 18.0));
    }

    #[test]
    fn images_category_and_meta_filename_helpers_work() {
        assert_eq!(category_subfolder_name("images"), Some("Images"));
        assert_eq!(
            normalize_db_category_id(Some("IMAGES")).as_deref(),
            Some("images")
        );
        for ext in [
            "jpg", "jpeg", "png", "webp", "gif", "avif", "bmp", "svg", "heic",
        ] {
            assert_eq!(
                infer_category_id(&format!("photo.{ext}")).as_deref(),
                Some("images")
            );
        }
        assert_eq!(
            derive_meta_media_filename(
                "https://instagram.fcai19-7.fna.fbcdn.net/o1/v/t2/f2/m78/AQO48aPyrFGeqnwZrnlYF_wK_x23VBCeDIZrWxO5Ne0tBImjV6q1c.mp4",
                Some("https://www.instagram.com/stories/marwan.y.mohamed/4057258133773387296/"),
                None,
            )
            .as_deref(),
            Some("instagram_marwan.y.mohamed_4057258133773387296.mp4")
        );
        assert_eq!(
            derive_meta_media_filename(
                "https://cdn.example.com/file.mp4",
                Some("https://www.instagram.com/stories/u/1/"),
                None,
            ),
            None
        );
    }

    #[test]
    fn process_blob_chunk_writes_multi_chunk_file_applies_motw_and_records_completed_row() {
        let dir = std::env::temp_dir().join(format!("hmdm_blob_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");

        let db = Arc::new(Mutex::new(Database::open_in_memory().expect("db")));
        let transfers = Arc::new(Mutex::new(HashMap::new()));

        // Valid JPEG bytes split across 2 chunks: [FF D8 FF E0 00 10] + [4A 46 49 46 00]
        let c0 = vec![0xFFu8, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        let c1 = vec![b'J', b'F', b'I', b'F', 0x00];
        let b64_c0 = "/9j/4AAQ".to_string(); // [FF D8 FF E0 00 10]
        let b64_c1 = "SkZJRgA=".to_string(); // [4A 46 49 46 00]
        let mut expected = c0;
        expected.extend_from_slice(&c1);

        let ack = process_blob_chunk(
            &db,
            &transfers,
            Some(&dir),
            BlobChunkParams {
                transfer_id: "tx_test_01".to_string(),
                seq: 0,
                is_last: false,
                data_base64: b64_c0,
                filename: Some("story_photo.jpg".to_string()),
                mime_type: Some("image/jpeg".to_string()),
                page_url: Some("https://web.whatsapp.com/".to_string()),
                title: Some("WhatsApp".to_string()),
                category_hint: Some("images".to_string()),
            },
        )
        .expect("chunk 0 ack");
        assert!(matches!(
            ack,
            BlobChunkOutcome::Ack {
                seq: 0,
                received_bytes: 6,
                ..
            }
        ));

        let done = process_blob_chunk(
            &db,
            &transfers,
            Some(&dir),
            BlobChunkParams {
                transfer_id: "tx_test_01".to_string(),
                seq: 1,
                is_last: true,
                data_base64: b64_c1,
                filename: Some("story_photo.jpg".to_string()),
                mime_type: Some("image/jpeg".to_string()),
                page_url: Some("https://web.whatsapp.com/".to_string()),
                title: Some("WhatsApp".to_string()),
                category_hint: Some("images".to_string()),
            },
        )
        .expect("chunk 1 complete");

        match done {
            BlobChunkOutcome::Completed { download } => {
                assert_eq!(download.status, DownloadStatus::Completed);
                assert_eq!(download.category_id.as_deref(), Some("images"));
                assert_eq!(download.downloaded_bytes, 11);
                assert_eq!(download.total_bytes, Some(11));
                let saved = PathBuf::from(&download.save_path);
                assert_eq!(std::fs::read(&saved).unwrap(), expected);
                let motw = core_engine::motw::read_mark_of_the_web(&saved)
                    .expect("read motw")
                    .unwrap_or_default();
                assert!(motw.contains("ZoneId=3"), "expected ZoneId=3, got: {motw}");
            }
            other => panic!("expected Completed, got {other:?}"),
        }

        // Invalid transfer_id rejected
        assert!(process_blob_chunk(
            &db,
            &transfers,
            Some(&dir),
            BlobChunkParams {
                transfer_id: "../evil".to_string(),
                seq: 0,
                is_last: true,
                data_base64: "SGk=".to_string(),
                filename: None,
                mime_type: None,
                page_url: None,
                title: None,
                category_hint: None,
            },
        )
        .is_err());

        // Out-of-order seq rejected cleanly
        assert!(process_blob_chunk(
            &db,
            &transfers,
            Some(&dir),
            BlobChunkParams {
                transfer_id: "tx_ooo".to_string(),
                seq: 2,
                is_last: true,
                data_base64: "SGk=".to_string(),
                filename: None,
                mime_type: None,
                page_url: None,
                title: None,
                category_hint: None,
            },
        )
        .is_err());

        // Rejects bare moof MP4 fragment cleanly
        assert!(process_blob_chunk(
            &db,
            &transfers,
            Some(&dir),
            BlobChunkParams {
                transfer_id: "tx_moof".to_string(),
                seq: 0,
                is_last: true,
                data_base64: "AAAAEG1vb2Z0ZXN0ZGF0YTE=".to_string(),
                filename: Some("frag.mp4".to_string()),
                mime_type: Some("video/mp4".to_string()),
                page_url: Some("https://web.whatsapp.com/".to_string()),
                title: None,
                category_hint: Some("video".to_string()),
            },
        )
        .is_err());

        // Rejects HTML bytes disguised as JPG
        assert!(process_blob_chunk(
            &db,
            &transfers,
            Some(&dir),
            BlobChunkParams {
                transfer_id: "tx_html_img".to_string(),
                seq: 0,
                is_last: true,
                data_base64: "PCFET0NUWVBFIGh0bWw+".to_string(),
                filename: Some("bad.jpg".to_string()),
                mime_type: Some("image/jpeg".to_string()),
                page_url: None,
                title: None,
                category_hint: Some("images".to_string()),
            },
        )
        .is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn strip_meta_byte_range_params_cleans_fbcdn_and_keeps_other_hosts() {
        let ig = "https://instagram.fcai19-7.fna.fbcdn.net/o1/v/clip.mp4?oh=abc&oe=123&bytestart=0&byteend=999";
        let cleaned = strip_meta_byte_range_params(ig);
        assert!(cleaned.contains("oh=abc"));
        assert!(cleaned.contains("oe=123"));
        assert!(!cleaned.contains("bytestart"));
        assert!(!cleaned.contains("byteend"));

        let other = "https://cdn.example.com/file.mp4?bytestart=0&byteend=99";
        assert_eq!(strip_meta_byte_range_params(other), other);
    }

    #[test]
    fn proxy_settings_helpers_default_dpapi_round_trip_and_redaction() {
        let db = Database::open_in_memory().expect("in-memory DB");
        let tm = TorrentManager::new(std::env::temp_dir());

        // Defaults: System proxy + HTTP/2 disabled
        assert_eq!(read_active_proxy_config(&db), ProxyConfig::default());
        assert_eq!(read_active_proxy_config(&db).mode, ProxyMode::System);
        assert!(!is_http2_enabled(&db));
        let default_opts = read_active_http_client_options(&db);
        assert!(!default_opts.enable_http2);
        assert_eq!(
            default_opts.proxy.as_ref().map(|p| p.mode),
            Some(ProxyMode::System)
        );

        let initial_dto = build_proxy_settings_dto(&db);
        assert_eq!(initial_dto.mode, ProxyMode::System);
        assert!(!initial_dto.has_password);
        assert!(!initial_dto.enable_http2);
        assert_eq!(initial_dto.safe_display_url, None);

        // Save Manual SOCKS5 proxy with DPAPI password + HTTP/2 enabled
        let secret = "DpapiSecret!2026#Hmdm";
        let saved_dto = save_proxy_settings_in_db(
            &db,
            &tm,
            SaveProxySettingsInput {
                mode: ProxyMode::Manual,
                scheme: ProxyScheme::Socks5,
                host: "127.0.0.1".to_string(),
                port: 1080,
                username: Some("gasser".to_string()),
                password: Some(secret.to_string()),
                clear_password: false,
                no_proxy: vec!["localhost".to_string(), "127.0.0.1".to_string()],
                enable_http2: true,
            },
        )
        .expect("save socks5 proxy must succeed");

        assert_eq!(saved_dto.mode, ProxyMode::Manual);
        assert_eq!(saved_dto.scheme, ProxyScheme::Socks5);
        assert!(saved_dto.has_password);
        assert!(saved_dto.enable_http2);
        let dto_json = serde_json::to_string(&saved_dto).expect("dto serialize");
        assert!(
            !dto_json.contains(secret),
            "ProxySettingsDto leaked plaintext password: {dto_json}"
        );
        assert!(saved_dto
            .safe_display_url
            .as_deref()
            .is_some_and(|u| u.contains("[REDACTED]") && !u.contains(secret)));

        // Stored SQLite setting must NEVER contain plaintext password
        let raw_setting = db
            .get_setting_json(PROXY_CONFIG_SETTING_KEY)
            .unwrap()
            .expect("proxy_config persisted");
        let raw_setting_str = raw_setting.to_string();
        assert!(
            !raw_setting_str.contains(secret),
            "SQLite proxy_config leaked plaintext password"
        );

        // Active helpers decrypt cleanly and TorrentManager receives socks5h:// URL
        let active = read_active_proxy_config(&db);
        assert_eq!(active.password.as_deref(), Some(secret));
        let active_opts = read_active_http_client_options(&db);
        assert!(active_opts.enable_http2);
        assert_eq!(active_opts.proxy.as_ref(), Some(&active));
        assert!(tm
            .proxy_url()
            .as_deref()
            .is_some_and(|u| u.starts_with("socks5h://") && u.ends_with("@127.0.0.1:1080")));

        // Corrupted JSON falls back safely to ProxyConfig::default()
        db.set_setting_json(PROXY_CONFIG_SETTING_KEY, &serde_json::json!({"bad": true}))
            .unwrap();
        assert_eq!(read_active_proxy_config(&db), ProxyConfig::default());
    }

    #[test]
    fn save_proxy_settings_preserves_clears_and_validates_without_leaking_secrets() {
        let db = Database::open_in_memory().expect("in-memory DB");
        let tm = TorrentManager::new(std::env::temp_dir());
        let secret = "KeepMeSafe!9876";

        save_proxy_settings_in_db(
            &db,
            &tm,
            SaveProxySettingsInput {
                mode: ProxyMode::Manual,
                scheme: ProxyScheme::Socks5,
                host: "127.0.0.1".to_string(),
                port: 1080,
                username: Some("alice".to_string()),
                password: Some(secret.to_string()),
                clear_password: false,
                no_proxy: vec!["localhost".to_string()],
                enable_http2: false,
            },
        )
        .expect("initial save");

        // Update host/port/scheme with blank password + clear_password=false -> preserves saved password
        let updated = save_proxy_settings_in_db(
            &db,
            &tm,
            SaveProxySettingsInput {
                mode: ProxyMode::Manual,
                scheme: ProxyScheme::Http,
                host: "127.0.0.1".to_string(),
                port: 8888,
                username: Some("alice".to_string()),
                password: Some(String::new()),
                clear_password: false,
                no_proxy: vec!["localhost".to_string(), "*.local".to_string()],
                enable_http2: false,
            },
        )
        .expect("update preserving password");
        assert!(updated.has_password);
        assert_eq!(
            read_active_proxy_config(&db).password.as_deref(),
            Some(secret)
        );
        // HTTP manual proxy clears TorrentManager SOCKS5 proxy URL
        assert_eq!(tm.proxy_url(), None);

        // Clear saved password explicitly
        let cleared = save_proxy_settings_in_db(
            &db,
            &tm,
            SaveProxySettingsInput {
                mode: ProxyMode::Manual,
                scheme: ProxyScheme::Http,
                host: "127.0.0.1".to_string(),
                port: 8888,
                username: Some("alice".to_string()),
                password: None,
                clear_password: true,
                no_proxy: vec!["localhost".to_string()],
                enable_http2: false,
            },
        )
        .expect("clear password");
        assert!(!cleared.has_password);
        assert_eq!(read_active_proxy_config(&db).password, None);

        // Validation error with sensitive password must NEVER leak password
        let injected_pw = "UltraSecretLeakCheck\r\nBad";
        let err = save_proxy_settings_in_db(
            &db,
            &tm,
            SaveProxySettingsInput {
                mode: ProxyMode::Manual,
                scheme: ProxyScheme::Http,
                host: "127.0.0.1".to_string(),
                port: 8080,
                username: Some("alice".to_string()),
                password: Some(injected_pw.to_string()),
                clear_password: false,
                no_proxy: Vec::new(),
                enable_http2: false,
            },
        )
        .expect_err("CRLF in password must fail validation");
        assert!(
            !err.contains("UltraSecretLeakCheck"),
            "validation error leaked secret: {err}"
        );
    }

    #[test]
    fn test_proxy_connection_routes_through_loopback_proxy_and_redacts_errors() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpListener;

        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        rt.block_on(async {
            // base64("alice:s3cr3t!") == "YWxpY2U6czNjcjN0IQ=="
            let expected_auth = "Basic YWxpY2U6czNjcjN0IQ==";
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let proxy_port = listener.local_addr().unwrap().port();

            let server = tokio::spawn(async move {
                if let Ok((socket, _)) = listener.accept().await {
                    let mut reader = BufReader::new(socket);
                    let mut req_line = String::new();
                    let _ = reader.read_line(&mut req_line).await;
                    let mut auth: Option<String> = None;
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).await.unwrap_or(0) == 0
                            || line.trim().is_empty()
                        {
                            break;
                        }
                        if let Some((k, v)) = line.trim().split_once(':') {
                            if k.eq_ignore_ascii_case("proxy-authorization") {
                                auth = Some(v.trim().to_string());
                            }
                        }
                    }
                    let mut sock = reader.into_inner();
                    if auth.as_deref() == Some(expected_auth) {
                        let _ = sock
                            .write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            )
                            .await;
                    } else {
                        let _ = sock
                            .write_all(
                                b"HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            )
                            .await;
                    }
                    let _ = sock.shutdown().await;
                }
            });

            let ok_cfg = ProxyConfig {
                mode: ProxyMode::Manual,
                scheme: ProxyScheme::Http,
                host: "127.0.0.1".to_string(),
                port: proxy_port,
                username: Some("alice".to_string()),
                password: Some("s3cr3t!".to_string()),
                no_proxy: Vec::new(),
            };
            let ok_res = test_proxy_connection_with_endpoints(
                &ok_cfg,
                false,
                &["http://connecttest.example.test/ping"],
            )
            .await;
            server.abort();
            assert!(ok_res.ok, "expected proxy test success, got: {ok_res:?}");
            assert!(ok_res.message.contains("200"));
            assert!(!ok_res.message.contains("s3cr3t!"));

            // Failure against unreachable SOCKS5 proxy must redact credentials
            let dead_cfg = ProxyConfig {
                mode: ProxyMode::Manual,
                scheme: ProxyScheme::Socks5,
                host: "127.0.0.1".to_string(),
                port: 1,
                username: Some("bob".to_string()),
                password: Some("NeverLeakThisPass99".to_string()),
                no_proxy: Vec::new(),
            };
            let fail_res = test_proxy_connection_with_endpoints(
                &dead_cfg,
                false,
                &["http://connecttest.example.test/ping"],
            )
            .await;
            assert!(!fail_res.ok);
            assert!(
                !fail_res.message.contains("NeverLeakThisPass99"),
                "proxy test failure leaked password: {}",
                fail_res.message
            );
        });
    }

    #[test]
    fn clipboard_monitor_defaults_disabled_and_filters_safety_and_bypass_rules() {
        let db = Database::open_in_memory().expect("in-memory DB");
        let default_cfg = read_clipboard_monitor_config(&db);
        assert!(
            !default_cfg.enabled,
            "clipboard monitor must be strictly opt-in (enabled: false by default)"
        );

        let mut state = ClipboardMonitorState::new();
        let skipped = evaluate_clipboard_candidates_for_dispatch(
            &db,
            &mut state,
            "https://cdn.example.com/archive.zip",
            1_000,
            &default_cfg,
        );
        assert!(skipped.is_empty());

        let enabled_cfg = save_clipboard_monitor_config_in_db(
            &db,
            &ClipboardMonitorConfig {
                enabled: true,
                capture_direct_files: true,
                capture_media_urls: true,
                capture_magnets: true,
                ignored_domains: vec!["ignored.example.org".to_string()],
                dedupe_ttl_secs: 60,
            },
        )
        .expect("save clipboard config");
        assert!(enabled_cfg.enabled);
        assert_eq!(read_clipboard_monitor_config(&db), enabled_cfg);

        // Internal copy suppression must prevent re-triggering.
        state.mark_internal_copy("https://cdn.example.com/already-copied.zip", 1_000);
        assert!(evaluate_clipboard_candidates_for_dispatch(
            &db,
            &mut state,
            "https://cdn.example.com/already-copied.zip",
            1_005,
            &enabled_cfg,
        )
        .is_empty());

        // Masquerading executable must be blocked by Always-On Content Safety Shield.
        assert!(evaluate_clipboard_candidates_for_dispatch(
            &db,
            &mut state,
            "https://cdn.example.com/invoice.pdf.exe",
            1_010,
            &enabled_cfg,
        )
        .is_empty());

        // Site rule with bypass_interception=true must skip clipboard detection.
        upsert_site_rule_in_db(
            &db,
            UpsertSiteRuleInput {
                id: None,
                host_pattern: "*.bypassed.example.net".to_string(),
                enabled: true,
                max_connections: None,
                speed_limit_bps: None,
                save_dir: None,
                custom_headers_json: None,
                clear_custom_headers: false,
                disable_floating_button: false,
                bypass_interception: true,
                notes: None,
            },
        )
        .expect("upsert bypass rule");
        assert!(evaluate_clipboard_candidates_for_dispatch(
            &db,
            &mut state,
            "https://dl.bypassed.example.net/package.zip",
            1_015,
            &enabled_cfg,
        )
        .is_empty());

        // Clean benign direct file URL is detected.
        let detected = evaluate_clipboard_candidates_for_dispatch(
            &db,
            &mut state,
            "https://cdn.example.com/archive.zip",
            1_020,
            &enabled_cfg,
        );
        assert_eq!(detected.len(), 1);
        assert_eq!(detected[0].url, "https://cdn.example.com/archive.zip");
        assert_eq!(
            detected[0].kind,
            ClipboardCandidateKind::DirectFile {
                ext: "zip".to_string()
            }
        );
    }

    #[test]
    fn site_rules_crud_preserves_clears_headers_and_never_leaks_secrets() {
        let db = Database::open_in_memory().expect("in-memory DB");
        let secret_val = "TopSecretToken998877";
        let created = upsert_site_rule_in_db(
            &db,
            UpsertSiteRuleInput {
                id: None,
                host_pattern: "API.Example.COM".to_string(),
                enabled: true,
                max_connections: Some(8),
                speed_limit_bps: Some(1_048_576),
                save_dir: Some(r"D:\Downloads\API".to_string()),
                custom_headers_json: Some(format!(
                    r#"{{"Authorization":"Bearer {secret_val}","X-Client":"HMDM"}}"#
                )),
                clear_custom_headers: false,
                disable_floating_button: true,
                bypass_interception: false,
                notes: Some("API mirror".to_string()),
            },
        )
        .expect("create site rule");

        assert_eq!(created.host_pattern, "api.example.com");
        assert!(created.has_custom_headers);
        assert_eq!(
            created.custom_header_keys,
            vec!["Authorization".to_string(), "X-Client".to_string()]
        );
        let dto_json = serde_json::to_string(&created).expect("serialize dto");
        assert!(
            !dto_json.contains(secret_val),
            "SiteRuleDto must never expose secret header values"
        );

        // Editing without supplying custom_headers_json and clear_custom_headers=false preserves saved headers.
        let updated = upsert_site_rule_in_db(
            &db,
            UpsertSiteRuleInput {
                id: Some(created.id),
                host_pattern: "api.example.com".to_string(),
                enabled: true,
                max_connections: Some(4),
                speed_limit_bps: Some(524_288),
                save_dir: Some(r"D:\Downloads\API".to_string()),
                custom_headers_json: None,
                clear_custom_headers: false,
                disable_floating_button: true,
                bypass_interception: true,
                notes: Some("Updated".to_string()),
            },
        )
        .expect("update preserving headers");
        assert!(updated.has_custom_headers);
        assert_eq!(updated.max_connections, Some(4));

        // IPC browser rules only include enabled rules and never include secrets.
        let ipc_rules = list_ipc_browser_site_rules(&db);
        assert_eq!(ipc_rules.len(), 1);
        assert_eq!(ipc_rules[0].host_pattern, "api.example.com");
        assert!(ipc_rules[0].disable_floating_button);
        assert!(ipc_rules[0].bypass_interception);

        // Clearing headers removes them cleanly.
        let cleared = upsert_site_rule_in_db(
            &db,
            UpsertSiteRuleInput {
                id: Some(created.id),
                host_pattern: "api.example.com".to_string(),
                enabled: false,
                max_connections: Some(4),
                speed_limit_bps: None,
                save_dir: None,
                custom_headers_json: None,
                clear_custom_headers: true,
                disable_floating_button: false,
                bypass_interception: false,
                notes: None,
            },
        )
        .expect("clear headers");
        assert!(!cleared.has_custom_headers);
        assert!(cleared.custom_header_keys.is_empty());
        assert!(
            list_ipc_browser_site_rules(&db).is_empty(),
            "disabled rules must not be broadcast to browser extension"
        );

        assert!(delete_site_rule_in_db(&db, created.id).expect("delete rule"));
        assert!(list_site_rules_in_db(&db)
            .expect("list after delete")
            .is_empty());
    }

    #[test]
    fn site_rule_overrides_apply_to_enqueue_and_http_runner_while_enforcing_account_lock() {
        let mut db = Database::open_in_memory().expect("in-memory DB");
        let custom_dir = r"C:\Users\Test\Downloads\CustomMirror";

        upsert_site_rule_in_db(
            &db,
            UpsertSiteRuleInput {
                id: None,
                host_pattern: "cdn.example.com".to_string(),
                enabled: true,
                max_connections: Some(6),
                speed_limit_bps: Some(512_000),
                save_dir: Some(custom_dir.to_string()),
                custom_headers_json: Some(r#"{"X-Mirror-Key":"mirror-42"}"#.to_string()),
                clear_custom_headers: false,
                disable_floating_button: false,
                bypass_interception: false,
                notes: None,
            },
        )
        .expect("upsert cdn rule");

        // Enqueue without explicit base_dir_override picks up site rule's save_dir and custom headers.
        let inserted = enqueue_download_record(
            &mut db,
            None,
            EnqueueParams {
                url: "https://cdn.example.com/files/pack.zip".to_string(),
                page_url: None,
                title: None,
                filename: None,
                source_kind: Some(DownloadSourceKind::Direct),
                queue_id: None,
                format_preset: None,
                format_selector: None,
                headers: BTreeMap::new(),
                cookies: Vec::new(),
                subtitles: Vec::new(),
            },
        )
        .expect("enqueue with site rule");
        assert!(
            inserted.download.save_path.starts_with(custom_dir),
            "expected save_path under {custom_dir}, got {}",
            inserted.download.save_path
        );
        let stored_hdrs = decrypt_headers_map(&db, inserted.download.id);
        assert_eq!(
            stored_hdrs.get("X-Mirror-Key").map(String::as_str),
            Some("mirror-42")
        );

        // Runtime HTTP override resolution respects site rule when no per-job override is set,
        // and respects per-job override when set.
        let rule = db
            .match_site_rule_for_url("https://cdn.example.com/files/pack.zip")
            .expect("match rule")
            .expect("expected rule");
        let mut runtime_headers = BTreeMap::new();
        let (conns_from_rule, limit_from_rule) = resolve_http_job_site_overrides(
            16,
            None,
            None,
            Some(&rule),
            "https://cdn.example.com/files/pack.zip",
            &mut runtime_headers,
        );
        assert_eq!(conns_from_rule, 6);
        assert_eq!(limit_from_rule, Some(512_000));
        assert_eq!(
            runtime_headers.get("X-Mirror-Key").map(String::as_str),
            Some("mirror-42")
        );

        let mut runtime_headers2 = BTreeMap::new();
        let (conns_from_job, _) = resolve_http_job_site_overrides(
            16,
            None,
            Some(12),
            Some(&rule),
            "https://cdn.example.com/files/pack.zip",
            &mut runtime_headers2,
        );
        assert_eq!(conns_from_job, 12);

        // ACCOUNT_LOCK_SITES MUST still strip Cookie / Authorization even if a site rule defines them!
        upsert_site_rule_in_db(
            &db,
            UpsertSiteRuleInput {
                id: None,
                host_pattern: "instagram.com".to_string(),
                enabled: true,
                max_connections: Some(4),
                speed_limit_bps: None,
                save_dir: None,
                custom_headers_json: Some(
                    r#"{"Cookie":"sessionid=bad","Authorization":"Bearer bad","User-Agent":"AllowedUA/1.0"}"#
                        .to_string(),
                ),
                clear_custom_headers: false,
                disable_floating_button: false,
                bypass_interception: false,
                notes: None,
            },
        )
        .expect("upsert instagram rule");

        let lock_inserted = enqueue_download_record(
            &mut db,
            Some(Path::new(r"C:\Users\Test\Downloads")),
            EnqueueParams {
                url: "https://instagram.com/reel/abc123/".to_string(),
                page_url: None,
                title: Some("reel".to_string()),
                filename: None,
                source_kind: None,
                queue_id: None,
                format_preset: None,
                format_selector: None,
                headers: BTreeMap::new(),
                cookies: Vec::new(),
                subtitles: Vec::new(),
            },
        )
        .expect("enqueue instagram");
        let lock_stored = decrypt_headers_map(&db, lock_inserted.download.id);
        assert!(!lock_stored.keys().any(|k| k.eq_ignore_ascii_case("cookie")));
        assert!(!lock_stored
            .keys()
            .any(|k| k.eq_ignore_ascii_case("authorization")));
        assert_eq!(
            lock_stored.get("User-Agent").map(String::as_str),
            Some("AllowedUA/1.0")
        );

        let ig_rule = db
            .match_site_rule_for_url("https://instagram.com/reel/abc123/")
            .expect("match ig rule")
            .expect("ig rule");
        let mut ig_runtime_headers = BTreeMap::new();
        resolve_http_job_site_overrides(
            16,
            None,
            None,
            Some(&ig_rule),
            "https://instagram.com/reel/abc123/",
            &mut ig_runtime_headers,
        );
        assert!(!ig_runtime_headers
            .keys()
            .any(|k| k.eq_ignore_ascii_case("cookie")));
        assert!(!ig_runtime_headers
            .keys()
            .any(|k| k.eq_ignore_ascii_case("authorization")));
        assert_eq!(
            ig_runtime_headers.get("User-Agent").map(String::as_str),
            Some("AllowedUA/1.0")
        );
    }

    fn make_zip_entry(
        raw_name: &str,
        safe_relative_path: &str,
        is_dir: bool,
        is_encrypted: bool,
    ) -> ZipPreviewEntry {
        ZipPreviewEntry {
            index: 0,
            raw_name: raw_name.to_string(),
            safe_relative_path: safe_relative_path.to_string(),
            compressed_size: 128,
            uncompressed_size: 256,
            compression_method: 8,
            crc32: 0x1234_5678,
            local_header_offset: 0,
            is_dir,
            is_encrypted,
        }
    }

    #[test]
    fn test_derive_zip_archive_stem_sanitizes_and_handles_unicode() {
        assert_eq!(
            derive_zip_archive_stem("https://example.com/files/release-v1.zip?token=abc"),
            "release-v1"
        );
        assert_eq!(
            derive_zip_archive_stem("https://example.com/files/My%20Archive.ZIP#section"),
            "My Archive"
        );
        assert_eq!(
            derive_zip_archive_stem("https://example.com/files/CON.zip"),
            "_CON"
        );
        // Multi-byte UTF-8 filename ending without `.zip` must never panic on char boundary checks
        assert_eq!(
            derive_zip_archive_stem("https://example.com/files/%D9%85%D9%84%D9%81"),
            "ملف"
        );
        assert_eq!(derive_zip_archive_stem("https://example.com/"), "download");
    }

    #[test]
    fn test_resolve_zip_entry_destination_nested_sanitization_and_collision() {
        let base = std::env::temp_dir().join(format!("hmdm_zip_nested_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let archive_root = base.join("bundle");
        std::fs::create_dir_all(&archive_root).expect("mkdir archive_root");

        // 1) Nested relative subdirectories resolve cleanly inside archive_root
        let nested = make_zip_entry("docs/2026/report.pdf", "docs/2026/report.pdf", false, false);
        let dest = resolve_zip_entry_destination_path(&archive_root, &nested)
            .expect("nested entry should resolve cleanly");
        assert!(dest.starts_with(&archive_root));
        assert_eq!(
            dest,
            archive_root.join("docs").join("2026").join("report.pdf")
        );

        // 2) Collision appends unique suffix via resolve_unique_final_path
        std::fs::create_dir_all(dest.parent().expect("parent")).expect("mkdir parent");
        std::fs::write(&dest, b"existing").expect("write existing");
        let dest2 = resolve_zip_entry_destination_path(&archive_root, &nested)
            .expect("collision should resolve uniquely");
        assert_ne!(dest2, dest);
        assert!(dest2.starts_with(&archive_root));
        assert!(dest2
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.contains("(1)") && n.ends_with(".pdf")));

        // 3) Reserved Windows segment names and invalid characters are sanitized safely
        let reserved = make_zip_entry(
            "CON/notes:final?.txt",
            "_CON/notes_final_.txt",
            false,
            false,
        );
        let dest_reserved = resolve_zip_entry_destination_path(&archive_root, &reserved)
            .expect("reserved segment should be sanitized");
        assert!(dest_reserved.starts_with(&archive_root));
        assert_eq!(
            dest_reserved,
            archive_root.join("_CON").join("notes_final_.txt")
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_resolve_zip_entry_destination_rejects_zip_slip_and_masquerading() {
        let base = std::env::temp_dir().join(format!("hmdm_zip_reject_{}", std::process::id()));
        let archive_root = base.join("bundle");

        // Zip Slip traversal
        let slip = make_zip_entry("../../evil.txt", "../../evil.txt", false, false);
        assert!(
            resolve_zip_entry_destination_path(&archive_root, &slip).is_err(),
            "traversal path must be rejected"
        );

        // Windows drive prefix
        let drive = make_zip_entry(r"C:\Windows\evil.txt", r"C:\Windows\evil.txt", false, false);
        assert!(
            resolve_zip_entry_destination_path(&archive_root, &drive).is_err(),
            "drive-prefixed path must be rejected"
        );

        // Absolute path
        let abs = make_zip_entry("/etc/passwd", "/etc/passwd", false, false);
        assert!(
            resolve_zip_entry_destination_path(&archive_root, &abs).is_err(),
            "absolute path must be rejected"
        );

        // Deceptive double-extension masquerading executable
        let masq = make_zip_entry("clips/video.mp4.exe", "clips/video.mp4.exe", false, false);
        let masq_err = resolve_zip_entry_destination_path(&archive_root, &masq)
            .expect_err("masquerading executable must be rejected");
        assert!(
            masq_err.contains("Content Safety Shield") || masq_err.contains("درع الأمان"),
            "expected Content Safety Shield error, got: {masq_err}"
        );

        // Bidi-override spoofing in raw_name even when safe_relative_path stripped bidi char
        let bidi = make_zip_entry(
            "reports/invoice_\u{202E}fdp.exe",
            "reports/invoice_fdp.exe",
            false,
            false,
        );
        let bidi_err = resolve_zip_entry_destination_path(&archive_root, &bidi)
            .expect_err("bidi-override executable must be rejected");
        assert!(
            bidi_err.contains("Content Safety Shield") || bidi_err.contains("درع الأمان"),
            "expected Content Safety Shield error for bidi spoof, got: {bidi_err}"
        );

        // Directory & encrypted entries rejected
        let dir_entry = make_zip_entry("folder/", "folder", true, false);
        assert!(resolve_zip_entry_destination_path(&archive_root, &dir_entry).is_err());
        let enc_entry = make_zip_entry("secret.txt", "secret.txt", false, true);
        assert!(resolve_zip_entry_destination_path(&archive_root, &enc_entry).is_err());
    }
}
