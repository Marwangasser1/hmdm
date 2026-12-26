use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use core_engine::batch::smart_probe_padding_with_options;
use core_engine::db::{Database, NewDownload};
use core_engine::formats::FormatPreset;
use core_engine::grabber::{crawl_site_links_with_options, GrabberRequest};
use core_engine::http_engine::{
    probe_direct_url_with_options, run_http_download, HttpDownloadRequest, HttpEngineConfig,
};
use core_engine::proxy::{
    decrypt_from_storage, encrypt_for_storage, librqbit_proxy_url, n_m3u8dl_proxy_args,
    redact_proxy_secrets, should_bypass_host, to_reqwest_proxy, to_safe_display_url,
    validate_proxy_config, yt_dlp_proxy_args, ProxyConfig, ProxyMode, ProxyScheme,
    StoredProxyConfig,
};
use core_engine::sidecars::fast_video::{run_fast_video_download_with_options, FastVideoRequest};
use core_engine::sidecars::m3u8dl::{build_m3u8dl_args_with_proxy, M3u8JobSpec};
use core_engine::sidecars::yt_dlp::{
    build_yt_dlp_args_with_proxy, build_yt_dlp_probe_args_with_proxy, YtDlpJobSpec,
};
use core_engine::tools::{
    build_platform_http_client, build_platform_http_client_with_options, sha256_hex,
    HttpClientOptions,
};
use core_engine::torrent::{build_session_options, TorrentManager};
use tempfile::tempdir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::watch;

fn sample_manual_proxy(scheme: ProxyScheme, port: u16) -> ProxyConfig {
    ProxyConfig {
        mode: ProxyMode::Manual,
        scheme,
        host: "127.0.0.1".to_string(),
        port,
        username: Some("proxyuser".to_string()),
        password: Some("SuperSecret!Pass#2026".to_string()),
        no_proxy: vec![
            "localhost".to_string(),
            "127.0.0.1".to_string(),
            "::1".to_string(),
            ".corp.local".to_string(),
        ],
    }
}

fn deterministic_bytes(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| seed.wrapping_add((i % 251) as u8).wrapping_mul(31))
        .collect()
}

#[test]
fn dpapi_encrypt_decrypt_round_trip_and_redacts_password() {
    let secret = "SuperSecret!Pass#2026";
    let cfg = sample_manual_proxy(ProxyScheme::Socks5, 1080);

    let debug_str = format!("{cfg:?}");
    assert!(
        !debug_str.contains(secret),
        "ProxyConfig Debug leaked plaintext password: {debug_str}"
    );
    assert!(
        debug_str.contains("[REDACTED]"),
        "ProxyConfig Debug must mark password as [REDACTED]: {debug_str}"
    );

    let display_url = to_safe_display_url(&cfg)
        .expect("safe display url")
        .expect("manual proxy should produce display url");
    assert!(
        !display_url.contains(secret),
        "safe display url leaked password: {display_url}"
    );
    assert!(
        display_url.contains("[REDACTED]"),
        "safe display url must redact password: {display_url}"
    );

    let stored = encrypt_for_storage(&cfg).expect("DPAPI encrypt must succeed");
    assert!(stored.password_dpapi_b64.is_some());

    let json = serde_json::to_string(&stored).expect("StoredProxyConfig JSON serialize");
    assert!(
        !json.contains(secret),
        "Serialized StoredProxyConfig leaked plaintext password"
    );

    let restored_stored: StoredProxyConfig =
        serde_json::from_str(&json).expect("StoredProxyConfig JSON deserialize");
    let decrypted = decrypt_from_storage(&restored_stored).expect("DPAPI decrypt must succeed");
    assert_eq!(decrypted, cfg);

    // Also verify None password round-trips cleanly.
    let no_pw_cfg = ProxyConfig {
        password: None,
        username: None,
        ..cfg
    };
    let stored_no_pw = encrypt_for_storage(&no_pw_cfg).expect("encrypt without password");
    assert!(stored_no_pw.password_dpapi_b64.is_none());
    assert_eq!(
        decrypt_from_storage(&stored_no_pw).expect("decrypt without password"),
        no_pw_cfg
    );
}

#[test]
fn no_proxy_bypass_rules_handle_loopback_exact_and_wildcards() {
    let cfg = ProxyConfig {
        mode: ProxyMode::Manual,
        scheme: ProxyScheme::Http,
        host: "proxy.example.net".to_string(),
        port: 8080,
        username: None,
        password: None,
        no_proxy: vec![
            "localhost".to_string(),
            "127.0.0.1".to_string(),
            "::1".to_string(),
            "intranet.local".to_string(),
            ".corp.example".to_string(),
            "*.internal.test".to_string(),
        ],
    };

    // Loopback & IPv6 bracket normalization + case-insensitivity
    assert!(should_bypass_host(&cfg, "localhost"));
    assert!(should_bypass_host(&cfg, "LOCALHOST"));
    assert!(should_bypass_host(&cfg, "127.0.0.1"));
    assert!(should_bypass_host(&cfg, "::1"));
    assert!(should_bypass_host(&cfg, "[::1]"));

    // Exact host
    assert!(should_bypass_host(&cfg, "intranet.local"));
    assert!(should_bypass_host(&cfg, "INTRANET.LOCAL"));
    assert!(!should_bypass_host(&cfg, "sub.intranet.local"));
    assert!(!should_bypass_host(&cfg, "notintranet.local"));

    // Leading dot suffix (.corp.example matches root + subdomains, not evilcorp.example)
    assert!(should_bypass_host(&cfg, "corp.example"));
    assert!(should_bypass_host(&cfg, "api.corp.example"));
    assert!(should_bypass_host(&cfg, "a.b.CORP.EXAMPLE"));
    assert!(!should_bypass_host(&cfg, "evilcorp.example"));

    // Wildcard suffix (*.internal.test matches subdomains, not apex or lookalikes)
    assert!(should_bypass_host(&cfg, "cdn.internal.test"));
    assert!(should_bypass_host(&cfg, "a.b.INTERNAL.TEST"));
    assert!(!should_bypass_host(&cfg, "internal.test"));
    assert!(!should_bypass_host(&cfg, "evilinternal.test"));

    // Unlisted public host does not bypass
    assert!(!should_bypass_host(&cfg, "downloads.example.org"));

    // Direct mode always bypasses
    let direct_cfg = ProxyConfig {
        mode: ProxyMode::Direct,
        no_proxy: Vec::new(),
        ..Default::default()
    };
    assert!(should_bypass_host(&direct_cfg, "downloads.example.org"));
}

#[test]
fn validate_proxy_config_rejects_injection_and_invalid_inputs() {
    let base = ProxyConfig {
        mode: ProxyMode::Manual,
        scheme: ProxyScheme::Http,
        host: "proxy.example.com".to_string(),
        port: 8080,
        username: None,
        password: None,
        no_proxy: Vec::new(),
    };
    assert!(validate_proxy_config(&base).is_ok());

    // Empty host
    let mut bad = base.clone();
    bad.host = String::new();
    assert!(validate_proxy_config(&bad).is_err());

    // Port 0
    let mut bad = base.clone();
    bad.port = 0;
    assert!(validate_proxy_config(&bad).is_err());

    // CLI flag injection (leading '-')
    let mut bad = base.clone();
    bad.host = "--exec=calc.exe".to_string();
    assert!(validate_proxy_config(&bad).is_err());

    // CRLF injection in host
    let mut bad = base.clone();
    bad.host = "proxy.example.com\r\nX-Injected: 1".to_string();
    assert!(validate_proxy_config(&bad).is_err());

    // Whitespace in host
    let mut bad = base.clone();
    bad.host = "proxy.example.com --bad".to_string();
    assert!(validate_proxy_config(&bad).is_err());

    // Scheme or path in host
    let mut bad = base.clone();
    bad.host = "http://proxy.example.com".to_string();
    assert!(validate_proxy_config(&bad).is_err());

    // Control char in password must be rejected WITHOUT leaking password in error
    let leaked_secret = "TopSecretPw999\r\nInject";
    let mut bad = base.clone();
    bad.username = Some("alice".to_string());
    bad.password = Some(leaked_secret.to_string());
    let err = validate_proxy_config(&bad).expect_err("CRLF in password must fail");
    let err_msg = format!("{err} | {err:?}");
    assert!(
        !err_msg.contains("TopSecretPw999"),
        "ProxyError leaked secret password: {err_msg}"
    );

    // Password without username rejected
    let mut bad = base.clone();
    bad.password = Some("secret".to_string());
    assert!(validate_proxy_config(&bad).is_err());

    // Injection in no_proxy entry rejected
    let mut bad = base.clone();
    bad.no_proxy = vec!["--bad-flag".to_string()];
    assert!(validate_proxy_config(&bad).is_err());

    // IPv6 host accepted
    let mut ipv6 = base.clone();
    ipv6.host = "::1".to_string();
    assert!(validate_proxy_config(&ipv6).is_ok());

    // Direct and System allow empty host and port 0
    let direct = ProxyConfig {
        mode: ProxyMode::Direct,
        ..Default::default()
    };
    let system = ProxyConfig {
        mode: ProxyMode::System,
        ..Default::default()
    };
    assert!(validate_proxy_config(&direct).is_ok());
    assert!(validate_proxy_config(&system).is_ok());
    assert!(to_reqwest_proxy(&direct).unwrap().is_none());
    assert!(to_reqwest_proxy(&system).unwrap().is_none());
}

#[test]
fn sidecar_proxy_args_placed_strictly_before_double_dash() {
    let manual = ProxyConfig {
        mode: ProxyMode::Manual,
        scheme: ProxyScheme::Http,
        host: "127.0.0.1".to_string(),
        port: 8888,
        username: Some("user".to_string()),
        password: Some("p@ss:word".to_string()),
        no_proxy: Vec::new(),
    };
    let direct = ProxyConfig {
        mode: ProxyMode::Direct,
        ..Default::default()
    };
    let system = ProxyConfig {
        mode: ProxyMode::System,
        ..Default::default()
    };

    // yt-dlp helper
    assert_eq!(
        yt_dlp_proxy_args(&manual).unwrap(),
        vec!["--proxy", "http://user:p%40ss%3Aword@127.0.0.1:8888"]
    );
    assert_eq!(yt_dlp_proxy_args(&direct).unwrap(), vec!["--proxy", ""]);
    assert!(yt_dlp_proxy_args(&system).unwrap().is_empty());

    // N_m3u8DL-RE helper
    assert_eq!(
        n_m3u8dl_proxy_args(&manual).unwrap(),
        vec!["--custom-proxy", "http://user:p%40ss%3Aword@127.0.0.1:8888"]
    );
    assert_eq!(
        n_m3u8dl_proxy_args(&direct).unwrap(),
        vec!["--use-system-proxy", "false"]
    );
    assert!(n_m3u8dl_proxy_args(&system).unwrap().is_empty());

    // librqbit 9.1 only supports socks5/socks5h
    assert_eq!(librqbit_proxy_url(&manual).unwrap(), None);
    let socks = ProxyConfig {
        scheme: ProxyScheme::Socks5,
        ..manual.clone()
    };
    let rqbit_url = librqbit_proxy_url(&socks)
        .unwrap()
        .expect("socks5 proxy should return URL for librqbit");
    assert!(rqbit_url.starts_with("socks5h://") || rqbit_url.starts_with("socks5://"));
    assert!(rqbit_url.ends_with("@127.0.0.1:8888"));

    // Full yt-dlp download args: proxy must appear BEFORE `--`
    let yt_spec = YtDlpJobSpec {
        url: "https://example.com/watch?v=123".to_string(),
        output_template: PathBuf::from(r"C:\Downloads\%(title)s.%(ext)s"),
        format_preset: FormatPreset::Mp4720p,
        format_selector: None,
        deno_path: PathBuf::from(r"C:\Tools\deno.exe"),
        ffmpeg_path: PathBuf::from(r"C:\Tools\ffmpeg.exe"),
        cookies_path: None,
        headers: BTreeMap::new(),
        impersonate: None,
    };
    let yt_args = build_yt_dlp_args_with_proxy(&yt_spec, Some(&manual)).unwrap();
    let dd_idx = yt_args
        .iter()
        .position(|a| a == "--")
        .expect("must have --");
    let proxy_idx = yt_args
        .iter()
        .position(|a| a == "--proxy")
        .expect("must have --proxy");
    assert!(proxy_idx + 1 < dd_idx, "--proxy must be before --");
    assert_eq!(yt_args[dd_idx + 1], "https://example.com/watch?v=123");

    // Full yt-dlp probe args: proxy must appear BEFORE `--`
    let probe_args = build_yt_dlp_probe_args_with_proxy(
        "https://example.com/watch?v=123",
        &PathBuf::from(r"C:\Tools\deno.exe"),
        None,
        &BTreeMap::new(),
        None,
        Some(&direct),
    )
    .unwrap();
    let probe_dd = probe_args
        .iter()
        .position(|a| a == "--")
        .expect("probe must have --");
    let probe_proxy = probe_args
        .iter()
        .position(|a| a == "--proxy")
        .expect("probe must have --proxy");
    assert!(probe_proxy + 1 < probe_dd);
    assert_eq!(probe_args[probe_proxy + 1], "");

    // Full N_m3u8DL-RE args: proxy must appear BEFORE `--`
    let m3u8_spec = M3u8JobSpec {
        url: "https://cdn.example.com/live/master.m3u8".to_string(),
        save_dir: PathBuf::from(r"C:\Downloads"),
        save_name: "stream".to_string(),
        ffmpeg_path: PathBuf::from(r"C:\Tools\ffmpeg.exe"),
        prefer_arabic_audio: false,
        prefer_arabic_subtitles: false,
        external_subtitles: Vec::new(),
        headers: BTreeMap::new(),
    };
    let m3u8_args = build_m3u8dl_args_with_proxy(&m3u8_spec, Some(&manual)).unwrap();
    let m3u8_dd = m3u8_args
        .iter()
        .position(|a| a == "--")
        .expect("m3u8 must have --");
    let m3u8_proxy = m3u8_args
        .iter()
        .position(|a| a == "--custom-proxy")
        .expect("m3u8 must have --custom-proxy");
    assert!(m3u8_proxy + 1 < m3u8_dd);
    assert_eq!(
        m3u8_args[m3u8_dd + 1],
        "https://cdn.example.com/live/master.m3u8"
    );
}

#[tokio::test]
async fn real_loopback_mock_http_proxy_with_basic_auth_downloads_exact_sha256() {
    let payload = Arc::new(deterministic_bytes(256 * 1024, 0x42));
    let expected_sha = sha256_hex(&payload);
    // base64("alice:s3cr3t!") == "YWxpY2U6czNjcjN0IQ=="
    let expected_auth = "Basic YWxpY2U6czNjcjN0IQ==";
    let target_url = "http://downloads.example.test/payload.bin";

    let proxy_hits = Arc::new(AtomicUsize::new(0));
    let auth_ok_hits = Arc::new(AtomicUsize::new(0));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_port = listener.local_addr().unwrap().port();

    let payload_srv = payload.clone();
    let proxy_hits_srv = proxy_hits.clone();
    let auth_ok_srv = auth_ok_hits.clone();
    let server_task = tokio::spawn(async move {
        loop {
            let Ok((socket, _)) = listener.accept().await else {
                break;
            };
            let data = payload_srv.clone();
            let hits = proxy_hits_srv.clone();
            let auth_hits = auth_ok_srv.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(socket);
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).await.unwrap_or(0) == 0 {
                    return;
                }
                let mut proxy_auth: Option<String> = None;
                let mut range_hdr: Option<String> = None;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
                        break;
                    }
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = trimmed.split_once(':') {
                        if k.eq_ignore_ascii_case("proxy-authorization") {
                            proxy_auth = Some(v.trim().to_string());
                        } else if k.eq_ignore_ascii_case("range") {
                            range_hdr = Some(v.trim().to_string());
                        }
                    }
                }

                let mut socket = reader.into_inner();
                let mut parts = req_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let uri = parts.next().unwrap_or("");
                if method != "GET" || uri != target_url {
                    let _ = socket
                        .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                }
                hits.fetch_add(1, Ordering::SeqCst);

                if proxy_auth.as_deref() != Some(expected_auth) {
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"HMDM\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    return;
                }
                auth_hits.fetch_add(1, Ordering::SeqCst);

                let total = data.len();
                let (start, end) =
                    if let Some(r) = range_hdr.as_deref().and_then(|s| s.strip_prefix("bytes=")) {
                        let (s_str, e_str) = r.split_once('-').unwrap_or(("0", ""));
                        let start: usize = s_str.parse().unwrap_or(0);
                        let end: usize = if e_str.is_empty() {
                            total - 1
                        } else {
                            e_str.parse::<usize>().unwrap_or(total - 1).min(total - 1)
                        };
                        (start, end)
                    } else {
                        (0, total - 1)
                    };

                let slice = &data[start..=end];
                let resp_head = format!(
                    "HTTP/1.1 206 Partial Content\r\n\
                     Content-Type: application/octet-stream\r\n\
                     Accept-Ranges: bytes\r\n\
                     Content-Range: bytes {start}-{end}/{total}\r\n\
                     Content-Length: {}\r\n\
                     ETag: \"mock-proxy-etag\"\r\n\
                     Connection: close\r\n\r\n",
                    slice.len()
                );
                let _ = socket.write_all(resp_head.as_bytes()).await;
                let _ = socket.write_all(slice).await;
                let _ = socket.shutdown().await;
            });
        }
    });

    let proxy_cfg = ProxyConfig {
        mode: ProxyMode::Manual,
        scheme: ProxyScheme::Http,
        host: "127.0.0.1".to_string(),
        port: proxy_port,
        username: Some("alice".to_string()),
        password: Some("s3cr3t!".to_string()),
        no_proxy: vec!["localhost".to_string(), "127.0.0.1".to_string()],
    };

    // 1. Probe through mock proxy
    let client_opts = HttpClientOptions {
        connect_timeout: Duration::from_secs(5),
        proxy: Some(proxy_cfg.clone()),
        enable_http2: false,
    };
    let probe = probe_direct_url_with_options(target_url, &BTreeMap::new(), true, &client_opts)
        .await
        .expect("probe through mock HTTP proxy must succeed");
    assert_eq!(probe.total_bytes, Some(payload.len() as u64));
    assert!(probe.supports_range);
    assert_eq!(probe.filename, "payload.bin");

    // 2. Full download via run_http_download through mock proxy
    let dir = tempdir().unwrap();
    let db = Arc::new(Mutex::new(
        Database::open(&dir.path().join("hmdm.sqlite")).unwrap(),
    ));
    let save_path = dir.path().join("payload.bin");
    let dl_id = {
        let guard = db.lock().unwrap();
        guard
            .insert_download(&NewDownload {
                url: target_url.to_string(),
                filename: "payload.bin".to_string(),
                save_path: save_path.display().to_string(),
                ..Default::default()
            })
            .unwrap()
    };

    let (_cancel_tx, cancel_rx) = watch::channel(false);
    let outcome = run_http_download(
        db.clone(),
        HttpDownloadRequest {
            download_id: dl_id,
            url: target_url.to_string(),
            referrer_url: None,
            save_path: save_path.clone(),
            headers: BTreeMap::new(),
        },
        HttpEngineConfig {
            segment_count: 4,
            max_retries: 1,
            initial_backoff: Duration::from_millis(20),
            max_retry_after: Duration::from_millis(100),
            checkpoint_interval: Duration::from_millis(100),
            request_timeout: Duration::from_secs(10),
            response_header_timeout: Duration::from_secs(10),
            allow_insecure_loopback: true,
            proxy: Some(proxy_cfg),
            enable_http2: false,
            ..Default::default()
        },
        cancel_rx,
        None,
    )
    .await
    .expect("run_http_download through mock proxy must succeed");

    server_task.abort();

    let downloaded = std::fs::read(&outcome.final_path).unwrap();
    assert_eq!(downloaded.len(), payload.len());
    assert_eq!(sha256_hex(&downloaded), expected_sha);
    assert!(
        proxy_hits.load(Ordering::SeqCst) >= 2,
        "expected proxy to receive probe + download requests"
    );
    assert_eq!(
        auth_ok_hits.load(Ordering::SeqCst),
        proxy_hits.load(Ordering::SeqCst),
        "every request through proxy must carry valid Proxy-Authorization: Basic"
    );
}

#[tokio::test]
async fn no_proxy_bypass_routes_loopback_directly_skipping_unreachable_proxy() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin_port = listener.local_addr().unwrap().port();
    let body = b"hello-direct-bypass";

    let server_task = tokio::spawn(async move {
        if let Ok((mut socket, _)) = listener.accept().await {
            let mut reader = BufReader::new(&mut socket);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).await.unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
            }
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.write_all(body).await;
            let _ = socket.shutdown().await;
        }
    });

    // Dead proxy port (1) MUST be bypassed for 127.0.0.1
    let opts = HttpClientOptions {
        connect_timeout: Duration::from_secs(3),
        proxy: Some(ProxyConfig {
            mode: ProxyMode::Manual,
            scheme: ProxyScheme::Http,
            host: "127.0.0.1".to_string(),
            port: 1,
            username: None,
            password: None,
            no_proxy: vec!["127.0.0.1".to_string()],
        }),
        enable_http2: false,
    };

    let client = build_platform_http_client_with_options(&opts).expect("client build");
    let resp = client
        .get(format!("http://127.0.0.1:{origin_port}/bypass"))
        .send()
        .await
        .expect("request to 127.0.0.1 must bypass unreachable proxy");
    assert_eq!(resp.status(), reqwest::StatusCode::OK);
    assert_eq!(resp.bytes().await.unwrap().as_ref(), body);

    server_task.abort();
}

#[tokio::test]
async fn http2_client_builder_options_and_http1_default_fallback() {
    let default_opts = HttpClientOptions::default();
    assert!(!default_opts.enable_http2);
    assert!(default_opts.proxy.is_none());
    let _default_client = build_platform_http_client().expect("default http1 client");

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let payload = b"http2-loopback-fallback-ok";

    let server_task = tokio::spawn(async move {
        for _ in 0..2 {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let mut reader = BufReader::new(&mut socket);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).await.unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
            }
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.write_all(payload).await;
            let _ = socket.shutdown().await;
        }
    });

    let direct_proxy = ProxyConfig {
        mode: ProxyMode::Direct,
        ..Default::default()
    };

    // 1. enable_http2 = true succeeds over loopback HTTP/1.1 fallback
    let h2_client = build_platform_http_client_with_options(&HttpClientOptions {
        connect_timeout: Duration::from_secs(5),
        proxy: Some(direct_proxy.clone()),
        enable_http2: true,
    })
    .expect("http2-enabled client build must succeed");
    let r1 = h2_client
        .get(format!("http://127.0.0.1:{port}/h2"))
        .send()
        .await
        .expect("http2 client over http/1.1 loopback must succeed");
    assert_eq!(r1.bytes().await.unwrap().as_ref(), payload);

    // 2. enable_http2 = false stays HTTP/1.1 default
    let h1_client = build_platform_http_client_with_options(&HttpClientOptions {
        connect_timeout: Duration::from_secs(5),
        proxy: Some(direct_proxy),
        enable_http2: false,
    })
    .expect("http1 client build must succeed");
    let r2 = h1_client
        .get(format!("http://127.0.0.1:{port}/h1"))
        .send()
        .await
        .expect("http1 client over loopback must succeed");
    assert_eq!(r2.bytes().await.unwrap().as_ref(), payload);

    server_task.abort();
}

#[test]
fn redact_proxy_secrets_masks_userinfo_headers_and_passwords() {
    let cfg = sample_manual_proxy(ProxyScheme::Socks5, 1080);
    let raw = "connect failed via socks5h://proxyuser:SuperSecret%21Pass%232026@127.0.0.1:1080 \
               (raw SuperSecret!Pass#2026) Proxy-Authorization: Basic dXNlcjpwYXNz";
    let safe = redact_proxy_secrets(raw, Some(&cfg));
    assert!(
        !safe.contains("SuperSecret!Pass#2026"),
        "leaked raw: {safe}"
    );
    assert!(
        !safe.contains("SuperSecret%21Pass%232026"),
        "leaked encoded: {safe}"
    );
    assert!(!safe.contains("dXNlcjpwYXNz"), "leaked auth header: {safe}");
    assert!(safe.contains("[REDACTED]"));
}

#[test]
fn torrent_manager_wires_and_updates_socks5_proxy_options() {
    let opts_none = build_session_options(None);
    assert!(opts_none.connect.is_none());

    let socks_url = "socks5h://proxyuser:secret@127.0.0.1:1080".to_string();
    let opts_socks = build_session_options(Some(socks_url.clone()));
    let conn = opts_socks
        .connect
        .expect("connect options must be present for socks5 proxy");
    assert_eq!(conn.proxy_url.as_deref(), Some(socks_url.as_str()));
    assert!(conn.enable_tcp);

    let dir = tempdir().unwrap();
    let tm = TorrentManager::new_with_proxy(dir.path().to_path_buf(), Some(socks_url.clone()));
    assert_eq!(tm.proxy_url().as_deref(), Some(socks_url.as_str()));

    tm.set_proxy_url(None);
    assert_eq!(tm.proxy_url(), None);

    tm.set_proxy_url(Some("socks5h://127.0.0.1:1081".to_string()));
    assert_eq!(tm.proxy_url().as_deref(), Some("socks5h://127.0.0.1:1081"));
}

#[tokio::test]
async fn grabber_batch_and_fast_video_route_through_http_proxy_with_options() {
    // base64("alice:s3cr3t!") == "YWxpY2U6czNjcjN0IQ=="
    let expected_auth = "Basic YWxpY2U6czNjcjN0IQ==";
    let video_payload = Arc::new(deterministic_bytes(128 * 1024, 0x77));
    let expected_video_sha = sha256_hex(&video_payload);
    let proxy_hits = Arc::new(AtomicUsize::new(0));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_port = listener.local_addr().unwrap().port();

    let video_srv = video_payload.clone();
    let hits_srv = proxy_hits.clone();
    let server_task = tokio::spawn(async move {
        loop {
            let Ok((socket, _)) = listener.accept().await else {
                break;
            };
            let video_data = video_srv.clone();
            let hits = hits_srv.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(socket);
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).await.unwrap_or(0) == 0 {
                    return;
                }
                let mut proxy_auth: Option<String> = None;
                let mut range_hdr: Option<String> = None;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
                        break;
                    }
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = trimmed.split_once(':') {
                        if k.eq_ignore_ascii_case("proxy-authorization") {
                            proxy_auth = Some(v.trim().to_string());
                        } else if k.eq_ignore_ascii_case("range") {
                            range_hdr = Some(v.trim().to_string());
                        }
                    }
                }

                let mut socket = reader.into_inner();
                let mut parts = req_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let uri = parts.next().unwrap_or("");

                if proxy_auth.as_deref() != Some(expected_auth) {
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"HMDM\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    return;
                }
                hits.fetch_add(1, Ordering::SeqCst);

                if uri == "http://grab.example.test/index.html" && method == "GET" {
                    let html = br#"<html><body><a href="/files/lecture-01.pdf">Lecture 1</a><a href="/files/clip.mp4">Clip</a></body></html>"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        html.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.write_all(html).await;
                } else if uri == "http://batch.example.test/lec-001.mp4" && method == "HEAD" {
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 1024\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                } else if uri.starts_with("http://batch.example.test/") && method == "HEAD" {
                    let _ = socket
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                } else if uri == "http://media.example.test/video.mp4" && method == "GET" {
                    let total = video_data.len();
                    let (start, end) = if let Some(r) =
                        range_hdr.as_deref().and_then(|s| s.strip_prefix("bytes="))
                    {
                        let (s_str, e_str) = r.split_once('-').unwrap_or(("0", ""));
                        let start: usize = s_str.parse().unwrap_or(0);
                        let end: usize = if e_str.is_empty() {
                            total - 1
                        } else {
                            e_str.parse::<usize>().unwrap_or(total - 1).min(total - 1)
                        };
                        (start, end)
                    } else {
                        (0, total - 1)
                    };
                    let slice = &video_data[start..=end];
                    let resp = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\nETag: \"fv-etag\"\r\nConnection: close\r\n\r\n",
                        slice.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.write_all(slice).await;
                } else {
                    let _ = socket
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                }
                let _ = socket.shutdown().await;
            });
        }
    });

    let proxy_cfg = ProxyConfig {
        mode: ProxyMode::Manual,
        scheme: ProxyScheme::Http,
        host: "127.0.0.1".to_string(),
        port: proxy_port,
        username: Some("alice".to_string()),
        password: Some("s3cr3t!".to_string()),
        no_proxy: vec!["localhost".to_string(), "127.0.0.1".to_string()],
    };
    let opts = HttpClientOptions {
        connect_timeout: Duration::from_secs(5),
        proxy: Some(proxy_cfg),
        enable_http2: false,
    };

    // 1. Grabber via proxy
    let (_tx, cancel_rx) = watch::channel(false);
    let grabbed = crawl_site_links_with_options(
        GrabberRequest {
            root_url: "http://grab.example.test/index.html".to_string(),
            max_depth: 0,
            max_pages: 5,
            allowed_extensions: Vec::new(),
            same_origin_only: true,
            headers: BTreeMap::new(),
        },
        &opts,
        cancel_rx,
    )
    .await
    .expect("grabber through proxy must succeed");
    assert_eq!(grabbed.len(), 2);
    assert!(grabbed
        .iter()
        .any(|l| l.url == "http://grab.example.test/files/lecture-01.pdf"));

    // 2. Batch smart probe via proxy
    let probed = smart_probe_padding_with_options(
        "http://batch.example.test/lec-*.mp4",
        &BTreeMap::new(),
        &opts,
    )
    .await
    .expect("smart_probe_padding_with_options through proxy must succeed");
    assert_eq!(probed.pad_width, 3);
    assert_eq!(
        probed.matched_pattern,
        "http://batch.example.test/lec-[001-010].mp4"
    );

    // 3. Fast video download via proxy
    let dir = tempdir().unwrap();
    let save_path = dir.path().join("proxied_video.mp4");
    let (_fv_tx, fv_cancel_rx) = watch::channel(false);
    let outcome = run_fast_video_download_with_options(
        FastVideoRequest {
            download_id: 99,
            page_url: None,
            save_path: save_path.clone(),
            video_url: "http://media.example.test/video.mp4".to_string(),
            audio_url: None,
            headers: BTreeMap::new(),
            ffmpeg_path: dir.path().join("unused_ffmpeg.exe"),
            max_connections: 2,
            speed_limit_bps: None,
            allow_insecure_loopback: true,
        },
        &opts,
        fv_cancel_rx,
        None,
    )
    .await
    .expect("fast video download through proxy must succeed");

    server_task.abort();

    let bytes = std::fs::read(&outcome.final_path).unwrap();
    assert_eq!(bytes.len(), video_payload.len());
    assert_eq!(sha256_hex(&bytes), expected_video_sha);
    assert!(proxy_hits.load(Ordering::SeqCst) >= 5);
}
