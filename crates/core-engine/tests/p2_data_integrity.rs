use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use core_engine::db::{Database, DownloadSourceKind, DownloadStatus, NewDownload, SegmentState};
use core_engine::http_engine::{
    part_path_for, resolve_unique_final_path, run_http_download, HttpDownloadRequest,
    HttpEngineConfig, HttpEngineError, HttpProgressEvent, RESUME_REWIND_BYTES,
};
use core_engine::preflight::{check_disk_preflight, PreflightError};
use core_engine::sanitize::{
    build_safe_output_path, parse_content_disposition_filename, sanitize_filename,
    MAX_FULL_PATH_UTF16,
};
use core_engine::tools::build_platform_http_client_with_connect_timeout;
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch, Notify};

const FILE_ATTRIBUTE_SPARSE_FILE: u32 = 0x0000_0200;

fn det_bytes(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| seed.wrapping_add(((i.wrapping_mul(37)) ^ (i >> 7).wrapping_mul(19)) as u8))
        .collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn parse_range_hdr(raw: &str, total: usize) -> Option<(usize, usize)> {
    let spec = raw.trim().strip_prefix("bytes=")?;
    let (s, e) = spec.split_once('-')?;
    let start: usize = s.trim().parse().ok()?;
    let end: usize = if e.trim().is_empty() {
        total.saturating_sub(1)
    } else {
        e.trim().parse::<usize>().ok()?.min(total.saturating_sub(1))
    };
    if start <= end && start < total {
        Some((start, end))
    } else {
        None
    }
}

fn insert_dl(db: &Database, url: &str, save_path: &Path) -> i64 {
    db.insert_download(&NewDownload {
        url: url.to_string(),
        final_url: None,
        page_url: None,
        source_kind: DownloadSourceKind::Direct,
        title: None,
        filename: save_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file.bin")
            .to_string(),
        save_path: save_path.display().to_string(),
        category_id: Some("video".to_string()),
        queue_id: Some("main".to_string()),
        priority: 0,
        total_bytes: None,
        expected_size_estimated: false,
        etag: None,
        last_modified: None,
        supports_range: false,
        format_preset: Some("mp4_720p".to_string()),
        headers_json: None,
        ..Default::default()
    })
    .expect("insert download")
}

#[derive(Clone)]
struct ScriptedMode {
    payload: Arc<Mutex<Vec<u8>>>,
    etag: Arc<Mutex<Option<String>>>,
    supports_range: Arc<Mutex<bool>>,
    chunk_size: usize,
    chunk_delay: Duration,
    force_416: Arc<AtomicBool>,
    force_captive_html: Arc<AtomicBool>,
    force_gzip_206: Arc<AtomicBool>,
    recorded_ranges: Arc<Mutex<Vec<String>>>,
    fail_after_bytes: Arc<AtomicUsize>,
    bytes_sent: Arc<AtomicUsize>,
    hold_after_bytes: Arc<AtomicUsize>,
    release_hold: Arc<Notify>,
}

impl ScriptedMode {
    fn new(payload: Vec<u8>, etag: &str) -> Self {
        Self {
            payload: Arc::new(Mutex::new(payload)),
            etag: Arc::new(Mutex::new(Some(etag.to_string()))),
            supports_range: Arc::new(Mutex::new(true)),
            chunk_size: 32 * 1024,
            chunk_delay: Duration::ZERO,
            force_416: Arc::new(AtomicBool::new(false)),
            force_captive_html: Arc::new(AtomicBool::new(false)),
            force_gzip_206: Arc::new(AtomicBool::new(false)),
            recorded_ranges: Arc::new(Mutex::new(Vec::new())),
            fail_after_bytes: Arc::new(AtomicUsize::new(0)),
            bytes_sent: Arc::new(AtomicUsize::new(0)),
            hold_after_bytes: Arc::new(AtomicUsize::new(0)),
            release_hold: Arc::new(Notify::new()),
        }
    }
}

async fn spawn_scripted_server(mode: ScriptedMode) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let m = mode.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let mut filled = 0usize;
                loop {
                    let n = match socket.read(&mut buf[filled..]).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    filled += n;
                    if buf[..filled].windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                    if filled == buf.len() {
                        break;
                    }
                }
                let req = String::from_utf8_lossy(&buf[..filled]).to_string();
                let first_line = req.lines().next().unwrap_or("");
                let path = first_line.split_whitespace().nth(1).unwrap_or("/");

                // Multi-hop redirect chain: /hop1 -> /hop2 -> /cdn/final.bin
                if path == "/hop1" {
                    let resp = "HTTP/1.1 301 Moved Permanently\r\nLocation: /hop2\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }
                if path == "/hop2" {
                    let resp = format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://{addr}/cdn/final.bin\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                let mut range_hdr = None;
                for line in req.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("range") {
                            range_hdr = Some(v.trim().to_string());
                        }
                    }
                }
                if let Some(ref r) = range_hdr {
                    m.recorded_ranges.lock().unwrap().push(r.clone());
                }

                if m.force_416.load(Ordering::SeqCst) {
                    let total = m.payload.lock().unwrap().len();
                    let resp = format!(
                        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                if m.force_captive_html.load(Ordering::SeqCst) {
                    let html = b"<html><body>Wi-Fi Login Required</body></html>";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        html.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.write_all(html).await;
                    return;
                }

                let payload = m.payload.lock().unwrap().clone();
                let etag = m.etag.lock().unwrap().clone();
                let supports_range = *m.supports_range.lock().unwrap();
                let gzip_206 = m.force_gzip_206.load(Ordering::SeqCst);

                let (status, start, end) = if supports_range {
                    if let Some(ref r) = range_hdr {
                        if let Some((s, e)) = parse_range_hdr(r, payload.len()) {
                            (206, s, e)
                        } else {
                            (200, 0, payload.len().saturating_sub(1))
                        }
                    } else {
                        (200, 0, payload.len().saturating_sub(1))
                    }
                } else {
                    (200, 0, payload.len().saturating_sub(1))
                };

                let slice = &payload[start..=end];
                let mut hdr = if status == 206 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\n",
                        payload.len(),
                        slice.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\n",
                        slice.len()
                    )
                };
                if let Some(et) = etag {
                    hdr.push_str(&format!("ETag: \"{et}\"\r\n"));
                }
                if status == 206 && gzip_206 {
                    hdr.push_str("Content-Encoding: gzip\r\n");
                }
                hdr.push_str("Connection: close\r\n\r\n");
                if socket.write_all(hdr.as_bytes()).await.is_err() {
                    return;
                }

                let cap = m.fail_after_bytes.load(Ordering::SeqCst);
                let mut offset = 0usize;
                let mut conn_sent = 0usize;
                while offset < slice.len() {
                    let take = m.chunk_size.min(slice.len() - offset);
                    let next_total = m.bytes_sent.load(Ordering::SeqCst) + take;
                    if cap > 0 && next_total > cap {
                        let _ = socket.shutdown().await;
                        return;
                    }
                    loop {
                        let hold_limit = m.hold_after_bytes.load(Ordering::SeqCst);
                        if hold_limit > 0 && conn_sent >= hold_limit {
                            let notified = m.release_hold.notified();
                            tokio::pin!(notified);
                            notified.as_mut().enable();
                            if m.hold_after_bytes.load(Ordering::SeqCst) == 0 {
                                continue;
                            }
                            let mut peek = [0u8; 1];
                            tokio::select! {
                                _ = notified => continue,
                                _ = socket.read(&mut peek) => return,
                            }
                        }
                        break;
                    }
                    if socket
                        .write_all(&slice[offset..offset + take])
                        .await
                        .is_err()
                    {
                        return;
                    }
                    conn_sent += take;
                    m.bytes_sent.fetch_add(take, Ordering::SeqCst);
                    offset += take;
                    if !m.chunk_delay.is_zero() {
                        tokio::time::sleep(m.chunk_delay).await;
                    }
                }
            });
        }
    });
    addr
}

fn test_cfg(segment_count: usize) -> HttpEngineConfig {
    HttpEngineConfig {
        segment_count,
        max_retries: 0,
        initial_backoff: Duration::from_millis(20),
        max_retry_after: Duration::from_millis(100),
        checkpoint_interval: Duration::from_millis(50),
        request_timeout: Duration::from_secs(5),
        response_header_timeout: Duration::from_secs(5),
        allow_insecure_loopback: true,
        ..Default::default()
    }
}

#[tokio::test]
async fn p2_1_abrupt_abort_wal_reopen_and_resume_matches_sha256() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("crash_resume.bin");
    let payload = det_bytes(2 * 1024 * 1024, 0x33);
    let expected_sha = sha256_hex(&payload);

    let mut mode = ScriptedMode::new(payload.clone(), "v1");
    mode.chunk_delay = Duration::ZERO;
    let addr = spawn_scripted_server(mode.clone()).await;
    let url = format!("http://{addr}/crash_resume.bin");

    // Simulate an abrupt mid-transfer interruption (~40% written) and reopen SQLite WAL from disk.
    let dl_id = {
        let db = Database::open(&db_path).unwrap();
        let id = insert_dl(&db, &url, &save_path);
        let db_arc = Arc::new(Mutex::new(db));
        let (tx, rx) = watch::channel(false);
        let (ptx, mut prx) = mpsc::unbounded_channel::<HttpProgressEvent>();

        let mut cfg = test_cfg(4);
        cfg.checkpoint_interval = Duration::from_millis(20);
        // Hold each connection mid-segment deterministically (< 512 KB/worker, > 600 KB total).
        let slow_mode = ScriptedMode {
            chunk_delay: Duration::ZERO,
            hold_after_bytes: Arc::new(AtomicUsize::new(320 * 1024)),
            release_hold: Arc::new(Notify::new()),
            ..mode.clone()
        };
        let slow_addr = spawn_scripted_server(slow_mode).await;
        let slow_url = format!("http://{slow_addr}/crash_resume.bin");
        db_arc
            .lock()
            .unwrap()
            .refresh_download_link(id, &slow_url, None)
            .unwrap();

        let stopper = tokio::spawn(async move {
            while let Some(ev) = prx.recv().await {
                if ev.downloaded_bytes >= 600 * 1024 {
                    let _ = tx.send(true);
                    break;
                }
            }
        });
        let res = run_http_download(
            Arc::clone(&db_arc),
            HttpDownloadRequest {
                download_id: id,
                url: slow_url,
                save_path: save_path.clone(),
                headers: BTreeMap::new(),
                referrer_url: None,
            },
            cfg,
            rx,
            Some(ptx),
        )
        .await;
        let _ = stopper.await;
        assert!(matches!(res, Err(HttpEngineError::Paused)));
        let _ = db_arc.lock().unwrap().checkpoint_wal();
        id
    };

    // Reopen fresh DB from disk as after process restart / kill.
    let db2 = Database::open(&db_path).unwrap();
    let _ = db2.reset_interrupted_downloads();
    assert_eq!(db2.journal_mode().unwrap().to_ascii_lowercase(), "wal");
    let before_resume = db2.get_download(dl_id).unwrap().unwrap();
    assert!(before_resume.downloaded_bytes > 0);
    assert!(part_path_for(&save_path).unwrap().is_file());

    // Point back to fast server (same ETag/bytes) and resume to 100%.
    let db2_arc = Arc::new(Mutex::new(db2));
    db2_arc
        .lock()
        .unwrap()
        .refresh_download_link(dl_id, &url, None)
        .unwrap();
    let (_tx2, rx2) = watch::channel(false);
    let outcome = run_http_download(
        Arc::clone(&db2_arc),
        HttpDownloadRequest {
            download_id: dl_id,
            url,
            save_path: save_path.clone(),
            headers: BTreeMap::new(),
            referrer_url: None,
        },
        test_cfg(4),
        rx2,
        None,
    )
    .await
    .expect("resume after WAL reopen must finish cleanly");
    assert_eq!(
        sha256_hex(&std::fs::read(&outcome.final_path).unwrap()),
        expected_sha
    );
    assert!(db2_arc
        .lock()
        .unwrap()
        .list_segments(dl_id)
        .unwrap()
        .iter()
        .all(|s| s.state == SegmentState::Completed));
}

#[tokio::test]
async fn p2_2_preflight_rejects_impossible_space_and_error_preserves_part_file() {
    let dir = tempdir().unwrap();
    // Impossible free space check (100 PB).
    let err = check_disk_preflight(
        dir.path(),
        Some(100_000_000_000_000_000),
        DownloadSourceKind::Direct,
    )
    .expect_err("must fail preflight");
    assert!(matches!(err, PreflightError::InsufficientDiskSpace { .. }));

    // Mid-transfer cut preserves .hmdm.part untouched.
    let save_path = dir.path().join("cut.bin");
    let payload = det_bytes(1024 * 1024, 0x77);
    let expected_sha = sha256_hex(&payload);
    let mode = ScriptedMode::new(payload, "cut-etag");
    mode.fail_after_bytes.store(400 * 1024, Ordering::SeqCst);
    let addr = spawn_scripted_server(mode.clone()).await;
    let url = format!("http://{addr}/cut.bin");

    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let id = insert_dl(&db.lock().unwrap(), &url, &save_path);
    let (_tx, rx) = watch::channel(false);
    let res = run_http_download(
        Arc::clone(&db),
        HttpDownloadRequest {
            download_id: id,
            url: url.clone(),
            save_path: save_path.clone(),
            headers: BTreeMap::new(),
            referrer_url: None,
        },
        test_cfg(1),
        rx,
        None,
    )
    .await;
    assert!(res.is_err());
    let part = part_path_for(&save_path).unwrap();
    assert!(part.is_file(), ".hmdm.part must survive mid-transfer error");
    assert!(std::fs::metadata(&part).unwrap().len() > 0);

    // Recover server and resume to 100%.
    mode.fail_after_bytes.store(0, Ordering::SeqCst);
    let (_tx2, rx2) = watch::channel(false);
    let ok = run_http_download(
        db,
        HttpDownloadRequest {
            download_id: id,
            url,
            save_path,
            headers: BTreeMap::new(),
            referrer_url: None,
        },
        test_cfg(1),
        rx2,
        None,
    )
    .await
    .expect("resume after error must succeed");
    assert_eq!(
        sha256_hex(&std::fs::read(&ok.final_path).unwrap()),
        expected_sha
    );
}

#[tokio::test]
async fn p2_3_delete_while_downloading_releases_windows_file_handles() {
    let dir = tempdir().unwrap();
    let save_path = dir.path().join("deleting.bin");
    let payload = det_bytes(2 * 1024 * 1024, 0x55);
    let mode = ScriptedMode::new(payload, "del-etag");
    mode.hold_after_bytes.store(320 * 1024, Ordering::SeqCst);
    let addr = spawn_scripted_server(mode).await;
    let url = format!("http://{addr}/deleting.bin");

    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let id = insert_dl(&db.lock().unwrap(), &url, &save_path);
    let (tx, rx) = watch::channel(false);
    let (ptx, mut prx) = mpsc::unbounded_channel::<HttpProgressEvent>();

    let db_job = Arc::clone(&db);
    let sp = save_path.clone();
    let handle = tokio::spawn(async move {
        run_http_download(
            db_job,
            HttpDownloadRequest {
                download_id: id,
                url,
                save_path: sp,
                headers: BTreeMap::new(),
                referrer_url: None,
            },
            test_cfg(4),
            rx,
            Some(ptx),
        )
        .await
    });

    while let Some(ev) = prx.recv().await {
        if ev.downloaded_bytes > 0 {
            let _ = tx.send(true);
            break;
        }
    }
    let _ = handle.await;
    let part = part_path_for(&save_path).unwrap();
    assert!(part.is_file());
    std::fs::remove_file(&part)
        .expect("part file must be immediately deletable with zero leaked handle");
    db.lock().unwrap().delete_download(id).unwrap();
    assert!(db.lock().unwrap().get_download(id).unwrap().is_none());
}

#[tokio::test]
async fn p2_4_server_mutations_416_captive_html_and_gzip_206_preserve_part_file() {
    let dir = tempdir().unwrap();
    let payload = det_bytes(1024 * 1024, 0x99);
    let mode = ScriptedMode::new(payload, "mut-v1");
    let addr = spawn_scripted_server(mode.clone()).await;
    let url = format!("http://{addr}/mut.bin");

    let prepare_partial = |name: &str| {
        let save_path = dir.path().join(name);
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let id = insert_dl(&db.lock().unwrap(), &url, &save_path);
        let part = part_path_for(&save_path).unwrap();
        let initial_bytes = det_bytes(256 * 1024, 0x99);
        std::fs::write(&part, &initial_bytes).unwrap();
        {
            let mut guard = db.lock().unwrap();
            guard
                .update_download_metadata(
                    id,
                    Some(&url),
                    name,
                    &save_path.display().to_string(),
                    Some(1024 * 1024),
                    false,
                    Some("\"mut-v1\""),
                    None,
                    true,
                )
                .unwrap();
            guard
                .upsert_segments(
                    id,
                    &[core_engine::db::SegmentInput {
                        segment_index: 0,
                        start_byte: 0,
                        end_byte: Some(1024 * 1024 - 1),
                        downloaded_bytes: initial_bytes.len() as i64,
                        state: SegmentState::Active,
                    }],
                )
                .unwrap();
        }
        (db, id, save_path, part, initial_bytes)
    };

    // Case A: HTTP 416 on resume -> preserves .hmdm.part, NeedsRefresh
    {
        let (db, id, save_path, part, initial) = prepare_partial("case416.bin");
        mode.force_416.store(true, Ordering::SeqCst);
        let (_tx, rx) = watch::channel(false);
        let err = run_http_download(
            Arc::clone(&db),
            HttpDownloadRequest {
                download_id: id,
                url: url.clone(),
                save_path,
                headers: BTreeMap::new(),
                referrer_url: None,
            },
            test_cfg(1),
            rx,
            None,
        )
        .await
        .expect_err("416 must fail without corrupting");
        mode.force_416.store(false, Ordering::SeqCst);
        assert!(matches!(err, HttpEngineError::ServerChanged { .. }));
        assert_eq!(std::fs::read(&part).unwrap(), initial);
        assert_eq!(
            db.lock().unwrap().get_download(id).unwrap().unwrap().status,
            DownloadStatus::NeedsRefresh
        );
    }

    // Case B: Captive Portal returning 200 OK text/html -> preserves .hmdm.part, NeedsRefresh
    {
        let (db, id, save_path, part, initial) = prepare_partial("captive.bin");
        mode.force_captive_html.store(true, Ordering::SeqCst);
        let (_tx, rx) = watch::channel(false);
        let err = run_http_download(
            Arc::clone(&db),
            HttpDownloadRequest {
                download_id: id,
                url: url.clone(),
                save_path,
                headers: BTreeMap::new(),
                referrer_url: None,
            },
            test_cfg(1),
            rx,
            None,
        )
        .await
        .expect_err("captive portal html must be rejected");
        mode.force_captive_html.store(false, Ordering::SeqCst);
        assert!(matches!(err, HttpEngineError::ServerChanged { .. }));
        assert_eq!(std::fs::read(&part).unwrap(), initial);
    }

    // Case C: Content-Encoding: gzip on 206 Partial Content -> MUST reject & preserve .hmdm.part
    {
        let (db, id, save_path, part, initial) = prepare_partial("gzip206.bin");
        mode.force_gzip_206.store(true, Ordering::SeqCst);
        let (_tx, rx) = watch::channel(false);
        let err = run_http_download(
            Arc::clone(&db),
            HttpDownloadRequest {
                download_id: id,
                url: url.clone(),
                save_path,
                headers: BTreeMap::new(),
                referrer_url: None,
            },
            test_cfg(1),
            rx,
            None,
        )
        .await
        .expect_err("gzip Content-Encoding on 206 Partial Content must be rejected");
        mode.force_gzip_206.store(false, Ordering::SeqCst);
        assert!(matches!(
            err,
            HttpEngineError::ServerChanged { .. } | HttpEngineError::TransientHttp { .. }
        ));
        assert_eq!(std::fs::read(&part).unwrap(), initial);
    }
}

#[tokio::test]
async fn p2_5_redirect_chain_and_https_downgrade_guard() {
    let dir = tempdir().unwrap();
    let payload = det_bytes(512 * 1024, 0x12);
    let expected_sha = sha256_hex(&payload);
    let mode = ScriptedMode::new(payload, "redir-v1");
    let addr = spawn_scripted_server(mode).await;
    let url = format!("http://{addr}/hop1");
    let save_path = dir.path().join("redirected.bin");

    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let id = insert_dl(&db.lock().unwrap(), &url, &save_path);
    let (_tx, rx) = watch::channel(false);
    let out = run_http_download(
        Arc::clone(&db),
        HttpDownloadRequest {
            download_id: id,
            url,
            save_path,
            headers: BTreeMap::new(),
            referrer_url: None,
        },
        test_cfg(2),
        rx,
        None,
    )
    .await
    .expect("301 -> 302 -> final.bin must succeed");
    assert_eq!(
        sha256_hex(&std::fs::read(&out.final_path).unwrap()),
        expected_sha
    );
    assert!(db
        .lock()
        .unwrap()
        .get_download(id)
        .unwrap()
        .unwrap()
        .final_url
        .as_deref()
        .is_some_and(|f| f.ends_with("/cdn/final.bin")));

    // Check redirect downgrade helper blocks HTTPS -> HTTP.
    let client = build_platform_http_client_with_connect_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        core_engine::tools::is_https_downgrade_redirect(
            "https://secure.example.com/a",
            "http://insecure.example.com/b"
        ),
        "HTTPS -> HTTP redirect downgrade must be detected"
    );
    assert!(!core_engine::tools::is_https_downgrade_redirect(
        "https://a.example.com/1",
        "https://b.example.com/2"
    ));
    drop(client);
}

#[tokio::test]
async fn p2_6_refresh_link_sends_exact_64kb_overlap_range() {
    let dir = tempdir().unwrap();
    let payload = det_bytes(512 * 1024, 0x44);
    let wrong_payload = det_bytes(512 * 1024, 0xEE);
    let saved_len = 200 * 1024usize;
    let save_path = dir.path().join("refresh.bin");
    let part = part_path_for(&save_path).unwrap();
    std::fs::write(&part, &payload[..saved_len]).unwrap();

    let wrong_mode = ScriptedMode::new(wrong_payload, "new-etag");
    let wrong_addr = spawn_scripted_server(wrong_mode.clone()).await;
    let wrong_url = format!("http://{wrong_addr}/file.bin");

    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let id = insert_dl(
        &db.lock().unwrap(),
        "http://127.0.0.1:9/expired.bin",
        &save_path,
    );
    {
        let mut guard = db.lock().unwrap();
        guard
            .update_download_metadata(
                id,
                Some("http://127.0.0.1:9/expired.bin"),
                "refresh.bin",
                &save_path.display().to_string(),
                Some(payload.len() as i64),
                false,
                Some("\"old-etag\""),
                None,
                true,
            )
            .unwrap();
        guard
            .upsert_segments(
                id,
                &[core_engine::db::SegmentInput {
                    segment_index: 0,
                    start_byte: 0,
                    end_byte: Some(payload.len() as i64 - 1),
                    downloaded_bytes: saved_len as i64,
                    state: SegmentState::Active,
                }],
            )
            .unwrap();
    }
    db.lock()
        .unwrap()
        .refresh_download_link(id, &wrong_url, None)
        .unwrap();

    let mut cfg = test_cfg(1);
    cfg.refresh_resume = true;
    let (_tx, rx) = watch::channel(false);
    let err = run_http_download(
        Arc::clone(&db),
        HttpDownloadRequest {
            download_id: id,
            url: wrong_url,
            save_path: save_path.clone(),
            headers: BTreeMap::new(),
            referrer_url: None,
        },
        cfg,
        rx,
        None,
    )
    .await
    .expect_err("swapped file must be rejected");
    assert!(matches!(
        err,
        HttpEngineError::RefreshContentMismatch { .. }
    ));

    let expected_start = saved_len as u64 - RESUME_REWIND_BYTES;
    let ranges = wrong_mode.recorded_ranges.lock().unwrap().clone();
    assert!(
        ranges
            .iter()
            .any(|r| r.starts_with(&format!("bytes={expected_start}-"))),
        "expected server to receive exact 64 KB overlap Range start={expected_start}, got {ranges:?}"
    );
    assert_eq!(std::fs::read(&part).unwrap().len(), saved_len);
}

#[test]
fn p2_7_arabic_content_disposition_bidi_spoof_reserved_and_long_paths() {
    let cd = "attachment; filename=\"fallback.mp4\"; filename*=UTF-8''%D8%AD%D9%84%D9%82%D8%A9_%F0%9F%8E%AC.mp4";
    assert_eq!(
        parse_content_disposition_filename(cd).as_deref(),
        Some("حلقة_🎬.mp4")
    );

    // RTL override U+202E extension spoofing MUST be stripped.
    let spoofed = sanitize_filename("invoice\u{202E}4pm.exe");
    assert!(!spoofed.contains('\u{202E}'));
    assert!(spoofed.ends_with(".exe"));

    // Reserved Windows stem with multiple extensions.
    assert_eq!(sanitize_filename("aux.txt.mp4"), "_aux.txt.mp4");
    assert_eq!(sanitize_filename("report.pdf...  "), "report.pdf");

    // Deep path capping under MAX_FULL_PATH_UTF16 (239).
    let deep_dir =
        Path::new(r"C:\Users\مروان\Downloads\مشروع_اختبار_طويل_جدا_للتحقق_من_الحد_الاقصى_للمسارات");
    let long_arabic_name = format!("{}.mp4", "فيديو".repeat(50));
    let safe = build_safe_output_path(deep_dir, &long_arabic_name).expect("safe capped path");
    assert!(safe.to_string_lossy().encode_utf16().count() <= MAX_FULL_PATH_UTF16);
    assert!(safe.to_string_lossy().ends_with(".mp4"));
}

#[tokio::test]
async fn p2_8_non_range_fallback_duplicate_rename_and_ntfs_sparse_attr() {
    let dir = tempdir().unwrap();
    let payload = det_bytes(512 * 1024, 0x21);
    let expected_sha = sha256_hex(&payload);
    let mode = ScriptedMode::new(payload, "nr-etag");
    *mode.supports_range.lock().unwrap() = false;
    let addr = spawn_scripted_server(mode).await;
    let url = format!("http://{addr}/nonrange.bin");

    // Pre-create destination to verify duplicate rename `nonrange (1).bin`.
    let existing = dir.path().join("nonrange.bin");
    std::fs::write(&existing, b"ORIGINAL_DO_NOT_OVERWRITE").unwrap();
    let unique = resolve_unique_final_path(&existing);
    assert!(unique.file_name().unwrap().to_str().unwrap() == "nonrange (1).bin");

    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let id = insert_dl(&db.lock().unwrap(), &url, &unique);
    let (_tx, rx) = watch::channel(false);
    let out = run_http_download(
        db,
        HttpDownloadRequest {
            download_id: id,
            url,
            save_path: unique,
            headers: BTreeMap::new(),
            referrer_url: None,
        },
        test_cfg(8),
        rx,
        None,
    )
    .await
    .expect("non-range 200 OK fallback must succeed");
    assert_eq!(
        std::fs::read(&existing).unwrap(),
        b"ORIGINAL_DO_NOT_OVERWRITE"
    );
    assert_eq!(
        sha256_hex(&std::fs::read(&out.final_path).unwrap()),
        expected_sha
    );

    // Check real NTFS sparse file attribute on a fresh file using core-engine helper.
    let sparse_path = dir.path().join("sparse_probe.hmdm.part");
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&sparse_path)
        .unwrap();
    let enabled = core_engine::preflight::enable_ntfs_sparse(&f).unwrap();
    assert!(enabled, "expected NTFS volume to accept FSCTL_SET_SPARSE");
    let attrs = std::fs::metadata(&sparse_path).unwrap().file_attributes();
    assert_ne!(
        attrs & FILE_ATTRIBUTE_SPARSE_FILE,
        0,
        "expected FILE_ATTRIBUTE_SPARSE_FILE bit set on NTFS"
    );
}
