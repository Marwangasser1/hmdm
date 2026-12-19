use std::collections::BTreeMap;
use std::path::PathBuf;

use core_engine::motw::{apply_mark_of_the_web, read_mark_of_the_web};
use core_engine::sanitize::{
    build_safe_output_path, parse_content_disposition_filename, sanitize_filename,
    MAX_FILENAME_UTF16, MAX_FULL_PATH_UTF16,
};
use core_engine::secrets::{
    protect_secret, redact_headers_for_log, redact_log_line, unprotect_secret,
};
use core_engine::security::{
    build_sidecar_args, cookie_matches_url, is_account_lock_site, should_strip_cookies_for_yt_dlp,
    validate_download_or_magnet_url, validate_download_url, validate_magnet_uri, SecurityError,
    ACCOUNT_LOCK_SITES,
};
use serde::Deserialize;
use tempfile::tempdir;

#[derive(Deserialize)]
struct UrlCases {
    valid: Vec<String>,
    rejected: Vec<String>,
}

#[derive(Deserialize)]
struct FilenameCase {
    label: String,
    input: String,
    expected: String,
}

#[derive(Deserialize)]
struct ContentDispositionCase {
    header: String,
    expected: String,
}

#[derive(Deserialize)]
struct FilenameFixtures {
    filenames: Vec<FilenameCase>,
    long_arabic_stem_input: String,
    content_disposition: Vec<ContentDispositionCase>,
}

#[test]
fn url_validation_and_sidecar_args_enforce_double_dash_and_http_only() {
    let cases: UrlCases = serde_json::from_str(include_str!(
        "../../../tests/fixtures/security/url_injection_cases.json"
    ))
    .expect("valid url_injection_cases.json");

    for url in &cases.valid {
        let parsed = validate_download_url(url)
            .unwrap_or_else(|e| panic!("expected valid URL '{url}', got error: {e}"));
        let args = build_sidecar_args(&["--no-playlist", "-o", "out.mp4"], url)
            .expect("build_sidecar_args must succeed");
        let len = args.len();
        assert_eq!(args[len - 2], "--", "missing '--' separator before URL");
        assert_eq!(args[len - 1], parsed.as_str());
    }

    for bad in &cases.rejected {
        assert!(
            validate_download_url(bad).is_err(),
            "URL must be rejected: {bad:?}"
        );
        assert!(
            build_sidecar_args(&["--no-playlist"], bad).is_err(),
            "sidecar args must reject bad URL: {bad:?}"
        );
    }

    // Reject control characters inside flags too.
    let err = build_sidecar_args(&["--bad\n--exec=calc.exe"], "https://example.com/v.mp4")
        .expect_err("flag with newline must be rejected");
    assert!(matches!(err, SecurityError::UnsafeFlag(_)));
}

#[test]
fn filename_sanitization_and_path_caps_match_golden_fixtures() {
    let fixtures: FilenameFixtures = serde_json::from_str(include_str!(
        "../../../tests/fixtures/security/filename_cases.json"
    ))
    .expect("valid filename_cases.json");

    for case in &fixtures.filenames {
        let actual = sanitize_filename(&case.input);
        assert_eq!(
            actual, case.expected,
            "filename fixture '{}' failed",
            case.label
        );
    }

    let capped = sanitize_filename(&fixtures.long_arabic_stem_input);
    assert!(
        capped.ends_with(".mp4"),
        "extension must be preserved: {capped}"
    );
    assert!(
        capped.encode_utf16().count() <= MAX_FILENAME_UTF16,
        "filename UTF-16 length {} exceeded cap {}",
        capped.encode_utf16().count(),
        MAX_FILENAME_UTF16
    );

    for cd in &fixtures.content_disposition {
        let parsed = parse_content_disposition_filename(&cd.header)
            .unwrap_or_else(|| panic!("expected filename for header {}", cd.header));
        assert_eq!(sanitize_filename(&parsed), cd.expected);
    }

    // Full path cap: 200-char base dir + long Arabic filename must stay <= MAX_FULL_PATH_UTF16 (239 < 240)
    let deep_dir = PathBuf::from(format!(r"C:\{}\{}", "a".repeat(95), "b".repeat(100)));
    assert_eq!(deep_dir.to_string_lossy().encode_utf16().count(), 199);
    let safe_path = build_safe_output_path(&deep_dir, &fixtures.long_arabic_stem_input)
        .expect("deep dir with 40 chars budget must shrink stem and preserve .mp4");
    let safe_utf16 = safe_path.to_string_lossy().encode_utf16().count();
    const _: () = assert!(MAX_FULL_PATH_UTF16 < 240);
    assert!(
        safe_utf16 <= MAX_FULL_PATH_UTF16,
        "safe_path length {safe_utf16} must be <= {MAX_FULL_PATH_UTF16} (< 240)"
    );
    assert!(
        safe_path.to_string_lossy().ends_with(".mp4"),
        "deep safe path must preserve .mp4 extension"
    );

    // Extremely long base directory leaves insufficient room -> PathTooLong
    let impossible_dir = PathBuf::from(format!(r"C:\{}", "x".repeat(236)));
    let err = build_safe_output_path(&impossible_dir, "video.mp4")
        .expect_err("path leaving no room for filename must return PathTooLong");
    assert!(matches!(err, SecurityError::PathTooLong(_)));
}

#[test]
fn dpapi_round_trip_and_log_redaction_protect_cookies_and_tokens() {
    let secret_json =
        r#"{"Cookie":"SID=super_secret_cookie_value; auth=12345","User":"هاني منسي"}"#.as_bytes();
    let encrypted = protect_secret(secret_json).expect("CryptProtectData must succeed");
    assert_ne!(encrypted, secret_json);

    let decrypted = unprotect_secret(&encrypted).expect("CryptUnprotectData must succeed");
    assert_eq!(decrypted, secret_json);

    let mut tampered = encrypted.clone();
    tampered[0] ^= 0xFF;
    if tampered.len() > 8 {
        tampered[8] ^= 0xAA;
    }
    assert!(
        unprotect_secret(&tampered).is_err(),
        "tampered DPAPI blob must fail decryption"
    );

    let mut headers = BTreeMap::new();
    headers.insert("Cookie".to_string(), "session=abc123xyz".to_string());
    headers.insert("Authorization".to_string(), "Bearer tok_secret".to_string());
    headers.insert(
        "Proxy-Authorization".to_string(),
        "Basic dXNlcjpwYXNz".to_string(),
    );
    headers.insert("X-Api-Key".to_string(), "key_987654".to_string());
    headers.insert(
        "Referer".to_string(),
        "https://example.com/watch?v=1".to_string(),
    );
    headers.insert("User-Agent".to_string(), "Mozilla/5.0".to_string());

    let redacted = redact_headers_for_log(&headers);
    assert_eq!(
        redacted.get("Cookie").map(String::as_str),
        Some("[REDACTED]")
    );
    assert_eq!(
        redacted.get("Authorization").map(String::as_str),
        Some("[REDACTED]")
    );
    assert_eq!(
        redacted.get("Proxy-Authorization").map(String::as_str),
        Some("[REDACTED]")
    );
    assert_eq!(
        redacted.get("X-Api-Key").map(String::as_str),
        Some("[REDACTED]")
    );
    assert_eq!(
        redacted.get("Referer").map(String::as_str),
        Some("https://example.com/watch?v=1")
    );
    assert_eq!(
        redacted.get("User-Agent").map(String::as_str),
        Some("Mozilla/5.0")
    );

    let line = "GET /video Cookie: secret=abc123 Authorization: Bearer xyz987";
    let clean_line = redact_log_line(line);
    assert!(!clean_line.contains("abc123"));
    assert!(!clean_line.contains("xyz987"));
    assert!(clean_line.contains("[REDACTED]"));
}

#[test]
fn mark_of_the_web_persists_zone_identifier_and_strips_userinfo() {
    let dir = tempdir().expect("tempdir");
    let file_path = dir.path().join("فيلم.mp4");
    std::fs::write(&file_path, b"mock-mp4-content").expect("write temp file");

    apply_mark_of_the_web(
        &file_path,
        "https://user:secret_pass@cdn.example.com/media/movie.mp4?token=1",
        Some("https://example.com/page\r\nZoneId=0"),
    )
    .expect("apply_mark_of_the_web must succeed");

    let ads = read_mark_of_the_web(&file_path)
        .expect("read_mark_of_the_web must succeed")
        .expect("Zone.Identifier stream must exist");
    assert!(ads.contains("[ZoneTransfer]"));
    assert!(ads.contains("ZoneId=3"));
    assert!(ads.contains("HostUrl=https://cdn.example.com/media/movie.mp4?token=1"));
    assert!(!ads.contains("secret_pass"));
    assert!(!ads.contains("ZoneId=0"));
}

#[test]
fn magnet_uri_validation_and_download_or_magnet_filter() {
    // 40-char hex BTIH
    let valid_hex = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Ubuntu";
    assert_eq!(
        validate_magnet_uri(valid_hex).expect("valid 40-hex magnet"),
        valid_hex
    );
    assert_eq!(
        validate_download_or_magnet_url(valid_hex).expect("or_magnet accepts hex magnet"),
        valid_hex
    );
    // Strict HTTP validator must still reject magnet URIs
    assert!(validate_download_url(valid_hex).is_err());

    // 32-char base32 BTIH
    let valid_b32 = "magnet:?dn=Debian&xt=urn:btih:ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    assert_eq!(
        validate_magnet_uri(valid_b32).expect("valid 32-base32 magnet"),
        valid_b32
    );

    // HTTP/HTTPS accepted by combined validator
    let http_url = "https://cdn.example.com/release.iso";
    assert_eq!(
        validate_download_or_magnet_url(http_url).expect("https accepted"),
        http_url
    );

    // Rejected magnets: bad hash length, invalid base32 digits (0/1/8/9), whitespace, control chars, non-btih, leading dash
    let bad_magnets = [
        "",
        "magnet:?",
        "magnet:?dn=NoHash",
        "magnet:?xt=urn:btih:short",
        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef0123456g",
        "magnet:?xt=urn:btih:ABCDEFGHIJKLMNOPQRSTUVWXYZ0189AB",
        "magnet:?xt=urn:sha1:0123456789abcdef0123456789abcdef01234567",
        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=has space",
        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567\n--exec=calc",
        "-magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
        "https://example.com/file.torrent",
    ];
    for bad in bad_magnets {
        assert!(
            validate_magnet_uri(bad).is_err(),
            "magnet validator must reject: {bad:?}"
        );
    }

    // Combined validator still rejects file://, javascript:, bad magnet
    for bad in [
        "file:///C:/Windows/System32/cmd.exe",
        "javascript:alert(1)",
        "magnet:?xt=urn:btih:invalid",
    ] {
        assert!(
            validate_download_or_magnet_url(bad).is_err(),
            "combined validator must reject: {bad:?}"
        );
    }
}

#[test]
fn account_lock_sites_match_exact_and_subdomains_case_insensitively() {
    assert_eq!(ACCOUNT_LOCK_SITES.len(), 14);

    let locked_urls = [
        "https://instagram.com/reel/abc",
        "https://www.instagram.com/p/xyz/",
        "https://WWW.INSTAGRAM.COM/stories/test",
        "https://instagr.am/p/xyz/",
        "https://scontent.cdninstagram.com/v/t50.mp4",
        "https://facebook.com/watch/?v=123",
        "https://m.facebook.com/reel/456",
        "https://fb.watch/abc123/",
        "https://fb.com/video",
        "https://video.fbcdn.net/v/file.mp4",
        "https://messenger.com/t/123",
        "https://m.me/page",
        "https://www.linkedin.com/posts/abc",
        "https://linkedin.com/feed/update/1",
        "https://lnkd.in/abc",
        "https://media.licdn.com/dms/video.mp4",
        "https://threads.net/@user/post/1",
        "https://www.threads.net/@user/post/2",
        "https://www.threads.com/@user/post/3",
    ];
    for url in locked_urls {
        assert!(is_account_lock_site(url), "expected locked site: {url}");
        assert!(should_strip_cookies_for_yt_dlp(url, false));
        assert!(!should_strip_cookies_for_yt_dlp(url, true));
    }

    let safe_urls = [
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://youtu.be/dQw4w9WgXcQ",
        "https://notinstagram.com/reel/1",
        "https://fakefacebook.com/watch",
        "https://vimeo.com/12345",
        "not-a-valid-url",
    ];
    for url in safe_urls {
        assert!(!is_account_lock_site(url), "must NOT lock site: {url}");
        assert!(!should_strip_cookies_for_yt_dlp(url, false));
    }
}

#[test]
fn cookie_matches_url_enforces_rfc6265_and_blocks_lock_sites() {
    assert!(cookie_matches_url(
        ".example.com",
        "/media",
        true,
        true,
        "https://cdn.example.com/media/video.mp4"
    ));
    assert!(!cookie_matches_url(
        ".example.com",
        "/media",
        true,
        true,
        "http://cdn.example.com/media/video.mp4"
    ));
    assert!(!cookie_matches_url(
        ".example.com",
        "/media",
        false,
        true,
        "https://cdn.example.com/media2/video.mp4"
    ));
    assert!(!cookie_matches_url(
        "example.com",
        "/",
        false,
        false,
        "https://sub.example.com/file.zip"
    ));
    assert!(!cookie_matches_url(
        ".facebook.com",
        "/",
        true,
        true,
        "https://evil-cdn.com/video.mp4"
    ));
    assert!(!cookie_matches_url(
        ".instagram.com",
        "/",
        true,
        true,
        "https://www.instagram.com/reel/abc"
    ));
    assert!(!cookie_matches_url(
        "mail.google.com",
        "/",
        true,
        false,
        "https://cdn.other.example/video.mp4"
    ));
}
