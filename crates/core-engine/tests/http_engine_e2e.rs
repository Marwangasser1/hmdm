use std::collections::BTreeMap;
use std::io::Cursor;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use core_engine::db::{Database, DownloadSourceKind, DownloadStatus, NewDownload, SegmentState};
use core_engine::http_engine::{
    apply_resume_rewind, parse_content_range_total, part_path_for, probe_direct_url,
    run_http_download, validators_match, HttpDownloadRequest, HttpEngineConfig, HttpEngineError,
    HttpProgressEvent, APP_FALLBACK_USER_AGENT, RESUME_REWIND_BYTES,
};
use core_engine::ipc::{read_frame, write_frame, IpcCookie, IpcRequest, IpcResponse, IpcSubtitle};
use core_engine::motw::read_mark_of_the_web;
use core_engine::preflight::{
    active_sleep_inhibitor_count, check_fat32_limit, enable_ntfs_sparse, free_disk_space_bytes,
    required_space_bytes, volume_filesystem_name, PreflightError, SleepCoordinator,
    SleepInhibitorGuard, FAT32_MAX_FILE_BYTES,
};
use core_engine::router::{classify_download_route, EngineRoute};
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch, Notify};

fn deterministic_bytes(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| seed.wrapping_add(((i * 31 + (i >> 8) * 17) & 0xff) as u8))
        .collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    range: Option<String>,
}

type TransientQueue = Arc<Mutex<Vec<(u16, Option<&'static str>)>>>;
type TerminalOverride = Arc<Mutex<Option<(u16, Vec<(&'static str, &'static str)>)>>>;

fn try_reserve_send_budget(bytes_sent: &AtomicUsize, limit: usize, chunk_len: usize) -> bool {
    let mut cur = bytes_sent.load(Ordering::SeqCst);
    loop {
        if cur >= limit {
            return false;
        }
        let next = cur.saturating_add(chunk_len);
        match bytes_sent.compare_exchange_weak(cur, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return true,
            Err(actual) => cur = actual,
        }
    }
}

#[derive(Clone)]
struct MockBehavior {
    payload: Arc<Mutex<Vec<u8>>>,
    etag: Arc<Mutex<Option<String>>>,
    last_modified: Arc<Mutex<Option<String>>>,
    support_range: Arc<Mutex<bool>>,
    chunk_delay: Duration,
    chunk_size: usize,
    transient_statuses: TransientQueue,
    forced_terminal: TerminalOverride,
    extra_headers: Arc<Mutex<Vec<(String, String)>>>,
    slow_first_range: Arc<Mutex<bool>>,
    hold_after_bytes: Arc<Mutex<Option<usize>>>,
    bytes_sent: Arc<AtomicUsize>,
    release_hold: Arc<Notify>,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
}

impl MockBehavior {
    fn new(payload: Vec<u8>, etag: &str) -> Self {
        Self {
            payload: Arc::new(Mutex::new(payload)),
            etag: Arc::new(Mutex::new(Some(etag.to_string()))),
            last_modified: Arc::new(Mutex::new(Some(
                "Wed, 21 Oct 2015 07:28:00 GMT".to_string(),
            ))),
            support_range: Arc::new(Mutex::new(true)),
            chunk_delay: Duration::ZERO,
            chunk_size: 32 * 1024,
            transient_statuses: Arc::new(Mutex::new(Vec::new())),
            forced_terminal: Arc::new(Mutex::new(None)),
            extra_headers: Arc::new(Mutex::new(Vec::new())),
            slow_first_range: Arc::new(Mutex::new(false)),
            hold_after_bytes: Arc::new(Mutex::new(None)),
            bytes_sent: Arc::new(AtomicUsize::new(0)),
            release_hold: Arc::new(Notify::new()),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn set_hold_after_bytes(&self, limit: usize) {
        self.bytes_sent.store(0, Ordering::SeqCst);
        *self.hold_after_bytes.lock().expect("hold_after") = Some(limit);
    }

    fn release_hold_gate(&self) {
        *self.hold_after_bytes.lock().expect("hold_after") = None;
        self.release_hold.notify_waiters();
    }
}

fn parse_range_header(raw: &str, total: usize) -> Option<(usize, usize)> {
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

async fn spawn_mock_http_server(behavior: MockBehavior) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock listener");
    let addr = listener.local_addr().expect("local_addr");

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let b = behavior.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let mut filled = 0usize;
                loop {
                    let n = match socket.read(&mut buf[filled..]).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    filled += n;
                    if let Some(pos) = buf[..filled].windows(4).position(|w| w == b"\r\n\r\n") {
                        let req_text = String::from_utf8_lossy(&buf[..pos]).to_string();
                        let mut lines = req_text.lines();
                        let first = lines.next().unwrap_or("");
                        let method = first.split_whitespace().next().unwrap_or("GET").to_string();
                        let mut range_hdr = None;
                        for line in lines {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.eq_ignore_ascii_case("range") {
                                    range_hdr = Some(v.trim().to_string());
                                }
                            }
                        }
                        b.requests.lock().expect("req lock").push(RecordedRequest {
                            method,
                            range: range_hdr.clone(),
                        });

                        let forced = b.forced_terminal.lock().expect("term").clone();
                        if let Some((status, hdrs)) = forced {
                            let mut resp = format!(
                                "HTTP/1.1 {status} Error\r\nContent-Length: 0\r\nConnection: close\r\n"
                            );
                            for (k, v) in hdrs {
                                resp.push_str(&format!("{k}: {v}\r\n"));
                            }
                            resp.push_str("\r\n");
                            let _ = socket.write_all(resp.as_bytes()).await;
                            break;
                        }

                        let transient = {
                            let mut q = b.transient_statuses.lock().expect("transient");
                            if q.is_empty() {
                                None
                            } else {
                                Some(q.remove(0))
                            }
                        };
                        if let Some((status, retry_after)) = transient {
                            let mut resp = format!(
                                "HTTP/1.1 {status} Retry\r\nContent-Length: 0\r\nConnection: close\r\n"
                            );
                            if let Some(ra) = retry_after {
                                resp.push_str(&format!("Retry-After: {ra}\r\n"));
                            }
                            resp.push_str("\r\n");
                            let _ = socket.write_all(resp.as_bytes()).await;
                            break;
                        }

                        let payload = b.payload.lock().expect("payload").clone();
                        let total = payload.len();
                        let allow_range = *b.support_range.lock().expect("support_range");
                        let etag = b.etag.lock().expect("etag").clone();
                        let last_mod = b.last_modified.lock().expect("last_mod").clone();

                        let mut header_block = String::new();
                        let (start, end, is_partial) = if allow_range {
                            if let Some(ref raw_range) = range_hdr {
                                if let Some((s, e)) = parse_range_header(raw_range, total) {
                                    (s, e, true)
                                } else {
                                    let _ = socket
                                        .write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nConnection: close\r\n\r\n")
                                        .await;
                                    break;
                                }
                            } else {
                                (0, total.saturating_sub(1), false)
                            }
                        } else {
                            (0, total.saturating_sub(1), false)
                        };

                        let slice = if total == 0 {
                            &[][..]
                        } else {
                            &payload[start..=end]
                        };
                        if is_partial {
                            header_block.push_str("HTTP/1.1 206 Partial Content\r\n");
                            header_block.push_str(&format!(
                                "Content-Range: bytes {start}-{end}/{total}\r\n"
                            ));
                        } else {
                            header_block.push_str("HTTP/1.1 200 OK\r\n");
                        }
                        header_block.push_str(&format!("Content-Length: {}\r\n", slice.len()));
                        header_block.push_str("Accept-Ranges: bytes\r\n");
                        if let Some(e) = etag {
                            header_block.push_str(&format!("ETag: {e}\r\n"));
                        }
                        if let Some(lm) = last_mod {
                            header_block.push_str(&format!("Last-Modified: {lm}\r\n"));
                        }
                        for (hk, hv) in b.extra_headers.lock().expect("extra_hdrs").iter() {
                            header_block.push_str(&format!("{hk}: {hv}\r\n"));
                        }
                        header_block.push_str("Connection: close\r\n\r\n");

                        if socket.write_all(header_block.as_bytes()).await.is_err() {
                            break;
                        }

                        let per_chunk_delay = if *b.slow_first_range.lock().expect("slow_first")
                            && range_hdr.as_deref() == Some("bytes=0-")
                        {
                            Duration::from_millis(40)
                        } else {
                            b.chunk_delay
                        };
                        for chunk in slice.chunks(b.chunk_size.max(1)) {
                            loop {
                                let hold_limit = *b.hold_after_bytes.lock().expect("hold_after");
                                match hold_limit {
                                    Some(limit)
                                        if !try_reserve_send_budget(
                                            &b.bytes_sent,
                                            limit,
                                            chunk.len(),
                                        ) =>
                                    {
                                        let notified = b.release_hold.notified();
                                        tokio::pin!(notified);
                                        notified.as_mut().enable();
                                        if b.hold_after_bytes.lock().expect("hold_after").is_none()
                                        {
                                            continue;
                                        }
                                        let mut peek = [0u8; 1];
                                        tokio::select! {
                                            _ = notified => continue,
                                            _ = socket.read(&mut peek) => return,
                                        }
                                    }
                                    _ => break,
                                }
                            }
                            if !per_chunk_delay.is_zero() {
                                tokio::time::sleep(per_chunk_delay).await;
                            }
                            if socket.write_all(chunk).await.is_err() {
                                break;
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

fn insert_test_download(db: &Database, url: &str, save_path: &Path) -> i64 {
    let filename = save_path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| "video.mp4".to_string());
    db.insert_download(&NewDownload {
        url: url.to_string(),
        final_url: None,
        page_url: Some("https://portal.example.com/page".to_string()),
        source_kind: DownloadSourceKind::Direct,
        title: Some("Test Video".to_string()),
        filename,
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
        format_selector: None,
        headers_json: Some(r#"{"Cookie":"sid=top_secret"}"#.to_string()),
        ..Default::default()
    })
    .expect("insert_download")
}

#[tokio::test]
async fn multi_segment_206_probe_reuses_segment_0_without_head_and_writes_motw() {
    let dir = tempdir().expect("tempdir");
    let payload = deterministic_bytes(1024 * 1024 + 137, 17);
    let expected_sha = sha256_hex(&payload);
    let behavior = MockBehavior::new(payload.clone(), "\"v1-etag\"");
    let addr = spawn_mock_http_server(behavior.clone()).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("lecture_فيلم.mp4");
    let url = format!("http://{addr}/files/lecture.mp4");

    let dl_id = {
        let db = Database::open(&db_path).expect("open db");
        insert_test_download(&db, &url, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(
        Database::open(&db_path).expect("open db"),
    ));

    let (_cancel_tx, cancel_rx) = watch::channel(false);
    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<HttpProgressEvent>();

    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 4,
        ..Default::default()
    };

    let outcome = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl_id,
            url: url.clone(),
            referrer_url: Some("https://portal.example.com/watch".to_string()),
            save_path: save_path.clone(),
            headers: BTreeMap::new(),
        },
        cfg,
        cancel_rx,
        Some(prog_tx),
    )
    .await
    .expect("206 multi-segment download must succeed");

    assert!(!outcome.restarted_due_to_validator_change);
    assert_eq!(outcome.total_bytes, payload.len() as u64);
    assert!(outcome.final_path.is_file());
    assert!(!Path::new(&format!("{}.hmdm.part", save_path.display())).exists());

    let written = std::fs::read(&outcome.final_path).expect("read final file");
    assert_eq!(written.len(), payload.len());
    assert_eq!(sha256_hex(&written), expected_sha);

    // Check probe contract: zero HEAD requests, first request is GET Range: bytes=0-, reused as seg 0.
    let reqs = behavior.requests.lock().expect("requests").clone();
    assert!(
        reqs.iter().all(|r| r.method == "GET"),
        "expected ZERO HEAD requests, saw: {reqs:?}"
    );
    assert_eq!(reqs[0].range.as_deref(), Some("bytes=0-"));
    assert_eq!(
        reqs.len(),
        4,
        "expected exactly 4 segment GET requests (probe reused as segment 0), saw: {reqs:?}"
    );

    // Check MOTW :Zone.Identifier
    let motw = read_mark_of_the_web(&outcome.final_path)
        .expect("read MOTW")
        .expect("MOTW must be present");
    assert!(motw.contains("ZoneId=3"));
    assert!(motw.contains(&format!("HostUrl={url}")));

    // Check DB completed state & DPAPI secret wipe
    let guard = db.lock().expect("db lock");
    let rec = guard.get_download(dl_id).expect("get_download").unwrap();
    assert_eq!(rec.status, DownloadStatus::Completed);
    assert!(rec.supports_range);
    assert_eq!(rec.downloaded_bytes, payload.len() as i64);
    assert_eq!(
        guard.decrypt_download_headers(dl_id).expect("decrypt"),
        None
    );

    // Ensure progress events were emitted
    let mut saw_progress = false;
    while prog_rx.try_recv().is_ok() {
        saw_progress = true;
    }
    assert!(saw_progress);
}

#[tokio::test]
async fn single_stream_200_ok_fallback_when_range_unsupported() {
    let dir = tempdir().expect("tempdir");
    let payload = deterministic_bytes(300 * 1024 + 19, 99);
    let expected_sha = sha256_hex(&payload);
    let behavior = MockBehavior::new(payload.clone(), "\"v-200\"");
    *behavior.support_range.lock().unwrap() = false;
    let addr = spawn_mock_http_server(behavior.clone()).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("single.bin");
    let url = format!("http://{addr}/single.bin");

    let dl_id = {
        let db = Database::open(&db_path).expect("open db");
        insert_test_download(&db, &url, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(
        Database::open(&db_path).expect("open db"),
    ));

    let (_cancel_tx, cancel_rx) = watch::channel(false);
    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 4,
        ..Default::default()
    };

    let outcome = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl_id,
            url,
            referrer_url: None,
            save_path,
            headers: BTreeMap::new(),
        },
        cfg,
        cancel_rx,
        None,
    )
    .await
    .expect("200 fallback download must succeed");

    let written = std::fs::read(&outcome.final_path).expect("read final");
    assert_eq!(sha256_hex(&written), expected_sha);
    assert_eq!(behavior.requests.lock().unwrap().len(), 1);

    let rec = db.lock().unwrap().get_download(dl_id).unwrap().unwrap();
    assert_eq!(rec.status, DownloadStatus::Completed);
    assert!(!rec.supports_range);
}

#[tokio::test]
async fn pause_and_resume_rewinds_64kb_and_completes_intact() {
    let dir = tempdir().expect("tempdir");
    let payload = deterministic_bytes(1024 * 1024, 42);
    let expected_sha = sha256_hex(&payload);
    let behavior = MockBehavior::new(payload.clone(), "\"resume-v1\"");
    behavior.set_hold_after_bytes(384 * 1024);
    let addr = spawn_mock_http_server(behavior.clone()).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("movie.mp4");
    let url = format!("http://{addr}/movie.mp4");

    let dl_id = {
        let db = Database::open(&db_path).expect("open db");
        insert_test_download(&db, &url, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(
        Database::open(&db_path).expect("open db"),
    ));

    let (cancel_tx, cancel_rx) = watch::channel(false);
    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<HttpProgressEvent>();

    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 2,
        checkpoint_interval: Duration::from_millis(25),
        ..Default::default()
    };

    let req = HttpDownloadRequest {
        download_id: dl_id,
        url: url.clone(),
        referrer_url: None,
        save_path: save_path.clone(),
        headers: BTreeMap::new(),
    };

    let cancel_trigger = tokio::spawn(async move {
        while let Some(evt) = prog_rx.recv().await {
            if evt.downloaded_bytes >= 220 * 1024 {
                let _ = cancel_tx.send(true);
                break;
            }
        }
    });

    let err = run_http_download(
        db.clone(),
        req.clone(),
        cfg.clone(),
        cancel_rx,
        Some(prog_tx),
    )
    .await
    .expect_err("download should pause when cancelled");
    let _ = cancel_trigger.await;
    assert!(matches!(err, HttpEngineError::Paused), "got: {err:?}");

    let part_path = Path::new(&format!("{}.hmdm.part", save_path.display())).to_path_buf();
    assert!(part_path.is_file(), ".hmdm.part must remain after pause");

    let paused_segs = db.lock().unwrap().list_segments(dl_id).unwrap();
    assert!(!paused_segs.is_empty());
    let first_incomplete = paused_segs
        .iter()
        .find(|s| s.downloaded_bytes as u64 > RESUME_REWIND_BYTES)
        .expect("at least one segment must have > 64 KB downloaded before pause");
    let expected_rewind_start = apply_resume_rewind(
        first_incomplete.start_byte as u64,
        first_incomplete.downloaded_bytes as u64,
    );
    assert_eq!(
        expected_rewind_start,
        first_incomplete.start_byte as u64 + first_incomplete.downloaded_bytes as u64
            - RESUME_REWIND_BYTES
    );

    // Clear recorded requests, remove artificial hold gate, and resume.
    behavior.requests.lock().unwrap().clear();
    behavior.release_hold_gate();
    let (_cancel_tx2, cancel_rx2) = watch::channel(false);
    let outcome = run_http_download(db.clone(), req, cfg, cancel_rx2, None)
        .await
        .expect("resume must complete intact");

    assert!(!outcome.restarted_due_to_validator_change);
    let final_bytes = std::fs::read(&outcome.final_path).expect("read resumed file");
    assert_eq!(sha256_hex(&final_bytes), expected_sha);

    let resumed_reqs = behavior.requests.lock().unwrap().clone();
    assert!(
        resumed_reqs.iter().any(|r| {
            r.range
                .as_deref()
                .map(|hdr| hdr.starts_with(&format!("bytes={expected_rewind_start}-")))
                .unwrap_or(false)
        }),
        "expected resumed GET with 64KB rewind starting at {expected_rewind_start}, got: {resumed_reqs:?}"
    );
}

#[tokio::test]
async fn etag_change_on_resume_restarts_cleanly_from_zero() {
    let dir = tempdir().expect("tempdir");
    let payload_a = deterministic_bytes(1536 * 1024, 11);
    let payload_b = deterministic_bytes(640 * 1024, 77);
    let expected_sha_b = sha256_hex(&payload_b);

    let behavior = MockBehavior::new(payload_a.clone(), "\"etag-alpha\"");
    behavior.set_hold_after_bytes(384 * 1024);
    let addr = spawn_mock_http_server(behavior.clone()).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("changing.bin");
    let url = format!("http://{addr}/changing.bin");

    let dl_id = {
        let db = Database::open(&db_path).expect("open db");
        insert_test_download(&db, &url, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(
        Database::open(&db_path).expect("open db"),
    ));

    let (cancel_tx, cancel_rx) = watch::channel(false);
    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<HttpProgressEvent>();
    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 2,
        checkpoint_interval: Duration::from_millis(25),
        allow_restart_on_validator_change: true,
        ..Default::default()
    };

    let req = HttpDownloadRequest {
        download_id: dl_id,
        url,
        referrer_url: None,
        save_path: save_path.clone(),
        headers: BTreeMap::new(),
    };

    tokio::spawn(async move {
        while let Some(evt) = prog_rx.recv().await {
            if evt.downloaded_bytes >= 128 * 1024 {
                let _ = cancel_tx.send(true);
                break;
            }
        }
    });

    let err = run_http_download(
        db.clone(),
        req.clone(),
        cfg.clone(),
        cancel_rx,
        Some(prog_tx),
    )
    .await
    .expect_err("first run must pause");
    assert!(matches!(err, HttpEngineError::Paused));

    // Mutate upstream payload and ETag before resuming.
    *behavior.payload.lock().unwrap() = payload_b;
    *behavior.etag.lock().unwrap() = Some("\"etag-beta\"".to_string());
    behavior.release_hold_gate();

    let (_cancel_tx2, cancel_rx2) = watch::channel(false);
    let outcome = run_http_download(db.clone(), req, cfg, cancel_rx2, None)
        .await
        .expect("resume after ETag change must restart cleanly and finish");
    assert!(outcome.restarted_due_to_validator_change);
    let final_bytes = std::fs::read(&outcome.final_path).expect("read final");
    assert_eq!(sha256_hex(&final_bytes), expected_sha_b);
}

#[tokio::test]
async fn transient_429_503_retries_succeed_and_403_404_classify_correctly() {
    let dir = tempdir().expect("tempdir");
    let payload = deterministic_bytes(64 * 1024, 5);
    let behavior = MockBehavior::new(payload.clone(), "\"retry-etag\"");
    *behavior.transient_statuses.lock().unwrap() = vec![(429, Some("0")), (503, None)];
    let addr = spawn_mock_http_server(behavior.clone()).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("retry.bin");
    let url = format!("http://{addr}/retry.bin");
    let dl_id = {
        let db = Database::open(&db_path).unwrap();
        insert_test_download(&db, &url, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(Database::open(&db_path).unwrap()));

    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 1,
        initial_backoff: Duration::from_millis(10),
        max_retries: 3,
        ..Default::default()
    };

    let (_tx, rx) = watch::channel(false);
    let outcome = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl_id,
            url: url.clone(),
            referrer_url: None,
            save_path: save_path.clone(),
            headers: BTreeMap::new(),
        },
        cfg.clone(),
        rx,
        None,
    )
    .await
    .expect("transient 429 and 503 should recover");
    assert_eq!(outcome.total_bytes, payload.len() as u64);

    // Test 403 -> BlockedOrExpired (e.g., Cloudflare challenge)
    *behavior.forced_terminal.lock().unwrap() = Some((403, vec![("cf-mitigated", "challenge")]));
    let dl_403 = insert_test_download(&db.lock().unwrap(), &url, &dir.path().join("blocked.bin"));
    let (_tx2, rx2) = watch::channel(false);
    let err_403 = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl_403,
            url: url.clone(),
            referrer_url: None,
            save_path: dir.path().join("blocked.bin"),
            headers: BTreeMap::new(),
        },
        cfg.clone(),
        rx2,
        None,
    )
    .await
    .expect_err("403 must fail");
    assert!(matches!(
        err_403,
        HttpEngineError::BlockedOrExpired { status: 403, .. }
    ));

    // Test 404 -> PermanentHttp
    *behavior.forced_terminal.lock().unwrap() = Some((404, Vec::new()));
    let dl_404 = insert_test_download(&db.lock().unwrap(), &url, &dir.path().join("missing.bin"));
    let (_tx3, rx3) = watch::channel(false);
    let err_404 = run_http_download(
        db,
        HttpDownloadRequest {
            download_id: dl_404,
            url,
            referrer_url: None,
            save_path: dir.path().join("missing.bin"),
            headers: BTreeMap::new(),
        },
        cfg,
        rx3,
        None,
    )
    .await
    .expect_err("404 must fail permanently");
    assert!(matches!(
        err_404,
        HttpEngineError::PermanentHttp { status: 404, .. }
    ));
}

#[test]
fn preflight_space_fat32_and_sleep_inhibitor_lifecycle() {
    assert_eq!(
        required_space_bytes(1_000, DownloadSourceKind::Direct),
        1_050
    );
    assert_eq!(required_space_bytes(1_000, DownloadSourceKind::Hls), 2_000);
    assert_eq!(required_space_bytes(1_000, DownloadSourceKind::Dash), 2_000);
    assert_eq!(
        required_space_bytes(1_000, DownloadSourceKind::Platform),
        2_000
    );
    assert_eq!(
        required_space_bytes(1_000, DownloadSourceKind::Torrent),
        1_050
    );

    assert!(check_fat32_limit("FAT32", FAT32_MAX_FILE_BYTES, Path::new("E:\\a.mp4")).is_ok());
    assert!(matches!(
        check_fat32_limit("FAT32", FAT32_MAX_FILE_BYTES + 1, Path::new("E:\\a.mp4")),
        Err(PreflightError::Fat32FileTooLarge { .. })
    ));
    assert!(check_fat32_limit("NTFS", FAT32_MAX_FILE_BYTES + 1, Path::new("C:\\a.mp4")).is_ok());

    let dir = tempdir().expect("tempdir");
    assert!(free_disk_space_bytes(dir.path()).expect("free space") > 0);
    let fs = volume_filesystem_name(dir.path()).expect("volume fs");
    assert!(!fs.is_empty());

    let sleep_coord = SleepCoordinator::new().expect("sleep coordinator");
    assert_eq!(sleep_coord.active_count(), 0);
    {
        let _g1 = sleep_coord.acquire().expect("acquire 1");
        assert_eq!(sleep_coord.active_count(), 1);
        {
            let _g2 = sleep_coord.acquire().expect("acquire 2");
            assert_eq!(sleep_coord.active_count(), 2);
        }
        assert_eq!(sleep_coord.active_count(), 1);
    }
    assert_eq!(sleep_coord.active_count(), 0);

    {
        let _global = SleepInhibitorGuard::acquire().expect("global sleep guard");
        assert!(active_sleep_inhibitor_count() >= 1);
    }

    // Pure HTTP helper assertions
    assert_eq!(parse_content_range_total("bytes 0-99/1234"), Some(1234));
    assert_eq!(parse_content_range_total("bytes 0-99/*"), None);
    assert!(validators_match(
        Some("\"a\""),
        Some("Mon"),
        Some("\"a\""),
        Some("Mon")
    ));
    assert!(!validators_match(Some("\"a\""), None, Some("\"b\""), None));
}

#[test]
fn smart_router_and_enqueue_ipc_round_trip() {
    assert_eq!(
        classify_download_route("https://cdn.example.com/live/master.m3u8?token=abc", None),
        (EngineRoute::M3u8Dl, DownloadSourceKind::Hls)
    );
    assert_eq!(
        classify_download_route("https://cdn.example.com/stream/manifest.mpd", None),
        (EngineRoute::M3u8Dl, DownloadSourceKind::Dash)
    );
    assert_eq!(
        classify_download_route("https://www.youtube.com/watch?v=dQw4w9WgXcQ", None),
        (EngineRoute::YtDlp, DownloadSourceKind::Platform)
    );
    assert_eq!(
        classify_download_route("https://www.facebook.com/reel/12345", None),
        (EngineRoute::YtDlp, DownloadSourceKind::Platform)
    );
    assert_eq!(
        classify_download_route("https://cdn.example.com/downloads/installer.exe", None),
        (EngineRoute::RustHttp, DownloadSourceKind::Direct)
    );
    assert_eq!(
        classify_download_route(
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
            None
        ),
        (EngineRoute::Torrent, DownloadSourceKind::Torrent)
    );
    assert_eq!(
        classify_download_route("https://releases.example.com/ubuntu.iso.torrent", None),
        (EngineRoute::Torrent, DownloadSourceKind::Torrent)
    );
    assert_eq!(
        classify_download_route(
            "https://cdn.example.com/blob",
            Some(DownloadSourceKind::Torrent)
        ),
        (EngineRoute::Torrent, DownloadSourceKind::Torrent)
    );

    let mut headers = BTreeMap::new();
    headers.insert("Referer".to_string(), "https://site.example/".to_string());
    let req = IpcRequest::EnqueueDownload {
        url: "https://cdn.example.com/master.m3u8".to_string(),
        audio_url: None,
        page_url: Some("https://site.example/watch".to_string()),
        title: Some("حلقة ١ — هاني منسي".to_string()),
        filename: None,
        source_kind: Some(DownloadSourceKind::Hls),
        format_preset: Some("mp4_720p".to_string()),
        format_selector: Some("bestvideo+bestaudio".to_string()),
        headers,
        cookies: vec![IpcCookie {
            domain: ".site.example".to_string(),
            include_subdomains: true,
            path: "/".to_string(),
            secure: true,
            expires_at: 1_900_000_000,
            name: "session".to_string(),
            value: "secret_cookie".to_string(),
        }],
        subtitles: vec![IpcSubtitle {
            url: "https://cdn.example.com/sub_ar.vtt".to_string(),
            language: Some("ar".to_string()),
            label: Some("Arabic".to_string()),
        }],
        one_click: Some(true),
    };
    let mut buf = Vec::new();
    write_frame(&mut buf, &req).expect("write_frame");
    let mut cursor = Cursor::new(buf);
    let decoded: Option<IpcRequest> = read_frame(&mut cursor).expect("read_frame");
    assert_eq!(decoded, Some(req));

    let resp = IpcResponse::DownloadAccepted {
        download_id: 42,
        filename: "episode.mp4".to_string(),
        source_kind: DownloadSourceKind::Hls,
    };
    let mut rbuf = Vec::new();
    write_frame(&mut rbuf, &resp).expect("write_frame");
    let mut rcursor = Cursor::new(rbuf);
    let rdecoded: Option<IpcResponse> = read_frame(&mut rcursor).expect("read_frame");
    assert_eq!(rdecoded, Some(resp));
}

#[tokio::test]
async fn dynamic_splitting_rescues_slow_segment_and_preserves_sha256() {
    let dir = tempdir().expect("tempdir");
    let payload = deterministic_bytes(2 * 1024 * 1024, 55);
    let expected_sha = sha256_hex(&payload);
    let mut behavior = MockBehavior::new(payload.clone(), "\"dyn-split-v1\"");
    behavior.chunk_size = 32 * 1024;
    *behavior.slow_first_range.lock().unwrap() = true;
    let addr = spawn_mock_http_server(behavior.clone()).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("split_test.mp4");
    let url = format!("http://{addr}/split_test.mp4");
    let dl_id = {
        let db = Database::open(&db_path).expect("open db");
        insert_test_download(&db, &url, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(
        Database::open(&db_path).expect("open db"),
    ));

    let (_tx, cancel_rx) = watch::channel(false);
    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 2,
        ..Default::default()
    };

    let outcome = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl_id,
            url,
            referrer_url: None,
            save_path,
            headers: BTreeMap::new(),
        },
        cfg,
        cancel_rx,
        None,
    )
    .await
    .expect("dynamic split download must complete intact");

    let written = std::fs::read(&outcome.final_path).expect("read final");
    assert_eq!(written.len(), payload.len());
    assert_eq!(sha256_hex(&written), expected_sha);

    let reqs = behavior.requests.lock().unwrap().clone();
    assert!(
        reqs.len() > 2,
        "expected dynamic in-half splitting to open > 2 GET requests, saw: {reqs:?}"
    );
}

#[tokio::test]
async fn chunked_range_requests_and_probe_direct_url_work() {
    let dir = tempdir().expect("tempdir");
    let payload = deterministic_bytes(640 * 1024, 33);
    let expected_sha = sha256_hex(&payload);
    let behavior = MockBehavior::new(payload.clone(), "\"chunk-etag\"");
    *behavior.extra_headers.lock().unwrap() = vec![
        (
            "Content-Disposition".to_string(),
            "attachment; filename*=UTF-8''%D9%81%D9%8A%D9%84%D9%85%20%D8%AA%D8%AC%D8%B1%D9%8A%D8%A8%D9%8A.mp4"
                .to_string(),
        ),
        ("Content-Type".to_string(), "video/mp4".to_string()),
    ];
    let addr = spawn_mock_http_server(behavior.clone()).await;

    let url = format!("http://{addr}/watch?id=99");
    let probed = probe_direct_url(&url, &BTreeMap::new(), true)
        .await
        .expect("probe_direct_url must succeed");
    assert_eq!(probed.filename, "فيلم تجريبي.mp4");
    assert_eq!(probed.total_bytes, Some(payload.len() as u64));
    assert!(probed.supports_range);
    assert_eq!(probed.content_type.as_deref(), Some("video/mp4"));

    behavior.requests.lock().unwrap().clear();

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("chunked.mp4");
    let dl_id = {
        let db = Database::open(&db_path).expect("open db");
        insert_test_download(&db, &url, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(
        Database::open(&db_path).expect("open db"),
    ));

    let (_tx, cancel_rx) = watch::channel(false);
    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 1,
        max_request_chunk_bytes: Some(256 * 1024),
        speed_limit_bps: Some(1_500_000),
        ..Default::default()
    };

    let outcome = run_http_download(
        db,
        HttpDownloadRequest {
            download_id: dl_id,
            url,
            referrer_url: None,
            save_path,
            headers: BTreeMap::new(),
        },
        cfg,
        cancel_rx,
        None,
    )
    .await
    .expect("chunked range download must succeed");

    let written = std::fs::read(&outcome.final_path).expect("read final");
    assert_eq!(sha256_hex(&written), expected_sha);

    let reqs = behavior.requests.lock().unwrap().clone();
    assert!(
        reqs.len() >= 3,
        "expected >= 3 chunked GET requests for 640KB / 256KB chunks, saw: {reqs:?}"
    );
}

#[tokio::test]
async fn speed_limit_bps_throttles_all_connections_together() {
    let dir = tempdir().expect("tempdir");
    let payload = deterministic_bytes(768 * 1024, 91);
    let expected_sha = sha256_hex(&payload);
    let behavior = MockBehavior::new(payload.clone(), "\"throttle-v1\"");
    let addr = spawn_mock_http_server(behavior).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("throttled.bin");
    let url = format!("http://{addr}/throttled.bin");
    let dl_id = {
        let db = Database::open(&db_path).expect("open db");
        insert_test_download(&db, &url, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(
        Database::open(&db_path).expect("open db"),
    ));

    let (_tx, cancel_rx) = watch::channel(false);
    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 3,
        // 768 KB at 384 KB/s (shared by 3 connections) must take well over 1 second.
        speed_limit_bps: Some(384 * 1024),
        ..Default::default()
    };

    let started = std::time::Instant::now();
    let outcome = run_http_download(
        db,
        HttpDownloadRequest {
            download_id: dl_id,
            url,
            referrer_url: None,
            save_path,
            headers: BTreeMap::new(),
        },
        cfg,
        cancel_rx,
        None,
    )
    .await
    .expect("throttled download must complete");
    let elapsed = started.elapsed();

    let written = std::fs::read(&outcome.final_path).expect("read final");
    assert_eq!(sha256_hex(&written), expected_sha);
    assert!(
        elapsed >= Duration::from_millis(1_300),
        "shared rate limiter must throttle total throughput, finished in {elapsed:?}"
    );
}

#[test]
fn ntfs_sparse_flag_enables_cleanly_on_temp_file() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("sparse_test.hmdm.part");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(true)
        .open(&path)
        .expect("open temp file");

    let enabled = enable_ntfs_sparse(&file).expect("enable_ntfs_sparse must not error");
    let fs = volume_filesystem_name(dir.path()).expect("volume fs");
    if fs.eq_ignore_ascii_case("NTFS") {
        assert!(enabled, "FSCTL_SET_SPARSE must return Ok(true) on NTFS");
    }
}

#[tokio::test]
async fn part_file_survives_403_404_410_and_error_untouched() {
    let dir = tempdir().expect("tempdir");
    let payload = deterministic_bytes(1024 * 1024, 61);
    let behavior = MockBehavior::new(payload.clone(), "\"survive-etag\"");
    behavior.set_hold_after_bytes(384 * 1024);
    let addr = spawn_mock_http_server(behavior.clone()).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("important.iso");
    let url = format!("http://{addr}/important.iso");
    let dl_id = {
        let db = Database::open(&db_path).unwrap();
        insert_test_download(&db, &url, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(Database::open(&db_path).unwrap()));

    let (cancel_tx, cancel_rx) = watch::channel(false);
    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<HttpProgressEvent>();
    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 2,
        checkpoint_interval: Duration::from_millis(25),
        max_retries: 1,
        initial_backoff: Duration::from_millis(5),
        ..Default::default()
    };
    let req = HttpDownloadRequest {
        download_id: dl_id,
        url: url.clone(),
        referrer_url: None,
        save_path: save_path.clone(),
        headers: BTreeMap::new(),
    };

    tokio::spawn(async move {
        while let Some(evt) = prog_rx.recv().await {
            if evt.downloaded_bytes >= 128 * 1024 {
                let _ = cancel_tx.send(true);
                break;
            }
        }
    });

    let err = run_http_download(
        db.clone(),
        req.clone(),
        cfg.clone(),
        cancel_rx,
        Some(prog_tx),
    )
    .await
    .expect_err("must pause");
    assert!(matches!(err, HttpEngineError::Paused));

    let part_path = part_path_for(&save_path).expect("part_path");
    assert!(part_path.is_file());
    let before_bytes = std::fs::read(&part_path).expect("read part file");
    let before_sha = sha256_hex(&before_bytes);
    assert!(!before_bytes.is_empty());

    // Now simulate 403, 404, 410, and 500 errors on resume — .hmdm.part MUST NEVER be deleted or modified!
    behavior.release_hold_gate();
    for status in [403u16, 404, 410, 500] {
        *behavior.forced_terminal.lock().unwrap() = Some((status, Vec::new()));
        let (_tx, rx) = watch::channel(false);
        let res = run_http_download(db.clone(), req.clone(), cfg.clone(), rx, None).await;
        assert!(res.is_err(), "HTTP {status} must error");
        assert!(
            part_path.is_file(),
            ".hmdm.part MUST survive HTTP {status} untouched"
        );
        let after_bytes = std::fs::read(&part_path).expect("read part after error");
        assert_eq!(
            sha256_hex(&after_bytes),
            before_sha,
            ".hmdm.part content changed after HTTP {status}"
        );
    }
}

#[tokio::test]
async fn refresh_link_resumes_seamlessly_across_new_url_and_etag_when_64kb_overlap_matches() {
    let dir = tempdir().expect("tempdir");
    let payload = deterministic_bytes(1024 * 1024 + 512, 83);
    let expected_sha = sha256_hex(&payload);

    let behavior_old = MockBehavior::new(payload.clone(), "\"old-cdn-etag\"");
    behavior_old.set_hold_after_bytes(384 * 1024);
    let addr_old = spawn_mock_http_server(behavior_old.clone()).await;

    let behavior_new = MockBehavior::new(payload.clone(), "\"completely-different-etag\"");
    *behavior_new.last_modified.lock().unwrap() = Some("Fri, 19 Dec 2026 12:00:00 GMT".to_string());
    let addr_new = spawn_mock_http_server(behavior_new.clone()).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("refreshed_movie.mp4");
    let url_old = format!("http://{addr_old}/mirror1/movie.mp4?token=expired");
    let url_new = format!("http://{addr_new}/mirror2/movie.mp4?token=fresh");

    let dl_id = {
        let db = Database::open(&db_path).unwrap();
        insert_test_download(&db, &url_old, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(Database::open(&db_path).unwrap()));

    let (cancel_tx, cancel_rx) = watch::channel(false);
    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<HttpProgressEvent>();
    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 2,
        checkpoint_interval: Duration::from_millis(25),
        ..Default::default()
    };

    tokio::spawn(async move {
        while let Some(evt) = prog_rx.recv().await {
            if evt.downloaded_bytes >= 256 * 1024 {
                let _ = cancel_tx.send(true);
                break;
            }
        }
    });

    let err = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl_id,
            url: url_old,
            referrer_url: None,
            save_path: save_path.clone(),
            headers: BTreeMap::new(),
        },
        cfg.clone(),
        cancel_rx,
        Some(prog_tx),
    )
    .await
    .expect_err("initial download must pause");
    assert!(matches!(err, HttpEngineError::Paused));

    // Refresh link in DB (clears final_url, updates url, preserves segments & .hmdm.part).
    db.lock()
        .unwrap()
        .refresh_download_link(dl_id, &url_new, None)
        .expect("refresh_download_link");

    let (_tx2, rx2) = watch::channel(false);
    let outcome = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl_id,
            url: url_new.clone(),
            referrer_url: None,
            save_path: save_path.clone(),
            headers: BTreeMap::new(),
        },
        cfg,
        rx2,
        None,
    )
    .await
    .expect("Refresh Link resume with matching 64KB overlap must succeed");

    assert!(
        !outcome.restarted_due_to_validator_change,
        "must NOT restart from byte 0 when 64KB overlap matches"
    );
    assert_eq!(outcome.final_url, url_new);
    let written = std::fs::read(&outcome.final_path).expect("read final file");
    assert_eq!(sha256_hex(&written), expected_sha);

    // Ensure the new server did NOT receive a restart-from-zero `bytes=0-` request.
    let new_reqs = behavior_new.requests.lock().unwrap().clone();
    assert!(
        !new_reqs
            .iter()
            .any(|r| r.range.as_deref() == Some("bytes=0-")),
        "expected seamless ranged resume without bytes=0- restart, saw: {new_reqs:?}"
    );
}

#[tokio::test]
async fn refresh_link_rejects_mismatched_bytes_and_preserves_part_file_untouched() {
    let dir = tempdir().expect("tempdir");
    let payload_a = deterministic_bytes(1024 * 1024, 19);
    // Same total size as payload_a, completely different byte content & ETag!
    let payload_b = deterministic_bytes(1024 * 1024, 211);

    let behavior_old = MockBehavior::new(payload_a.clone(), "\"etag-original\"");
    behavior_old.set_hold_after_bytes(384 * 1024);
    let addr_old = spawn_mock_http_server(behavior_old).await;

    let behavior_wrong = MockBehavior::new(payload_b, "\"etag-wrong-file\"");
    let addr_wrong = spawn_mock_http_server(behavior_wrong).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("verify_mismatch.bin");
    let url_old = format!("http://{addr_old}/correct.bin");
    let url_wrong = format!("http://{addr_wrong}/wrong.bin");

    let dl_id = {
        let db = Database::open(&db_path).unwrap();
        insert_test_download(&db, &url_old, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(Database::open(&db_path).unwrap()));

    let (cancel_tx, cancel_rx) = watch::channel(false);
    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<HttpProgressEvent>();
    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 2,
        checkpoint_interval: Duration::from_millis(25),
        ..Default::default()
    };

    tokio::spawn(async move {
        while let Some(evt) = prog_rx.recv().await {
            if evt.downloaded_bytes >= 200 * 1024 {
                let _ = cancel_tx.send(true);
                break;
            }
        }
    });

    let err = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl_id,
            url: url_old,
            referrer_url: None,
            save_path: save_path.clone(),
            headers: BTreeMap::new(),
        },
        cfg.clone(),
        cancel_rx,
        Some(prog_tx),
    )
    .await
    .expect_err("must pause");
    assert!(matches!(err, HttpEngineError::Paused));

    let part_path = part_path_for(&save_path).expect("part_path");
    let part_before_sha = sha256_hex(&std::fs::read(&part_path).expect("read part"));
    let segs_before = db.lock().unwrap().list_segments(dl_id).unwrap();

    db.lock()
        .unwrap()
        .refresh_download_link(dl_id, &url_wrong, None)
        .expect("refresh_download_link");

    let (_tx2, rx2) = watch::channel(false);
    let mismatch_err = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl_id,
            url: url_wrong,
            referrer_url: None,
            save_path: save_path.clone(),
            headers: BTreeMap::new(),
        },
        cfg,
        rx2,
        None,
    )
    .await
    .expect_err("mismatched bytes must fail with RefreshContentMismatch");

    assert!(
        matches!(mismatch_err, HttpEngineError::RefreshContentMismatch { .. }),
        "expected RefreshContentMismatch, got: {mismatch_err:?}"
    );
    assert!(part_path.is_file(), ".hmdm.part MUST be preserved");
    assert_eq!(
        sha256_hex(&std::fs::read(&part_path).expect("read part after mismatch")),
        part_before_sha,
        ".hmdm.part bytes MUST remain untouched"
    );
    let segs_after = db.lock().unwrap().list_segments(dl_id).unwrap();
    assert_eq!(
        segs_after.len(),
        segs_before.len(),
        "segments MUST NOT be cleared on RefreshContentMismatch"
    );
}

#[tokio::test]
async fn site_connections_persists_degraded_cap_on_429_and_clamps_subsequent_download() {
    let dir = tempdir().expect("tempdir");
    let payload = Arc::new(deterministic_bytes(1024 * 1024, 73));
    let expected_sha = sha256_hex(&payload);
    let active_conns = Arc::new(AtomicUsize::new(0));
    let max_seen_conns = Arc::new(AtomicUsize::new(0));
    let rejected_429_count = Arc::new(AtomicUsize::new(0));
    let max_allowed = 2usize;

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");

    let srv_payload = Arc::clone(&payload);
    let srv_active = Arc::clone(&active_conns);
    let srv_max_seen = Arc::clone(&max_seen_conns);
    let srv_429 = Arc::clone(&rejected_429_count);
    let srv = tokio::spawn(async move {
        struct ConnGuard(Arc<AtomicUsize>);
        impl Drop for ConnGuard {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let data = Arc::clone(&srv_payload);
            let active = Arc::clone(&srv_active);
            let max_seen = Arc::clone(&srv_max_seen);
            let count_429 = Arc::clone(&srv_429);
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                let cur = active.fetch_add(1, Ordering::SeqCst) + 1;
                let _guard = ConnGuard(Arc::clone(&active));
                max_seen.fetch_max(cur, Ordering::SeqCst);

                if cur > max_allowed {
                    count_429.fetch_add(1, Ordering::SeqCst);
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    return;
                }

                let req_str = String::from_utf8_lossy(&buf[..n]);
                let range_hdr = req_str
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                    .and_then(|l| l.split_once(':'))
                    .map(|(_, v)| v.trim().to_string());
                let total = data.len();
                let (s, e) = range_hdr
                    .as_deref()
                    .and_then(|r| parse_range_header(r, total))
                    .unwrap_or((0, total - 1));
                let slice = &data[s..=e];
                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{e}/{total}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                // Stream slowly enough so concurrent connections overlap.
                for chunk in slice.chunks(32 * 1024) {
                    tokio::time::sleep(Duration::from_millis(12)).await;
                    if sock.write_all(chunk).await.is_err() {
                        break;
                    }
                }
            });
        }
    });

    let db_path = dir.path().join("hmdm.sqlite");
    let db = Arc::new(std::sync::Mutex::new(Database::open(&db_path).unwrap()));

    let url1 = format!("http://{addr}/file1.bin");
    let save1 = dir.path().join("file1.bin");
    let dl1 = insert_test_download(&db.lock().unwrap(), &url1, &save1);

    let cfg1 = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 4,
        max_retries: 1,
        initial_backoff: Duration::from_millis(5),
        ..Default::default()
    };
    let (_tx1, rx1) = watch::channel(false);
    let out1 = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl1,
            url: url1,
            referrer_url: None,
            save_path: save1,
            headers: BTreeMap::new(),
        },
        cfg1,
        rx1,
        None,
    )
    .await
    .expect("first download must gracefully degrade and finish intact");
    assert_eq!(
        sha256_hex(&std::fs::read(&out1.final_path).unwrap()),
        expected_sha
    );

    let learned_cap = db
        .lock()
        .unwrap()
        .get_site_max_connections("127.0.0.1")
        .expect("query site_connections")
        .expect("degraded host cap must be persisted in site_connections");
    assert!(
        learned_cap <= max_allowed,
        "expected persisted cap <= {max_allowed}, got {learned_cap}"
    );

    // Reset counters and run a second download requesting 6 connections — must be clamped!
    max_seen_conns.store(0, Ordering::SeqCst);
    rejected_429_count.store(0, Ordering::SeqCst);

    let url2 = format!("http://{addr}/file2.bin");
    let save2 = dir.path().join("file2.bin");
    let dl2 = insert_test_download(&db.lock().unwrap(), &url2, &save2);
    let cfg2 = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 6,
        max_retries: 1,
        initial_backoff: Duration::from_millis(5),
        ..Default::default()
    };
    let (_tx2, rx2) = watch::channel(false);
    let out2 = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl2,
            url: url2,
            referrer_url: None,
            save_path: save2,
            headers: BTreeMap::new(),
        },
        cfg2,
        rx2,
        None,
    )
    .await
    .expect("clamped second download must succeed");

    srv.abort();
    assert_eq!(
        sha256_hex(&std::fs::read(&out2.final_path).unwrap()),
        expected_sha
    );
    assert!(
        max_seen_conns.load(Ordering::SeqCst) <= learned_cap,
        "second download exceeded learned cap {learned_cap}: saw {} concurrent conns",
        max_seen_conns.load(Ordering::SeqCst)
    );
    assert_eq!(
        rejected_429_count.load(Ordering::SeqCst),
        0,
        "clamped second download should trigger zero 429s"
    );
}

#[tokio::test]
async fn ua_fallback_retry_recovers_from_custom_ua_403() {
    let dir = tempdir().expect("tempdir");
    let payload = Arc::new(deterministic_bytes(128 * 1024, 37));
    let expected_sha = sha256_hex(&payload);
    let seen_headers: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");

    let srv_payload = Arc::clone(&payload);
    let srv_seen = Arc::clone(&seen_headers);
    let srv = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let data = Arc::clone(&srv_payload);
            let seen = Arc::clone(&srv_seen);
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                let req_str = String::from_utf8_lossy(&buf[..n]).to_string();
                seen.lock().unwrap().push(req_str.clone());
                let lower = req_str.to_ascii_lowercase();
                let has_sec_fetch = lower.contains("sec-fetch-");
                let has_app_ua = req_str.contains(APP_FALLBACK_USER_AGENT);
                if has_sec_fetch || !has_app_ua {
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    return;
                }

                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    data.len() - 1,
                    data.len(),
                    data.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(&data).await;
            });
        }
    });

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("ua_recovered.bin");
    let url = format!("http://{addr}/protected.bin");
    let dl_id = {
        let db = Database::open(&db_path).unwrap();
        insert_test_download(&db, &url, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(Database::open(&db_path).unwrap()));

    let mut custom_headers = BTreeMap::new();
    custom_headers.insert(
        "User-Agent".to_string(),
        "Mozilla/5.0 (Windows NT 10.0) Chrome/131.0".to_string(),
    );
    custom_headers.insert("Sec-Fetch-Mode".to_string(), "navigate".to_string());
    custom_headers.insert("Sec-Fetch-Site".to_string(), "cross-site".to_string());

    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 1,
        ua_fallback_retry: true,
        ..Default::default()
    };
    let (_tx, rx) = watch::channel(false);
    let outcome = run_http_download(
        db,
        HttpDownloadRequest {
            download_id: dl_id,
            url,
            referrer_url: None,
            save_path,
            headers: custom_headers,
        },
        cfg,
        rx,
        None,
    )
    .await
    .expect("UA fallback retry must recover from custom-UA 403");

    srv.abort();
    assert_eq!(
        sha256_hex(&std::fs::read(&outcome.final_path).unwrap()),
        expected_sha
    );
    let recorded = seen_headers.lock().unwrap().clone();
    assert_eq!(recorded.len(), 2, "expected initial 403 + 1 fallback retry");
    assert!(recorded[0].to_ascii_lowercase().contains("sec-fetch-mode"));
    assert!(!recorded[1].to_ascii_lowercase().contains("sec-fetch-"));
    assert!(recorded[1].contains(APP_FALLBACK_USER_AGENT));
}

#[tokio::test]
async fn permanent_http_sets_downloaded_zero_true_on_404_and_410_at_byte_0() {
    let dir = tempdir().expect("tempdir");
    let payload = deterministic_bytes(64 * 1024, 9);
    let behavior = MockBehavior::new(payload, "\"perm-etag\"");
    let addr = spawn_mock_http_server(behavior.clone()).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let db = Arc::new(std::sync::Mutex::new(Database::open(&db_path).unwrap()));
    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 1,
        ..Default::default()
    };

    for status in [404u16, 410] {
        *behavior.forced_terminal.lock().unwrap() = Some((status, Vec::new()));
        let save_path = dir.path().join(format!("gone_{status}.bin"));
        let url = format!("http://{addr}/gone_{status}.bin");
        let dl_id = insert_test_download(&db.lock().unwrap(), &url, &save_path);
        let (_tx, rx) = watch::channel(false);
        let err = run_http_download(
            db.clone(),
            HttpDownloadRequest {
                download_id: dl_id,
                url,
                referrer_url: None,
                save_path,
                headers: BTreeMap::new(),
            },
            cfg.clone(),
            rx,
            None,
        )
        .await
        .expect_err("404/410 must fail");
        assert!(
            matches!(
                err,
                HttpEngineError::PermanentHttp {
                    status: s,
                    downloaded_zero: true,
                    ..
                } if s == status
            ),
            "expected PermanentHttp with downloaded_zero=true for HTTP {status}, got: {err:?}"
        );
    }
}

#[tokio::test]
async fn resume_validator_change_preserves_part_file_by_default() {
    let dir = tempdir().expect("tempdir");
    let payload_a = deterministic_bytes(512 * 1024, 15);
    let behavior = MockBehavior::new(payload_a.clone(), "\"etag-v1\"");
    behavior.set_hold_after_bytes(256 * 1024);
    let addr = spawn_mock_http_server(behavior.clone()).await;

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("preserve.bin");
    let part_path = part_path_for(&save_path).expect("part path");
    let url = format!("http://{addr}/preserve.bin");

    let dl_id = {
        let db = Database::open(&db_path).unwrap();
        insert_test_download(&db, &url, &save_path)
    };
    let db = Arc::new(std::sync::Mutex::new(Database::open(&db_path).unwrap()));

    let (cancel_tx, cancel_rx) = watch::channel(false);
    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<HttpProgressEvent>();
    let cfg = HttpEngineConfig {
        allow_insecure_loopback: true,
        segment_count: 1,
        checkpoint_interval: Duration::from_millis(20),
        ..Default::default()
    };
    let req = HttpDownloadRequest {
        download_id: dl_id,
        url,
        referrer_url: None,
        save_path: save_path.clone(),
        headers: BTreeMap::new(),
    };
    tokio::spawn(async move {
        while let Some(evt) = prog_rx.recv().await {
            if evt.downloaded_bytes >= 128 * 1024 {
                let _ = cancel_tx.send(true);
                break;
            }
        }
    });
    let _ = run_http_download(
        db.clone(),
        req.clone(),
        cfg.clone(),
        cancel_rx,
        Some(prog_tx),
    )
    .await
    .expect_err("must pause");
    let bytes_before = std::fs::read(&part_path).expect("part file exists after pause");
    assert!(bytes_before.len() >= 128 * 1024);

    // Captive portal simulation: server now answers 200 OK HTML (no range support, different size).
    behavior.release_hold_gate();
    *behavior.support_range.lock().unwrap() = false;
    *behavior.payload.lock().unwrap() = b"<html>Captive Portal Login</html>".to_vec();
    *behavior.etag.lock().unwrap() = Some("\"portal-html\"".to_string());

    let (_tx2, rx2) = watch::channel(false);
    let err = run_http_download(db.clone(), req, cfg, rx2, None)
        .await
        .expect_err("default resume must refuse truncating on server change");
    assert!(
        matches!(err, HttpEngineError::ServerChanged { .. }),
        "got: {err:?}"
    );
    let bytes_after = std::fs::read(&part_path).expect("part file must NOT be deleted");
    assert_eq!(
        bytes_after, bytes_before,
        "partial bytes must NOT be truncated"
    );
    let rec = db.lock().unwrap().get_download(dl_id).unwrap().unwrap();
    assert_eq!(rec.status, DownloadStatus::NeedsRefresh);
    assert_eq!(rec.error_code.as_deref(), Some("SERVER_CHANGED"));
}

#[tokio::test]
async fn resume_all_segments_already_completed_finalizes_without_truncating() {
    let dir = tempdir().expect("tempdir");
    let payload = deterministic_bytes(128 * 1024, 23);
    let expected_sha = sha256_hex(&payload);
    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("recovered.bin");
    let part_path = part_path_for(&save_path).expect("part path");
    std::fs::write(&part_path, &payload).expect("write completed part");

    let dl_id = {
        let mut db = Database::open(&db_path).unwrap();
        let id = insert_test_download(&db, "http://127.0.0.1:9/unreachable.bin", &save_path);
        db.update_download_metadata(
            id,
            Some("http://127.0.0.1:9/unreachable.bin"),
            "recovered.bin",
            &save_path.display().to_string(),
            Some(payload.len() as i64),
            false,
            Some("\"done\""),
            None,
            true,
        )
        .unwrap();
        db.upsert_segments(
            id,
            &[core_engine::db::SegmentInput {
                segment_index: 0,
                start_byte: 0,
                end_byte: Some(payload.len() as i64 - 1),
                downloaded_bytes: payload.len() as i64,
                state: SegmentState::Completed,
            }],
        )
        .unwrap();
        id
    };
    let db = Arc::new(std::sync::Mutex::new(Database::open(&db_path).unwrap()));
    let (_tx, rx) = watch::channel(false);
    let outcome = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl_id,
            url: "http://127.0.0.1:9/unreachable.bin".to_string(),
            referrer_url: None,
            save_path: save_path.clone(),
            headers: BTreeMap::new(),
        },
        HttpEngineConfig {
            allow_insecure_loopback: true,
            ..Default::default()
        },
        rx,
        None,
    )
    .await
    .expect("must recover completed part without hitting network or truncating");

    assert_eq!(
        sha256_hex(&std::fs::read(&outcome.final_path).unwrap()),
        expected_sha
    );
    assert!(!part_path.exists());
}

#[tokio::test]
async fn content_range_mismatched_start_offset_is_rejected_without_corruption() {
    let dir = tempdir().expect("tempdir");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().unwrap();
    let payload = deterministic_bytes(256 * 1024, 41);

    // Server ignores start offset on the second request and always replies bytes 0-..
    let srv = tokio::spawn({
        let payload = payload.clone();
        async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let payload = payload.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let _ = sock.read(&mut buf).await;
                    let total = payload.len();
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{total}\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n",
                        total - 1
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(&payload).await;
                });
            }
        }
    });

    let db_path = dir.path().join("hmdm.sqlite");
    let save_path = dir.path().join("bad_range.bin");
    let part_path = part_path_for(&save_path).expect("part path");
    std::fs::write(&part_path, &payload[..128 * 1024]).expect("write part");
    let url = format!("http://{addr}/bad_range.bin");

    let dl_id = {
        let mut db = Database::open(&db_path).unwrap();
        let id = insert_test_download(&db, &url, &save_path);
        db.update_download_metadata(
            id,
            Some(&url),
            "bad_range.bin",
            &save_path.display().to_string(),
            Some(payload.len() as i64),
            false,
            Some("\"r\""),
            None,
            true,
        )
        .unwrap();
        db.upsert_segments(
            id,
            &[core_engine::db::SegmentInput {
                segment_index: 0,
                start_byte: 0,
                end_byte: Some(payload.len() as i64 - 1),
                downloaded_bytes: 128 * 1024,
                state: SegmentState::Pending,
            }],
        )
        .unwrap();
        id
    };

    let db = Arc::new(std::sync::Mutex::new(Database::open(&db_path).unwrap()));
    let (_tx, rx) = watch::channel(false);
    let err = run_http_download(
        db,
        HttpDownloadRequest {
            download_id: dl_id,
            url,
            referrer_url: None,
            save_path,
            headers: BTreeMap::new(),
        },
        HttpEngineConfig {
            allow_insecure_loopback: true,
            segment_count: 1,
            ..Default::default()
        },
        rx,
        None,
    )
    .await
    .expect_err("mismatched Content-Range start offset must fail");
    srv.abort();
    assert!(
        matches!(
            err,
            HttpEngineError::TransientHttp {
                status: Some(206),
                ..
            }
        ),
        "got: {err:?}"
    );
    assert_eq!(std::fs::read(&part_path).unwrap().len(), 128 * 1024);
}
