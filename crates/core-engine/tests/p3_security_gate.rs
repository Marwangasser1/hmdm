use std::collections::BTreeMap;
use std::time::Duration;

use core_engine::batch::expand_batch_pattern;
use core_engine::defender::find_mpcmdrun_path;
use core_engine::motw::{apply_mark_of_the_web, read_mark_of_the_web, strip_url_userinfo_and_crlf};
use core_engine::secrets::{redact_headers_for_log, redact_log_line};
use core_engine::security::{
    build_sidecar_args, cookie_matches_url, should_strip_cookies_for_yt_dlp,
    validate_download_or_magnet_url, validate_download_url, ACCOUNT_LOCK_SITES,
};
use core_engine::sidecars::yt_dlp::sweep_stale_cookie_files;
use core_engine::tools::build_platform_http_client_with_connect_timeout;
use tempfile::tempdir;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

#[test]
fn p3_1_account_lock_sites_rfc6265_and_cookie_jar_sweep() {
    assert_eq!(ACCOUNT_LOCK_SITES.len(), 14);
    for site in ACCOUNT_LOCK_SITES {
        let apex = format!("https://{site}/video/123");
        let sub = format!("https://m.{site}/reel/456");
        assert!(
            should_strip_cookies_for_yt_dlp(&apex, false),
            "must strip cookies on apex {site}"
        );
        assert!(
            should_strip_cookies_for_yt_dlp(&sub, false),
            "must strip cookies on subdomain m.{site}"
        );
        assert!(!cookie_matches_url(site, "/", true, true, &apex));
        assert!(cookie_matches_url(
            ".example.com",
            "/",
            true,
            true,
            "https://cdn.example.com/ok",
        ));
    }

    // Cross-domain, insecure-scheme, and path-prefix mismatches must be rejected.
    assert!(!cookie_matches_url(
        "a.example.com",
        "/",
        true,
        false,
        "https://b.example.com/f"
    ));
    assert!(!cookie_matches_url(
        "example.com",
        "/",
        true,
        true,
        "http://example.com/f"
    ));
    assert!(!cookie_matches_url(
        "example.com",
        "/private",
        true,
        false,
        "https://example.com/privateer"
    ));
    assert!(cookie_matches_url(
        "example.com",
        "/private",
        true,
        false,
        "https://example.com/private/file.mp4"
    ));

    // Temp cookie jar sweep zeroes and removes stale `.hmdm-cookies-*.txt` files.
    let dir = tempdir().unwrap();
    let stale = dir.path().join(".hmdm-cookies-12345.txt");
    let keep = dir.path().join("notes.txt");
    std::fs::write(&stale, b"secret_session_cookie=abc").unwrap();
    std::fs::write(&keep, b"keep me").unwrap();

    assert_eq!(sweep_stale_cookie_files(dir.path()), 1);
    assert!(!stale.exists());
    assert!(keep.is_file());
}

#[test]
fn p3_2_cli_injection_and_unsafe_url_fuzzing() {
    let malicious = [
        "",
        "--exec=calc.exe",
        "-o",
        "javascript:alert(1)",
        "file:///C:/Windows/win.ini",
        "ftp://evil.example.com/a.zip",
        "https://ok.example.com/a\r\n--exec=whoami",
        "https://ok.example.com/a b",
        "data:text/html,<script>alert(1)</script>",
    ];
    for payload in malicious {
        assert!(
            validate_download_url(payload).is_err(),
            "validate_download_url must reject {payload:?}"
        );
        assert!(
            validate_download_or_magnet_url(payload).is_err(),
            "validate_download_or_magnet_url must reject {payload:?}"
        );
        assert!(
            build_sidecar_args(&["--no-playlist"], payload).is_err(),
            "build_sidecar_args must reject {payload:?}"
        );
        if !payload.is_empty() {
            assert!(
                expand_batch_pattern(payload).is_err(),
                "expand_batch_pattern must reject {payload:?}"
            );
        }
    }

    // Double-dash `--` MUST precede the validated URL in sidecar args.
    let args = build_sidecar_args(&["--no-playlist"], "https://example.com/video.mp4").unwrap();
    let sep_idx = args
        .iter()
        .position(|a| a == "--")
        .expect("must contain --");
    assert_eq!(sep_idx + 1, args.len() - 1);
    assert!(args[sep_idx + 1].starts_with("https://example.com/"));

    // Control chars inside flags must be rejected.
    assert!(build_sidecar_args(&["--bad\nflag"], "https://example.com/v.mp4").is_err());
}

#[tokio::test]
async fn p3_4_invalid_tls_fails_loudly_and_credentials_redacted() {
    // Raw TCP listener returning invalid TLS bytes must produce a TLS error, never silent bypass.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let _ = sock.write_all(b"NOT_A_VALID_TLS_HANDSHAKE_RECORD").await;
        }
    });
    let client = build_platform_http_client_with_connect_timeout(Duration::from_secs(3)).unwrap();
    let res = client
        .get(format!("https://127.0.0.1:{}/secret", addr.port()))
        .send()
        .await;
    assert!(res.is_err(), "invalid TLS server must fail loudly");
    let _ = server.await;

    // Header and log redaction.
    let mut hdrs = BTreeMap::new();
    hdrs.insert(
        "Authorization".to_string(),
        "Bearer top_secret_tok".to_string(),
    );
    hdrs.insert("Cookie".to_string(), "sid=super_secret".to_string());
    hdrs.insert("Accept".to_string(), "*/*".to_string());
    let redacted_map = redact_headers_for_log(&hdrs);
    assert_eq!(
        redacted_map.get("Authorization").map(String::as_str),
        Some("[REDACTED]")
    );
    assert_eq!(
        redacted_map.get("Cookie").map(String::as_str),
        Some("[REDACTED]")
    );
    assert_eq!(redacted_map.get("Accept").map(String::as_str), Some("*/*"));

    let line = "Authorization: Bearer abc123 Cookie: sid=xyz\nReferer: https://example.com/";
    let redacted_line = redact_log_line(line);
    assert!(!redacted_line.contains("abc123"));
    assert!(!redacted_line.contains("sid=xyz"));

    // MOTW URL userinfo & CRLF stripping.
    let parsed =
        reqwest::Url::parse("https://alice:s3cr3t@cdn.example.com/file.bin?token=1").unwrap();
    let cleaned = strip_url_userinfo_and_crlf(&parsed);
    assert!(!cleaned.contains("alice"));
    assert!(!cleaned.contains("s3cr3t"));
}

#[test]
fn p3_5_motw_zone_identifier_and_defender_x64_lookup() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("downloaded.zip");
    std::fs::write(&file, b"PK\x03\x04test").unwrap();

    apply_mark_of_the_web(
        &file,
        "https://user:pass@cdn.example.com/downloaded.zip",
        Some("https://example.com/page"),
    )
    .expect("write Zone.Identifier ADS");
    let ads = read_mark_of_the_web(&file)
        .unwrap()
        .expect("ADS must exist");
    assert!(ads.contains("ZoneId=3"));
    assert!(!ads.contains("user:pass"));
    assert!(ads.contains("HostUrl=https://cdn.example.com/downloaded.zip"));

    if let Some(mp_path) = find_mpcmdrun_path() {
        let lower = mp_path.display().to_string().to_ascii_lowercase();
        assert!(
            !lower.contains(r"\x86\"),
            "Defender lookup must prefer x64 binary, got {lower}"
        );
        assert!(mp_path.is_file());
    }
}
