use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use core_engine::ipc::{resolve_pipe_name, IpcRequest, IpcResponse};
use core_engine::pipe::{send_pipe_request, PipeServer};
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
    pub arabic_name: String,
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

    let app_state = AppState {
        info: AppInfo {
            name: "HMDM".to_string(),
            arabic_name: "هاني منسي داونلود مانجر".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            pipe_name: pipe_name.clone(),
        },
        quitting: AtomicBool::new(false),
        pipe_server: Mutex::new(None),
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
            get_tools_status
        ])
        .setup(move |app| {
            let show_item = MenuItem::with_id(
                app,
                "show",
                "إظهار هاني منسي داونلود مانجر",
                true,
                None::<&str>,
            )?;
            let quit_item = MenuItem::with_id(app, "quit", "خروج من HMDM", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("HMDM — هاني منسي داونلود مانجر")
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
                            message: format!(
                                "مرحبًا من هاني منسي داونلود مانجر — تم الاستلام من {source}"
                            ),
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
}
