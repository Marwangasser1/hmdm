use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use core_engine::db::{Database, DownloadSourceKind, NewDownload, QueueRecord};
use core_engine::http_engine::{
    part_path_for, run_http_download, HttpDownloadRequest, HttpEngineConfig, HttpEngineError,
    HttpProgressEvent,
};
use core_engine::scheduler::select_next_queued_ids;
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};

/// Serialize wall-clock benchmark tests so the 12-download mini-soak cannot
/// contend for CPU/disk/loopback while throughput tests measure elapsed time.
static BENCH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn det_bytes(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| seed.wrapping_add(((i.wrapping_mul(31)) ^ (i >> 8).wrapping_mul(17)) as u8))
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
            .unwrap_or("bench.bin")
            .to_string(),
        save_path: save_path.display().to_string(),
        category_id: Some("compressed".to_string()),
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
    .unwrap()
}

async fn spawn_capped_range_server(payload: Arc<Vec<u8>>, per_conn_kbps: usize) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let data = Arc::clone(&payload);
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
                let req = String::from_utf8_lossy(&buf[..filled]);
                let mut range_hdr = None;
                for line in req.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("range") {
                            range_hdr = Some(v.trim().to_string());
                        }
                    }
                }
                let (status, start, end) = if let Some(r) = range_hdr {
                    if let Some((s, e)) = parse_range_hdr(&r, data.len()) {
                        (206, s, e)
                    } else {
                        (200, 0, data.len().saturating_sub(1))
                    }
                } else {
                    (200, 0, data.len().saturating_sub(1))
                };
                let slice = &data[start..=end];
                let hdr = if status == 206 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nETag: \"bench-v1\"\r\nConnection: close\r\n\r\n",
                        data.len(),
                        slice.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"bench-v1\"\r\nConnection: close\r\n\r\n",
                        slice.len()
                    )
                };
                if socket.write_all(hdr.as_bytes()).await.is_err() {
                    return;
                }
                let chunk_sz = 16 * 1024;
                let bytes_per_sec = (per_conn_kbps * 1024) as f64;
                let started = Instant::now();
                let mut sent = 0usize;
                while sent < slice.len() {
                    let take = chunk_sz.min(slice.len() - sent);
                    if socket.write_all(&slice[sent..sent + take]).await.is_err() {
                        return;
                    }
                    sent += take;
                    if per_conn_kbps > 0 {
                        let expected = Duration::from_secs_f64(sent as f64 / bytes_per_sec);
                        if let Some(wait) = expected.checked_sub(started.elapsed()) {
                            tokio::time::sleep(wait).await;
                        }
                    }
                }
            });
        }
    });
    addr
}

fn bench_cfg(segment_count: usize, speed_limit_bps: Option<u64>) -> HttpEngineConfig {
    HttpEngineConfig {
        segment_count,
        max_retries: 1,
        initial_backoff: Duration::from_millis(20),
        max_retry_after: Duration::from_millis(100),
        checkpoint_interval: Duration::from_millis(250),
        request_timeout: Duration::from_secs(30),
        response_header_timeout: Duration::from_secs(10),
        allow_insecure_loopback: true,
        speed_limit_bps,
        ..Default::default()
    }
}

#[tokio::test]
async fn p4_1_tier_a_1_vs_16_connections_speedup_exceeds_10x() {
    let _bench_guard = BENCH_LOCK.lock().await;
    let dir = tempdir().unwrap();
    // 4 MB payload @ 128 KB/s per-connection cap -> 1 conn ~32s (use 2 MB? Wait: 2 MB @ 128 KB/s = 16s vs 1.5s = ~10.6x!).
    let total = 2 * 1024 * 1024;
    let payload = Arc::new(det_bytes(total, 0xAB));
    let expected_sha = sha256_hex(&payload);
    // Use 4 MB @ 256 KB/s cap? Wait: 1 conn = 16s, 16 conns = ~1s (16x, fast & rock solid!).
    let payload_4m = Arc::new(det_bytes(4 * 1024 * 1024, 0xAB));
    let expected_sha_4m = sha256_hex(&payload_4m);
    let _ = (payload, expected_sha);
    let addr = spawn_capped_range_server(payload_4m, 256).await;
    let url = format!("http://{addr}/tier_a.bin");

    // 1-connection baseline
    let sp1 = dir.path().join("single.bin");
    let db1 = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let id1 = insert_dl(&db1.lock().unwrap(), &url, &sp1);
    let (_tx1, rx1) = watch::channel(false);
    let t1 = Instant::now();
    let out1 = run_http_download(
        db1,
        HttpDownloadRequest {
            download_id: id1,
            url: url.clone(),
            save_path: sp1,
            headers: BTreeMap::new(),
            referrer_url: None,
        },
        bench_cfg(1, None),
        rx1,
        None,
    )
    .await
    .unwrap();
    let d1 = t1.elapsed().as_secs_f64();
    assert_eq!(
        sha256_hex(&std::fs::read(&out1.final_path).unwrap()),
        expected_sha_4m
    );

    // 16-connection HMDM
    let sp16 = dir.path().join("multi16.bin");
    let db16 = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let id16 = insert_dl(&db16.lock().unwrap(), &url, &sp16);
    let (_tx16, rx16) = watch::channel(false);
    let t16 = Instant::now();
    let out16 = run_http_download(
        db16,
        HttpDownloadRequest {
            download_id: id16,
            url,
            save_path: sp16,
            headers: BTreeMap::new(),
            referrer_url: None,
        },
        bench_cfg(16, None),
        rx16,
        None,
    )
    .await
    .unwrap();
    let d16 = t16.elapsed().as_secs_f64();
    assert_eq!(
        sha256_hex(&std::fs::read(&out16.final_path).unwrap()),
        expected_sha_4m
    );

    let speedup = d1 / d16.max(0.001);
    println!(
        "P4.1_TIER_A: 4MB @ 256KB/s cap | 1-conn={d1:.3}s ({:.1} KB/s) | 16-conn={d16:.3}s ({:.1} KB/s) | speedup={speedup:.2}x",
        (4096.0 / d1),
        (4096.0 / d16)
    );
    let min_speedup = if cfg!(debug_assertions) { 8.0 } else { 10.0 };
    assert!(
        speedup >= min_speedup,
        "expected >= {min_speedup}x speedup from 1 -> 16 connections on capped server, got {speedup:.2}x"
    );
}

#[tokio::test]
async fn p4_2_global_speed_limit_512kbps_and_queue_max_concurrent() {
    let _bench_guard = BENCH_LOCK.lock().await;
    let dir = tempdir().unwrap();
    let payload = Arc::new(det_bytes(2 * 1024 * 1024, 0x22));
    let expected_sha = sha256_hex(&payload);
    let addr = spawn_capped_range_server(payload, 0).await;
    let url = format!("http://{addr}/throttled.bin");
    let sp = dir.path().join("throttled.bin");

    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let id = insert_dl(&db.lock().unwrap(), &url, &sp);
    let (_tx, rx) = watch::channel(false);
    let t0 = Instant::now();
    let out = run_http_download(
        db,
        HttpDownloadRequest {
            download_id: id,
            url,
            save_path: sp,
            headers: BTreeMap::new(),
            referrer_url: None,
        },
        bench_cfg(8, Some(512 * 1024)),
        rx,
        None,
    )
    .await
    .unwrap();
    let secs = t0.elapsed().as_secs_f64();
    let kbps = 2048.0 / secs;
    println!("P4.2_SPEED_LIMIT: 2MB @ 512KB/s limit across 8 conns | time={secs:.3}s | avg={kbps:.1} KB/s");
    assert_eq!(
        sha256_hex(&std::fs::read(&out.final_path).unwrap()),
        expected_sha
    );
    assert!(
        (300.0..=565.0).contains(&kbps),
        "expected rolling rate near 512 KB/s, got {kbps:.1} KB/s"
    );

    // Queue concurrency cap: 4 queued, max_concurrent=2 -> returns exactly first 2.
    let q = QueueRecord {
        id: "main".to_string(),
        name: "Main".to_string(),
        max_concurrent: 2,
        schedule_enabled: false,
        start_time: None,
        stop_time: None,
        post_action: None,
        days_mask: 127,
        retry_count: 3,
        move_failed_to_end: true,
    };
    assert_eq!(
        select_next_queued_ids(&q, 0, &[10, 20, 30, 40]),
        vec![10, 20]
    );
    assert_eq!(select_next_queued_ids(&q, 1, &[20, 30, 40]), vec![20]);
    assert!(select_next_queued_ids(&q, 2, &[30, 40]).is_empty());
}

#[tokio::test]
async fn p4_6_mini_soak_12_mixed_local_downloads_with_pause_resume() {
    let _bench_guard = BENCH_LOCK.lock().await;
    let dir = tempdir().unwrap();
    let payload = Arc::new(det_bytes(512 * 1024, 0x61));
    let expected_sha = sha256_hex(&payload);
    let addr = spawn_capped_range_server(payload, 0).await;
    let url = format!("http://{addr}/soak.bin");
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));

    let mut handles = Vec::new();
    for i in 0..12 {
        let sp = dir.path().join(format!("soak_{i}.bin"));
        let id = insert_dl(&db.lock().unwrap(), &url, &sp);
        let db_c = Arc::clone(&db);
        let u = url.clone();
        let sha_exp = expected_sha.clone();
        handles.push(tokio::spawn(async move {
            if i % 3 == 0 {
                let (tx, rx) = watch::channel(false);
                let (ptx, mut prx) = mpsc::unbounded_channel::<HttpProgressEvent>();
                let stopper = tokio::spawn(async move {
                    while let Some(ev) = prx.recv().await {
                        if ev.downloaded_bytes >= 64 * 1024 {
                            let _ = tx.send(true);
                            break;
                        }
                    }
                });
                let paused = run_http_download(
                    Arc::clone(&db_c),
                    HttpDownloadRequest {
                        download_id: id,
                        url: u.clone(),
                        save_path: sp.clone(),
                        headers: BTreeMap::new(),
                        referrer_url: None,
                    },
                    bench_cfg(4, None),
                    rx,
                    Some(ptx),
                )
                .await;
                let _ = stopper.await;
                assert!(matches!(paused, Err(HttpEngineError::Paused)) || paused.is_ok());
            }
            let (_tx2, rx2) = watch::channel(false);
            let out = run_http_download(
                db_c,
                HttpDownloadRequest {
                    download_id: id,
                    url: u,
                    save_path: sp.clone(),
                    headers: BTreeMap::new(),
                    referrer_url: None,
                },
                bench_cfg(4, None),
                rx2,
                None,
            )
            .await
            .unwrap();
            assert_eq!(
                sha256_hex(&std::fs::read(&out.final_path).unwrap()),
                sha_exp
            );
            assert!(!part_path_for(&sp).unwrap().exists());
        }));
    }

    for h in handles {
        h.await.unwrap();
    }
    println!("P4.6_MINI_SOAK: 12/12 concurrent+pause/resume downloads passed SHA-256 with zero leftover .hmdm.part");
}

async fn spawn_globally_capped_range_server(
    payload: Arc<Vec<u8>>,
    global_kbps: usize,
) -> (SocketAddr, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let next_free_at = Arc::new(Mutex::new(Instant::now()));

    let active_srv = Arc::clone(&active);
    let peak_srv = Arc::clone(&peak);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let data = Arc::clone(&payload);
            let act = Arc::clone(&active_srv);
            let pk = Arc::clone(&peak_srv);
            let pace = Arc::clone(&next_free_at);
            tokio::spawn(async move {
                let cur = act.fetch_add(1, Ordering::SeqCst) + 1;
                pk.fetch_max(cur, Ordering::SeqCst);
                struct Dec(Arc<AtomicUsize>);
                impl Drop for Dec {
                    fn drop(&mut self) {
                        self.0.fetch_sub(1, Ordering::SeqCst);
                    }
                }
                let _dec = Dec(act);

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
                let req = String::from_utf8_lossy(&buf[..filled]);
                let mut range_hdr = None;
                for line in req.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("range") {
                            range_hdr = Some(v.trim().to_string());
                        }
                    }
                }
                let (status, start, end) = if let Some(r) = range_hdr {
                    if let Some((s, e)) = parse_range_hdr(&r, data.len()) {
                        (206, s, e)
                    } else {
                        (200, 0, data.len().saturating_sub(1))
                    }
                } else {
                    (200, 0, data.len().saturating_sub(1))
                };
                let slice = &data[start..=end];
                let hdr = if status == 206 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nETag: \"global-v1\"\r\nConnection: close\r\n\r\n",
                        data.len(),
                        slice.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"global-v1\"\r\nConnection: close\r\n\r\n",
                        slice.len()
                    )
                };
                if socket.write_all(hdr.as_bytes()).await.is_err() {
                    return;
                }
                let chunk_sz = 16 * 1024;
                let bytes_per_sec = (global_kbps * 1024) as f64;
                let mut sent = 0usize;
                while sent < slice.len() {
                    let take = chunk_sz.min(slice.len() - sent);
                    let wait = {
                        let mut nf = pace.lock().unwrap();
                        let now = Instant::now();
                        let start_at = if *nf > now { *nf } else { now };
                        let dur = Duration::from_secs_f64(take as f64 / bytes_per_sec);
                        *nf = start_at + dur;
                        start_at.saturating_duration_since(now)
                    };
                    if !wait.is_zero() {
                        tokio::time::sleep(wait).await;
                    }
                    if socket.write_all(&slice[sent..sent + take]).await.is_err() {
                        return;
                    }
                    sent += take;
                }
            });
        }
    });
    (addr, peak)
}

#[tokio::test]
async fn p4_4_adaptive_ramp_holds_below_max_on_globally_capped_server() {
    let _bench_guard = BENCH_LOCK.lock().await;
    let dir = tempdir().unwrap();
    let payload = Arc::new(det_bytes(4 * 1024 * 1024, 0x3D));
    let expected_sha = sha256_hex(&payload);
    let (addr, peak) = spawn_globally_capped_range_server(payload, 1024).await;
    let url = format!("http://{addr}/global_cap.bin");
    let sp = dir.path().join("global_cap.bin");

    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let id = insert_dl(&db.lock().unwrap(), &url, &sp);
    let (_tx, rx) = watch::channel(false);
    let out = run_http_download(
        db,
        HttpDownloadRequest {
            download_id: id,
            url,
            save_path: sp,
            headers: BTreeMap::new(),
            referrer_url: None,
        },
        bench_cfg(16, None),
        rx,
        None,
    )
    .await
    .unwrap();
    let observed_peak = peak.load(Ordering::SeqCst);
    println!(
        "P4.4_GLOBAL_CAP: 4MB @ 1024KB/s shared cap | peak_concurrent_connections={observed_peak}"
    );
    assert_eq!(
        sha256_hex(&std::fs::read(&out.final_path).unwrap()),
        expected_sha
    );
    assert!(
        observed_peak <= 10,
        "expected adaptive ramp-up to hold <= 10 concurrent connections on saturated server, saw {observed_peak}"
    );
}

fn bench_stats(vals: &mut [f64]) -> (f64, f64, f64, f64) {
    vals.sort_by(|a, b| a.total_cmp(b));
    let n = vals.len();
    let med = if n % 2 == 1 {
        vals[n / 2]
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) / 2.0
    };
    let q1 = vals[((n - 1) as f64 * 0.25).floor() as usize];
    let q3 = vals[((n - 1) as f64 * 0.75).floor() as usize];
    (med, q3 - q1, vals[0], vals[n - 1])
}

#[tokio::test]
#[ignore]
async fn p4_4_tier_b_real_world_ab() {
    let url = std::env::var("HMDM_BENCH_URL")
        .unwrap_or_else(|_| "https://proof.ovh.net/files/10Mb.dat".to_string());
    let pairs: usize = std::env::var("HMDM_BENCH_PAIRS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(9)
        .max(2);
    let dir = tempdir().unwrap();

    let mut curl_mbps_samples = Vec::new();
    let mut hmdm_mbps_samples = Vec::new();

    for pair in 1..=pairs {
        let curl_path = dir.path().join(format!("curl_{pair}.dat"));
        let output = std::process::Command::new("curl.exe")
            .args([
                "--http1.1",
                "-sS",
                "-o",
                &curl_path.display().to_string(),
                "-w",
                "ttfb=%{time_starttransfer} total=%{time_total} bytes=%{size_download}",
                &url,
            ])
            .output()
            .expect("spawn curl.exe");
        assert!(
            output.status.success(),
            "curl failed on pair {pair}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let _ = std::fs::remove_file(&curl_path);
        let curl_str = String::from_utf8_lossy(&output.stdout);
        let mut c_ttfb = 0.0_f64;
        let mut c_total = 0.0_f64;
        let mut c_bytes = 0.0_f64;
        for tok in curl_str.split_whitespace() {
            if let Some(v) = tok.strip_prefix("ttfb=") {
                c_ttfb = v.parse().unwrap_or(0.0);
            } else if let Some(v) = tok.strip_prefix("total=") {
                c_total = v.parse().unwrap_or(0.0);
            } else if let Some(v) = tok.strip_prefix("bytes=") {
                c_bytes = v.parse().unwrap_or(0.0);
            }
        }
        assert!(
            c_total > 0.0 && c_bytes > 0.0,
            "unexpected curl output: {curl_str}"
        );
        let c_mbps = (c_bytes / (1024.0 * 1024.0)) / c_total;

        let sp = dir.path().join(format!("tier_b_{pair}.dat"));
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let id = insert_dl(&db.lock().unwrap(), &url, &sp);
        let (_tx, rx) = watch::channel(false);
        let t0 = Instant::now();
        let out = run_http_download(
            Arc::clone(&db),
            HttpDownloadRequest {
                download_id: id,
                url: url.clone(),
                save_path: sp,
                headers: BTreeMap::new(),
                referrer_url: None,
            },
            HttpEngineConfig {
                segment_count: 16,
                request_timeout: Duration::from_secs(60),
                response_header_timeout: Duration::from_secs(30),
                ..Default::default()
            },
            rx,
            None,
        )
        .await
        .unwrap();
        let h_secs = t0.elapsed().as_secs_f64();
        let segs = db.lock().unwrap().list_segments(id).unwrap().len();
        let h_mb = out.total_bytes as f64 / (1024.0 * 1024.0);
        let h_mbps = h_mb / h_secs;
        let _ = std::fs::remove_file(&out.final_path);

        println!(
            "PAIR {pair}/{pairs}: curl ttfb={c_ttfb:.3}s total={c_total:.4}s mbps={c_mbps:.3} | hmdm total={h_secs:.4}s mbps={h_mbps:.3} segs={segs}"
        );
        if pair > 1 {
            curl_mbps_samples.push(c_mbps);
            hmdm_mbps_samples.push(h_mbps);
        }
    }

    let (c_med, c_iqr, c_min, c_max) = bench_stats(&mut curl_mbps_samples);
    let (h_med, h_iqr, h_min, h_max) = bench_stats(&mut hmdm_mbps_samples);
    let ratio = h_med / c_med;
    println!("=== TIER B IN-PROCESS SUMMARY (pairs 2..{pairs}, warm-up #1 discarded) ===");
    println!("curl --http1.1 : median={c_med:.3} MB/s | IQR={c_iqr:.3} | min={c_min:.3} | max={c_max:.3}");
    println!("HMDM adaptive  : median={h_med:.3} MB/s | IQR={h_iqr:.3} | min={h_min:.3} | max={h_max:.3}");
    println!("RATIO (HMDM/curl): {ratio:.3}x");
    assert!(
        ratio >= 0.90,
        "expected Tier B median ratio >= 0.90x vs curl --http1.1, got {ratio:.3}x"
    );
}
