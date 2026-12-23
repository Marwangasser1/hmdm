use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use core_engine::db::Database;
use core_engine::sidecars::yt_dlp::YtDlpUpdateChannel;
use core_engine::tools::{
    build_platform_http_client, check_and_update_yt_dlp, ensure_all_tools_installed,
    inspect_active_tools_status, resolve_active_tool_entrypoint, AutoUpdateOutcome,
    ToolBootstrapProgress, ToolEntry, ToolError, ToolStatus, ToolsManifest, YtDlpAutoUpdateConfig,
};
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn build_zip_bytes(entry_rel: &str, content: &[u8]) -> (Vec<u8>, String) {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        zip.start_file(entry_rel, SimpleFileOptions::default())
            .expect("start zip entry");
        zip.write_all(content).expect("write zip entry");
        zip.finish().expect("finish zip");
    }
    let bytes = cursor.into_inner();
    let sha = hex::encode(Sha256::digest(&bytes));
    (bytes, sha)
}

type RouteMap = Arc<Mutex<BTreeMap<String, (String, Vec<u8>)>>>;

#[derive(Clone, Default)]
struct RouteStore {
    routes: RouteMap,
    hits: Arc<Mutex<Vec<String>>>,
}

async fn spawn_mock_release_server(store: RouteStore) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock server");
    let addr = listener.local_addr().expect("local_addr");

    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let st = store.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let mut filled = 0usize;
                loop {
                    let n = match sock.read(&mut buf[filled..]).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    filled += n;
                    if let Some(pos) = buf[..filled].windows(4).position(|w| w == b"\r\n\r\n") {
                        let req = String::from_utf8_lossy(&buf[..pos]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/")
                            .to_string();
                        st.hits.lock().expect("hits lock").push(path.clone());
                        let entry = st.routes.lock().expect("routes lock").get(&path).cloned();
                        match entry {
                            Some((ctype, body)) => {
                                let hdr = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    body.len()
                                );
                                let _ = sock.write_all(hdr.as_bytes()).await;
                                let _ = sock.write_all(&body).await;
                            }
                            None => {
                                let _ = sock
                                    .write_all(
                                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                    )
                                    .await;
                            }
                        }
                        break;
                    }
                    if filled == buf.len() {
                        break;
                    }
                }
            });
        }
    });

    addr
}

fn mock_manifest_and_store(addr: SocketAddr) -> (ToolsManifest, RouteStore) {
    let store = RouteStore::default();
    let specs = [
        ("yt-dlp", "2026.12.06", "yt-dlp.exe", b"ytdlp-v1".as_slice()),
        ("deno", "v2.9.9", "deno.exe", b"deno-v1".as_slice()),
        (
            "n_m3u8dl_re",
            "v0.6.0-beta",
            "N_m3u8DL-RE.exe",
            b"m3u8-v1".as_slice(),
        ),
        (
            "ffmpeg",
            "autobuild-1",
            "ffmpeg/bin/ffmpeg.exe",
            b"ffmpeg-v1".as_slice(),
        ),
    ];

    let mut tools = BTreeMap::new();
    for (name, ver, entry_rel, payload) in specs {
        let (zip_bytes, sha) = build_zip_bytes(entry_rel, payload);
        let route_path = format!("/tools/{name}.zip");
        store.routes.lock().unwrap().insert(
            route_path.clone(),
            ("application/zip".to_string(), zip_bytes),
        );
        tools.insert(
            name.to_string(),
            ToolEntry {
                version: ver.to_string(),
                archive_type: "zip".to_string(),
                url: format!("http://{addr}{route_path}"),
                sha256: sha,
                entrypoint: entry_rel.to_string(),
                entrypoint_sha256: None,
            },
        );
    }

    (
        ToolsManifest {
            schema_version: 1,
            tools,
        },
        store,
    )
}

#[tokio::test]
async fn ensure_all_tools_installed_downloads_once_and_skips_verified() {
    let dir = tempdir().expect("tempdir");
    let store = RouteStore::default();
    let addr = spawn_mock_release_server(store.clone()).await;
    let (manifest, populated) = mock_manifest_and_store(addr);
    *store.routes.lock().unwrap() = populated.routes.lock().unwrap().clone();

    let db = Arc::new(Mutex::new(
        Database::open(&dir.path().join("hmdm.sqlite")).expect("open db"),
    ));
    let tools_dir = dir.path().join("tools");
    let client = build_platform_http_client().expect("http client");

    let mut progress_events: Vec<ToolBootstrapProgress> = Vec::new();
    let results = ensure_all_tools_installed(&client, &tools_dir, &db, &manifest, true, |evt| {
        progress_events.push(evt);
    })
    .await;

    assert_eq!(results.len(), 4);
    for (name, res) in &results {
        let exe = res
            .as_ref()
            .unwrap_or_else(|e| panic!("{name} failed: {e}"));
        assert!(exe.is_file(), "missing entrypoint for {name}");
    }
    assert!(progress_events
        .iter()
        .any(|p| p.state == "installed" && p.completed == 4 && p.total == 4));

    // Confirm active rows stored in SQLite and resolve_active_tool_entrypoint finds all 4.
    {
        let db_guard = db.lock().unwrap();
        for name in ["yt-dlp", "deno", "n_m3u8dl_re", "ffmpeg"] {
            assert!(db_guard.get_active_tool_version(name).unwrap().is_some());
            assert!(resolve_active_tool_entrypoint(&tools_dir, &db_guard, &manifest, name).is_ok());
        }
        let statuses = inspect_active_tools_status(&tools_dir, &db_guard, &manifest);
        assert!(matches!(
            statuses.get("yt-dlp"),
            Some(ToolStatus::Installed { version, .. }) if version == "2026.12.06"
        ));
    }

    // Second pass must skip HTTP downloads completely.
    store.hits.lock().unwrap().clear();
    let results2 =
        ensure_all_tools_installed(&client, &tools_dir, &db, &manifest, true, |_| {}).await;
    assert_eq!(results2.len(), 4);
    assert!(store.hits.lock().unwrap().is_empty());
}

#[tokio::test]
async fn yt_dlp_auto_updater_updates_from_sha256sums_and_respects_24h_cadence() {
    let dir = tempdir().expect("tempdir");
    let store = RouteStore::default();
    let addr = spawn_mock_release_server(store.clone()).await;
    let (manifest, populated) = mock_manifest_and_store(addr);
    *store.routes.lock().unwrap() = populated.routes.lock().unwrap().clone();

    let (new_zip, new_sha) = build_zip_bytes("yt-dlp.exe", b"ytdlp-v2-stable");
    let sums_text = format!("{new_sha}  yt-dlp_win.zip\n0000000000000000000000000000000000000000000000000000000000000000  other.exe\n");
    let release_json = serde_json::json!({
        "tag_name": "2026.12.15",
        "assets": [
            { "name": "yt-dlp_win.zip", "browser_download_url": format!("http://{addr}/tools/yt-dlp-2026.12.15.zip") },
            { "name": "SHA2-256SUMS", "browser_download_url": format!("http://{addr}/releases/stable/SHA2-256SUMS") }
        ]
    })
    .to_string();

    {
        let mut r = store.routes.lock().unwrap();
        r.insert(
            "/tools/yt-dlp-2026.12.15.zip".to_string(),
            ("application/zip".to_string(), new_zip),
        );
        r.insert(
            "/releases/stable/SHA2-256SUMS".to_string(),
            ("text/plain".to_string(), sums_text.into_bytes()),
        );
        r.insert(
            "/releases/stable".to_string(),
            ("application/json".to_string(), release_json.into_bytes()),
        );
    }

    let db = Arc::new(Mutex::new(
        Database::open(&dir.path().join("hmdm.sqlite")).expect("open db"),
    ));
    let tools_dir = dir.path().join("tools");
    let client = build_platform_http_client().expect("http client");

    let _ = ensure_all_tools_installed(&client, &tools_dir, &db, &manifest, true, |_| {}).await;

    let cfg = YtDlpAutoUpdateConfig {
        stable_api_url: format!("http://{addr}/releases/stable"),
        nightly_api_url: format!("http://{addr}/releases/nightly"),
        allow_insecure_loopback: true,
    };

    let outcome = check_and_update_yt_dlp(&client, &tools_dir, &db, &manifest, false, &cfg)
        .await
        .expect("check_and_update_yt_dlp");
    assert!(matches!(
        outcome,
        AutoUpdateOutcome::Updated {
            ref version,
            channel: YtDlpUpdateChannel::Stable,
            ..
        } if version == "2026.12.15"
    ));

    {
        let guard = db.lock().unwrap();
        let active_path =
            resolve_active_tool_entrypoint(&tools_dir, &guard, &manifest, "yt-dlp").unwrap();
        assert!(active_path.display().to_string().contains("2026.12.15"));
        let statuses = inspect_active_tools_status(&tools_dir, &guard, &manifest);
        assert!(matches!(
            statuses.get("yt-dlp"),
            Some(ToolStatus::Installed { version, .. }) if version == "2026.12.15"
        ));
    }

    // Subsequent non-error check inside 24h cooldown skips network fetches.
    store.hits.lock().unwrap().clear();
    let second = check_and_update_yt_dlp(&client, &tools_dir, &db, &manifest, false, &cfg)
        .await
        .expect("cooldown call");
    assert!(matches!(second, AutoUpdateOutcome::SkippedCooldown));
    assert!(store.hits.lock().unwrap().is_empty());
}

#[tokio::test]
async fn yt_dlp_auto_updater_rejects_tampered_archive_and_preserves_previous() {
    let dir = tempdir().expect("tempdir");
    let store = RouteStore::default();
    let addr = spawn_mock_release_server(store.clone()).await;
    let (manifest, populated) = mock_manifest_and_store(addr);
    *store.routes.lock().unwrap() = populated.routes.lock().unwrap().clone();

    let (tampered_zip, _) = build_zip_bytes("yt-dlp.exe", b"corrupted");
    let fake_sha = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let sums_text = format!("{fake_sha}  yt-dlp_win.zip\n");
    let release_json = serde_json::json!({
        "tag_name": "2026.12.15",
        "assets": [
            { "name": "yt-dlp_win.zip", "browser_download_url": format!("http://{addr}/tools/yt-dlp-bad.zip") },
            { "name": "SHA2-256SUMS", "browser_download_url": format!("http://{addr}/releases/bad/SHA2-256SUMS") }
        ]
    })
    .to_string();

    {
        let mut r = store.routes.lock().unwrap();
        r.insert(
            "/tools/yt-dlp-bad.zip".to_string(),
            ("application/zip".to_string(), tampered_zip),
        );
        r.insert(
            "/releases/bad/SHA2-256SUMS".to_string(),
            ("text/plain".to_string(), sums_text.into_bytes()),
        );
        r.insert(
            "/releases/stable".to_string(),
            ("application/json".to_string(), release_json.into_bytes()),
        );
    }

    let db = Arc::new(Mutex::new(
        Database::open(&dir.path().join("hmdm.sqlite")).expect("open db"),
    ));
    let tools_dir = dir.path().join("tools");
    let client = build_platform_http_client().expect("http client");
    let _ = ensure_all_tools_installed(&client, &tools_dir, &db, &manifest, true, |_| {}).await;

    let cfg = YtDlpAutoUpdateConfig {
        stable_api_url: format!("http://{addr}/releases/stable"),
        nightly_api_url: format!("http://{addr}/releases/nightly"),
        allow_insecure_loopback: true,
    };
    let err = check_and_update_yt_dlp(&client, &tools_dir, &db, &manifest, false, &cfg)
        .await
        .expect_err("tampered SHA must fail");
    assert!(matches!(err, ToolError::HashMismatch { .. }));

    let guard = db.lock().unwrap();
    let active_path =
        resolve_active_tool_entrypoint(&tools_dir, &guard, &manifest, "yt-dlp").unwrap();
    assert!(active_path.display().to_string().contains("2026.12.06"));
}

#[tokio::test]
async fn yt_dlp_auto_updater_uses_nightly_endpoint_on_recent_failure() {
    let dir = tempdir().expect("tempdir");
    let store = RouteStore::default();
    let addr = spawn_mock_release_server(store.clone()).await;
    let (manifest, populated) = mock_manifest_and_store(addr);
    *store.routes.lock().unwrap() = populated.routes.lock().unwrap().clone();

    let (nightly_zip, nightly_sha) = build_zip_bytes("yt-dlp.exe", b"ytdlp-nightly");
    let sums_text = format!("{nightly_sha}  yt-dlp_win.zip\n");
    let release_json = serde_json::json!({
        "tag_name": "2026.12.16-nightly",
        "assets": [
            { "name": "yt-dlp_win.zip", "browser_download_url": format!("http://{addr}/tools/yt-dlp-nightly.zip") },
            { "name": "SHA2-256SUMS", "browser_download_url": format!("http://{addr}/releases/nightly/SHA2-256SUMS") }
        ]
    })
    .to_string();

    {
        let mut r = store.routes.lock().unwrap();
        r.insert(
            "/tools/yt-dlp-nightly.zip".to_string(),
            ("application/zip".to_string(), nightly_zip),
        );
        r.insert(
            "/releases/nightly/SHA2-256SUMS".to_string(),
            ("text/plain".to_string(), sums_text.into_bytes()),
        );
        r.insert(
            "/releases/nightly".to_string(),
            ("application/json".to_string(), release_json.into_bytes()),
        );
    }

    let db = Arc::new(Mutex::new(
        Database::open(&dir.path().join("hmdm.sqlite")).expect("open db"),
    ));
    let tools_dir = dir.path().join("tools");
    let client = build_platform_http_client().expect("http client");
    let _ = ensure_all_tools_installed(&client, &tools_dir, &db, &manifest, true, |_| {}).await;

    // Mark a recent stable check 60s ago so failed_recently = true triggers nightly fallback.
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    {
        let guard = db.lock().unwrap();
        guard
            .set_setting_json(
                "yt_dlp_last_update_check",
                &serde_json::json!(now_secs - 60),
            )
            .unwrap();
    }

    let cfg = YtDlpAutoUpdateConfig {
        stable_api_url: format!("http://{addr}/releases/stable"),
        nightly_api_url: format!("http://{addr}/releases/nightly"),
        allow_insecure_loopback: true,
    };
    let outcome = check_and_update_yt_dlp(&client, &tools_dir, &db, &manifest, true, &cfg)
        .await
        .expect("nightly update");
    assert!(matches!(
        outcome,
        AutoUpdateOutcome::Updated {
            ref version,
            channel: YtDlpUpdateChannel::Nightly,
            ..
        } if version == "2026.12.16-nightly"
    ));
}
