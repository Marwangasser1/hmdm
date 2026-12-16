use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use core_engine::db::{Database, DownloadSourceKind, DownloadWithSegments, NewDownload};
use core_engine::formats::FormatPreset;
use core_engine::ipc::{resolve_pipe_name, IpcRequest, IpcResponse};
use core_engine::pipe::{send_pipe_request, PipeServer};
use core_engine::router::classify_download_route;
use core_engine::sanitize::{build_safe_output_path, sanitize_filename};
use core_engine::security::validate_download_url;
use core_engine::tools::{default_tools_base_dir, inspect_tools_status, ToolStatus, ToolsManifest};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};

const MAX_RECENT_IPC_EVENTS: usize = 20;
const MAIN_WINDOW_DESTROY_DELAY_SECS: u64 = 60;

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

struct AppState {
    info: AppInfo,
    quitting: AtomicBool,
    pipe_server: Mutex<Option<PipeServer>>,
    db: Mutex<Database>,
    next_event_id: AtomicU64,
    recent_ipc_events: Mutex<VecDeque<IpcEventPayload>>,
    hide_generation: AtomicU64,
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
fn get_tools_status() -> Result<BTreeMap<String, ToolStatus>, String> {
    let manifest = ToolsManifest::embedded().map_err(|e| e.to_string())?;
    let base_dir = default_tools_base_dir()
        .ok_or_else(|| "LOCALAPPDATA environment variable is unavailable".to_string())?;
    Ok(inspect_tools_status(&base_dir, &manifest))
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
        .map(|p| PathBuf::from(p).join("Videos").join("HMDM"))
        .unwrap_or_else(std::env::temp_dir)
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

fn add_download_to_db(
    db: &Database,
    raw_url: &str,
    format_preset: Option<&str>,
    base_dir: &Path,
) -> Result<DownloadWithSegments, String> {
    let parsed = validate_download_url(raw_url.trim()).map_err(|e| e.to_string())?;
    let raw_seg = parsed
        .path_segments()
        .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
        .unwrap_or("download.bin");
    let safe_name = sanitize_filename(raw_seg);
    let safe_path = build_safe_output_path(base_dir, &safe_name).map_err(|e| e.to_string())?;
    let stored_name = safe_path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or(safe_name);
    let preset = resolve_effective_format_preset(db, format_preset);
    let category_id = if preset.is_audio_only() {
        Some("music".to_string())
    } else {
        infer_category_id(&stored_name)
    };

    let id = db
        .insert_download(&NewDownload {
            url: parsed.as_str().to_string(),
            final_url: None,
            page_url: None,
            source_kind: DownloadSourceKind::Direct,
            title: None,
            filename: stored_name,
            save_path: safe_path.display().to_string(),
            category_id,
            queue_id: Some("main".to_string()),
            priority: 0,
            total_bytes: None,
            expected_size_estimated: false,
            etag: None,
            last_modified: None,
            supports_range: false,
            format_preset: Some(preset.as_str().to_string()),
            headers_json: None,
        })
        .map_err(|e| e.to_string())?;

    let download = db
        .get_download(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "inserted download record disappeared".to_string())?;
    Ok(DownloadWithSegments {
        download,
        segments: Vec::new(),
    })
}

#[tauri::command]
fn add_download_url(
    state: tauri::State<'_, AppState>,
    raw_url: String,
    format_preset: Option<String>,
) -> Result<DownloadWithSegments, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let base_dir = default_download_dir();
    add_download_to_db(&db, &raw_url, format_preset.as_deref(), &base_dir)
}

#[tauri::command]
fn delete_download_entry(state: tauri::State<'_, AppState>, id: i64) -> Result<bool, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.delete_download(id).map_err(|e| e.to_string())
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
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

    let app_state = AppState {
        info: AppInfo {
            name: "HMDM".to_string(),
            full_name: "Hany Mansi Download Manager".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            pipe_name: pipe_name.clone(),
        },
        quitting: AtomicBool::new(false),
        pipe_server: Mutex::new(None),
        db: Mutex::new(db),
        next_event_id: AtomicU64::new(1),
        recent_ipc_events: Mutex::new(VecDeque::with_capacity(MAX_RECENT_IPC_EVENTS)),
        hide_generation: AtomicU64::new(0),
    };

    let app = tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_tools_manifest,
            get_recent_ipc_events,
            get_tools_status,
            get_settings,
            set_setting,
            list_downloads,
            add_download_url,
            delete_download_entry
        ])
        .setup(move |app| {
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
                        ..
                    } => {
                        let validated = match validate_download_url(url.trim()) {
                            Ok(u) => u,
                            Err(err) => {
                                return IpcResponse::Error {
                                    message: err.to_string(),
                                };
                            }
                        };
                        let (_route, kind) =
                            classify_download_route(validated.as_str(), source_kind);
                        let raw_seg = validated
                            .path_segments()
                            .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
                            .unwrap_or("download.bin");
                        let chosen_raw = filename
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                            .or_else(|| title.as_deref().filter(|s| !s.trim().is_empty()))
                            .unwrap_or(raw_seg);
                        let safe_name = sanitize_filename(chosen_raw);
                        let base_dir = default_download_dir();
                        let Ok(safe_path) = build_safe_output_path(&base_dir, &safe_name) else {
                            return IpcResponse::Error {
                                message: "Output path exceeds safe Windows limits".to_string(),
                            };
                        };
                        let stored_name = safe_path
                            .file_name()
                            .map(|f| f.to_string_lossy().into_owned())
                            .unwrap_or(safe_name);
                        let headers_json = if headers.is_empty() {
                            None
                        } else {
                            serde_json::to_string(&headers).ok()
                        };
                        let state = app_handle.state::<AppState>();
                        let inserted = {
                            let Ok(db_guard) = state.db.lock() else {
                                return IpcResponse::Error {
                                    message: "Database lock unavailable".to_string(),
                                };
                            };
                            let preset = resolve_effective_format_preset(
                                &db_guard,
                                format_preset.as_deref(),
                            );
                            let category_id = if preset.is_audio_only() {
                                Some("music".to_string())
                            } else if matches!(
                                kind,
                                DownloadSourceKind::Hls
                                    | DownloadSourceKind::Dash
                                    | DownloadSourceKind::Platform
                            ) {
                                Some("video".to_string())
                            } else {
                                infer_category_id(&stored_name)
                            };
                            db_guard.insert_download(&NewDownload {
                                url: validated.as_str().to_string(),
                                final_url: None,
                                page_url,
                                source_kind: kind,
                                title,
                                filename: stored_name.clone(),
                                save_path: safe_path.display().to_string(),
                                category_id,
                                queue_id: Some("main".to_string()),
                                priority: 0,
                                total_bytes: None,
                                expected_size_estimated: false,
                                etag: None,
                                last_modified: None,
                                supports_range: false,
                                format_preset: Some(preset.as_str().to_string()),
                                headers_json,
                            })
                        };
                        match inserted {
                            Ok(download_id) => {
                                let _ = app_handle.emit("hmdm://downloads-changed", download_id);
                                IpcResponse::DownloadAccepted {
                                    download_id,
                                    filename: stored_name,
                                    source_kind: kind,
                                }
                            }
                            Err(err) => IpcResponse::Error {
                                message: err.to_string(),
                            },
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
        let db = Database::open_in_memory().expect("in-memory DB");
        let base_dir = Path::new(r"C:\Users\Test\Videos\HMDM");

        assert!(add_download_to_db(&db, "--exec=calc.exe", None, base_dir).is_err());
        assert!(add_download_to_db(&db, "ftp://example.com/a.zip", None, base_dir).is_err());

        let item = add_download_to_db(
            &db,
            "https://cdn.example.com/watch/CON.mp4?t=1",
            None,
            base_dir,
        )
        .expect("valid URL must persist to SQLite");
        assert_eq!(item.download.filename, "_CON.mp4");
        assert_eq!(item.download.category_id.as_deref(), Some("video"));
        assert_eq!(item.download.format_preset, "mp4_720p");

        let audio = add_download_to_db(
            &db,
            "https://cdn.example.com/watch/clip.mp4",
            Some("audio_mp3"),
            base_dir,
        )
        .expect("audio_mp3 preset must persist");
        assert_eq!(audio.download.format_preset, "audio_mp3");
        assert_eq!(audio.download.category_id.as_deref(), Some("music"));
        assert_eq!(db.list_downloads().expect("list_downloads").len(), 2);
    }
}
