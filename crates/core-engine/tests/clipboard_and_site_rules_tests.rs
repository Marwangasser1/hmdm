use core_engine::clipboard::{
    ClipboardCandidate, ClipboardCandidateKind, ClipboardMonitorConfig, ClipboardMonitorState,
};
use core_engine::db::{Database, DbError};
use core_engine::site_rules::{
    match_site_rule, normalize_host_pattern, validate_site_rule, NewSiteRule, SiteRule,
    SiteRuleError,
};
use tempfile::tempdir;

fn enabled_cfg() -> ClipboardMonitorConfig {
    ClipboardMonitorConfig {
        enabled: true,
        ..Default::default()
    }
}

#[test]
fn clipboard_default_config_is_disabled_with_60s_ttl() {
    let cfg = ClipboardMonitorConfig::default();
    assert!(!cfg.enabled);
    assert!(cfg.capture_direct_files);
    assert!(cfg.capture_media_urls);
    assert!(cfg.capture_magnets);
    assert!(cfg.ignored_domains.is_empty());
    assert_eq!(cfg.dedupe_ttl_secs, 60);
}

#[test]
fn clipboard_disabled_returns_empty() {
    let mut state = ClipboardMonitorState::new();
    let cfg = ClipboardMonitorConfig::default();
    let res = state.evaluate_text("https://cdn.example.com/archive.zip", 100, &cfg);
    assert!(res.is_empty());
}

#[test]
fn clipboard_classifies_direct_files_media_streams_and_magnets() {
    let mut state = ClipboardMonitorState::new();
    let cfg = enabled_cfg();

    let direct = state.evaluate_text(
        "https://cdn.example.com/releases/app-1.0.ZIP?token=abc#frag",
        100,
        &cfg,
    );
    assert_eq!(
        direct,
        vec![ClipboardCandidate {
            url: "https://cdn.example.com/releases/app-1.0.ZIP?token=abc#frag".to_string(),
            kind: ClipboardCandidateKind::DirectFile {
                ext: "zip".to_string()
            },
        }]
    );

    let hls = state.evaluate_text("https://stream.example.com/live/master.m3u8?k=1", 101, &cfg);
    assert_eq!(
        hls,
        vec![ClipboardCandidate {
            url: "https://stream.example.com/live/master.m3u8?k=1".to_string(),
            kind: ClipboardCandidateKind::MediaStream,
        }]
    );

    let yt = state.evaluate_text("https://www.youtube.com/watch?v=dQw4w9WgXcQ", 102, &cfg);
    assert_eq!(
        yt,
        vec![ClipboardCandidate {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            kind: ClipboardCandidateKind::MediaStream,
        }]
    );

    let magnet_url = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=ubuntu.iso";
    let mag = state.evaluate_text(magnet_url, 103, &cfg);
    assert_eq!(
        mag,
        vec![ClipboardCandidate {
            url: magnet_url.to_string(),
            kind: ClipboardCandidateKind::Magnet,
        }]
    );
}

#[test]
fn clipboard_extracts_multiline_clean_urls_and_skips_prose_and_unsafe_schemes() {
    let mut state = ClipboardMonitorState::new();
    let cfg = enabled_cfg();

    // Plain prose containing a URL must be skipped.
    assert!(state
        .evaluate_text(
            "Hey check out https://cdn.example.com/file.zip when you can!",
            100,
            &cfg
        )
        .is_empty());

    // Multi-paragraph chatter with a URL on its own line must be skipped.
    let chatter = "Here is the build log.\nhttps://cdn.example.com/build.exe\nThanks!";
    assert!(state.evaluate_text(chatter, 101, &cfg).is_empty());

    // Unsafe schemes must be rejected.
    for unsafe_text in [
        "javascript:alert(1)",
        "file:///C:/Windows/System32/cmd.exe",
        "data:application/zip;base64,UEsFBg==",
        "ftp://files.example.com/archive.zip",
        "magnet:?xt=urn:btih:invalidshort",
        "-https://cdn.example.com/evil.zip",
    ] {
        assert!(
            state.evaluate_text(unsafe_text, 102, &cfg).is_empty(),
            "unsafe clipboard input must be rejected: {unsafe_text}"
        );
    }

    // Ordinary webpages (non-file, non-media) must not trigger capture.
    assert!(state
        .evaluate_text("https://docs.example.com/getting-started", 103, &cfg)
        .is_empty());
    assert!(state
        .evaluate_text("https://www.youtube.com/", 104, &cfg)
        .is_empty());

    // Clean multi-line URL list succeeds.
    let multiline = "  https://cdn.example.com/a.pdf \r\n\nhttps://youtu.be/abc123XYZ\r\n";
    let res = state.evaluate_text(multiline, 105, &cfg);
    assert_eq!(res.len(), 2);
    assert_eq!(
        res[0].kind,
        ClipboardCandidateKind::DirectFile {
            ext: "pdf".to_string()
        }
    );
    assert_eq!(res[1].kind, ClipboardCandidateKind::MediaStream);
}

#[test]
fn clipboard_ignores_localhost_loopback_dot_local_and_ignored_domains() {
    let mut state = ClipboardMonitorState::new();
    let mut cfg = enabled_cfg();
    cfg.ignored_domains = vec![
        "Intranet.Example.COM".to_string(),
        "*.blocked.org".to_string(),
    ];

    for blocked in [
        "http://localhost:8080/app.zip",
        "http://sub.localhost/app.zip",
        "http://127.0.0.1:9000/app.zip",
        "http://[::1]:8080/app.zip",
        "http://nas.local/movie.mkv",
        "https://intranet.example.com/report.pdf",
        "https://files.intranet.example.com/report.pdf",
        "https://blocked.org/pkg.msi",
        "https://cdn.blocked.org/pkg.msi",
    ] {
        assert!(
            state.evaluate_text(blocked, 100, &cfg).is_empty(),
            "domain must be ignored: {blocked}"
        );
    }

    // Lookalike suffix must NOT be ignored.
    let allowed = state.evaluate_text("https://notblocked.org/pkg.msi", 101, &cfg);
    assert_eq!(allowed.len(), 1);
}

#[test]
fn clipboard_respects_category_toggles() {
    let mut state = ClipboardMonitorState::new();

    let mut no_direct = enabled_cfg();
    no_direct.capture_direct_files = false;
    assert!(state
        .evaluate_text("https://cdn.example.com/file.7z", 100, &no_direct)
        .is_empty());
    assert_eq!(
        state
            .evaluate_text("https://www.youtube.com/watch?v=xyz123", 100, &no_direct)
            .len(),
        1
    );

    let mut no_media = enabled_cfg();
    no_media.capture_media_urls = false;
    assert!(state
        .evaluate_text("https://vimeo.com/123456789", 101, &no_media)
        .is_empty());
    assert!(state
        .evaluate_text("https://cdn.example.com/stream.m3u8", 101, &no_media)
        .is_empty());

    let mut no_magnets = enabled_cfg();
    no_magnets.capture_magnets = false;
    assert!(state
        .evaluate_text(
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
            102,
            &no_magnets
        )
        .is_empty());
}

#[test]
fn clipboard_dedupes_within_ttl_expires_after_ttl_and_suppresses_internal_copies() {
    let mut state = ClipboardMonitorState::new();
    let cfg = enabled_cfg(); // 60s TTL
    let url = "https://cdn.example.com/archive.tar.gz";

    assert_eq!(state.evaluate_text(url, 1000, &cfg).len(), 1);
    // Within TTL -> suppressed.
    assert!(state.evaluate_text(url, 1059, &cfg).is_empty());
    // At TTL boundary -> expired, triggers again.
    assert_eq!(state.evaluate_text(url, 1060, &cfg).len(), 1);

    // Internal copy from HMDM suppresses capture within TTL.
    let internal_url = "https://cdn.example.com/internal.iso";
    state.mark_internal_copy(internal_url, 2000);
    assert!(state.evaluate_text(internal_url, 2010, &cfg).is_empty());
    // After TTL expires, external re-copy works again.
    assert_eq!(state.evaluate_text(internal_url, 2060, &cfg).len(), 1);
}

#[test]
fn site_rules_normalize_host_pattern_handles_valid_and_rejects_invalid() {
    assert_eq!(
        normalize_host_pattern("HTTPS://CDN.Example.COM/path/to/file?x=1#top").unwrap(),
        "cdn.example.com"
    );
    assert_eq!(
        normalize_host_pattern("example.com.").unwrap(),
        "example.com"
    );
    assert_eq!(
        normalize_host_pattern("https://*.Example.COM/foo").unwrap(),
        "*.example.com"
    );
    assert_eq!(
        normalize_host_pattern("  *.cdn.example.org.  ").unwrap(),
        "*.cdn.example.org"
    );

    for bad in [
        "",
        "   ",
        "example .com",
        "example.com\n",
        "example.com\r\n",
        "*",
        "*.",
        "*.*.example.com",
        "foo.*.example.com",
        "*example.com",
        "example..com",
        ".example.com",
        "-bad.example.com",
        "bad-.example.com",
        "user:pass@example.com",
        "javascript:alert(1)",
        "ex_ample.com",
    ] {
        assert!(
            matches!(
                normalize_host_pattern(bad),
                Err(SiteRuleError::InvalidPattern(_))
            ),
            "expected InvalidPattern for '{bad}'"
        );
    }
}

#[test]
fn site_rules_validate_rejects_bad_connections_headers_and_save_dir() {
    // Valid rule passes and normalizes.
    let ok = validate_site_rule(&NewSiteRule {
        host_pattern: "HTTPS://Files.Example.COM/".to_string(),
        enabled: true,
        max_connections: Some(8),
        speed_limit_bps: Some(500_000),
        save_dir: Some(r"D:\Downloads\Example".to_string()),
        custom_headers_json: Some(
            r#"{"Authorization":"Bearer secret-token","Referer":"https://example.com"}"#
                .to_string(),
        ),
        disable_floating_button: true,
        bypass_interception: false,
        notes: Some("  VIP mirror  ".to_string()),
    })
    .expect("valid rule");
    assert_eq!(ok.host_pattern, "files.example.com");
    assert_eq!(ok.max_connections, Some(8));
    assert_eq!(ok.save_dir.as_deref(), Some(r"D:\Downloads\Example"));

    // max_connections out of 1..=32 rejected.
    for bad_conn in [0, 33, 100] {
        let err = validate_site_rule(&NewSiteRule {
            host_pattern: "example.com".to_string(),
            max_connections: Some(bad_conn),
            ..Default::default()
        })
        .unwrap_err();
        assert_eq!(err, SiteRuleError::InvalidMaxConnections(bad_conn));
    }

    // Invalid headers JSON / non-string values / CRLF / control chars rejected.
    for bad_headers in [
        "not json",
        "[1, 2, 3]",
        r#"{"X-Num": 123}"#,
        r#"{"X-Test": "ok\r\nInjected: evil"}"#,
        r#"{"X-Test": "line1\nline2"}"#,
        r#"{"Bad\rHeader": "value"}"#,
        r#"{"Bad Header": "value"}"#,
        r#"{"": "value"}"#,
        "{\"X-Null\":\"a\u{0000}b\"}",
    ] {
        let err = validate_site_rule(&NewSiteRule {
            host_pattern: "example.com".to_string(),
            custom_headers_json: Some(bad_headers.to_string()),
            ..Default::default()
        })
        .unwrap_err();
        assert!(
            matches!(err, SiteRuleError::InvalidHeaders(_)),
            "expected InvalidHeaders for {bad_headers}, got {err:?}"
        );
    }

    // Traversal or control chars in save_dir rejected.
    for bad_dir in [
        r"D:\Downloads\..\Windows",
        "../escape",
        r"C:\Temp\bad\..",
        "D:\\Downloads\r\n",
        "D:\\Downloads\0evil",
    ] {
        let err = validate_site_rule(&NewSiteRule {
            host_pattern: "example.com".to_string(),
            save_dir: Some(bad_dir.to_string()),
            ..Default::default()
        })
        .unwrap_err();
        assert!(
            matches!(err, SiteRuleError::InvalidSaveDir(_)),
            "expected InvalidSaveDir for {bad_dir:?}, got {err:?}"
        );
    }
}

#[test]
fn site_rules_match_specificity_disabled_and_tie_breaker() {
    let rules = vec![
        SiteRule {
            id: 10,
            host_pattern: "*.example.com".to_string(),
            enabled: true,
            max_connections: Some(2),
            speed_limit_bps: None,
            save_dir: None,
            custom_headers_json: None,
            disable_floating_button: false,
            bypass_interception: false,
            notes: None,
        },
        SiteRule {
            id: 20,
            host_pattern: "*.cdn.example.com".to_string(),
            enabled: true,
            max_connections: Some(4),
            speed_limit_bps: None,
            save_dir: None,
            custom_headers_json: None,
            disable_floating_button: false,
            bypass_interception: false,
            notes: None,
        },
        SiteRule {
            id: 30,
            host_pattern: "eu.cdn.example.com".to_string(),
            enabled: true,
            max_connections: Some(8),
            speed_limit_bps: None,
            save_dir: None,
            custom_headers_json: None,
            disable_floating_button: false,
            bypass_interception: false,
            notes: None,
        },
        SiteRule {
            id: 1,
            host_pattern: "eu.cdn.example.com".to_string(),
            enabled: false, // disabled must be skipped even with lower id
            max_connections: Some(1),
            speed_limit_bps: None,
            save_dir: None,
            custom_headers_json: None,
            disable_floating_button: true,
            bypass_interception: true,
            notes: None,
        },
    ];

    // Exact match wins over wildcards.
    let m1 = match_site_rule(&rules, "https://eu.cdn.example.com/file.zip").unwrap();
    assert_eq!(m1.id, 30);

    // Longer wildcard suffix beats shorter wildcard suffix.
    let m2 = match_site_rule(&rules, "https://us.cdn.example.com/file.zip").unwrap();
    assert_eq!(m2.id, 20);

    // Shorter wildcard matches other subdomains.
    let m3 = match_site_rule(&rules, "files.example.com").unwrap();
    assert_eq!(m3.id, 10);

    // Wildcard *.example.com does not match unrelated suffix or apex.
    assert!(match_site_rule(&rules, "https://notexample.com/file.zip").is_none());
    assert!(match_site_rule(&rules, "https://example.com/file.zip").is_none());

    // Lower id tie-breaker for identical specificity.
    let tied = vec![
        SiteRule {
            id: 9,
            host_pattern: "*.mirror.org".to_string(),
            enabled: true,
            max_connections: Some(6),
            speed_limit_bps: None,
            save_dir: None,
            custom_headers_json: None,
            disable_floating_button: false,
            bypass_interception: false,
            notes: None,
        },
        SiteRule {
            id: 3,
            host_pattern: "*.mirror.org".to_string(),
            enabled: true,
            max_connections: Some(2),
            speed_limit_bps: None,
            save_dir: None,
            custom_headers_json: None,
            disable_floating_button: false,
            bypass_interception: false,
            notes: None,
        },
    ];
    assert_eq!(
        match_site_rule(&tied, "https://a.mirror.org/x.zip")
            .unwrap()
            .id,
        3
    );
}

#[test]
fn sqlite_site_rules_crud_round_trip_and_dpapi_encryption_at_rest() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("site_rules.sqlite");
    let db = Database::open(&db_path).expect("open db");

    let secret_header = "Bearer super-secret-site-token-998877";
    let headers_json = format!(r#"{{"Authorization":"{secret_header}","X-Custom":"v1"}}"#);

    let id1 = db
        .upsert_site_rule(&NewSiteRule {
            host_pattern: "HTTPS://CDN.Example.COM/downloads".to_string(),
            enabled: true,
            max_connections: Some(6),
            speed_limit_bps: Some(1_048_576),
            save_dir: Some(r"D:\Downloads\CDN".to_string()),
            custom_headers_json: Some(headers_json.clone()),
            disable_floating_button: true,
            bypass_interception: false,
            notes: Some("Throttled CDN".to_string()),
        })
        .expect("upsert exact rule");

    let id2 = db
        .upsert_site_rule(&NewSiteRule {
            host_pattern: "*.example.com".to_string(),
            enabled: true,
            max_connections: Some(3),
            speed_limit_bps: None,
            save_dir: None,
            custom_headers_json: None,
            disable_floating_button: false,
            bypass_interception: true,
            notes: None,
        })
        .expect("upsert wildcard rule");

    // Verify raw SQLite column and on-disk DB bytes do NOT contain plaintext secret!
    db.checkpoint_wal().expect("checkpoint wal");
    let raw_db_bytes = std::fs::read(&db_path).expect("read raw sqlite file");
    assert!(
        !raw_db_bytes
            .windows(secret_header.len())
            .any(|w| w == secret_header.as_bytes()),
        "raw SQLite file must never contain plaintext site rule Authorization secret"
    );

    {
        let raw_conn = rusqlite::Connection::open(&db_path).expect("open raw conn");
        let raw_val: rusqlite::types::Value = raw_conn
            .query_row(
                "SELECT custom_headers_json FROM site_rules WHERE id = ?1",
                [id1],
                |row| row.get(0),
            )
            .expect("select raw column");
        match raw_val {
            rusqlite::types::Value::Blob(bytes) => {
                assert!(!bytes.is_empty());
                assert!(
                    !bytes
                        .windows(secret_header.len())
                        .any(|w| w == secret_header.as_bytes()),
                    "raw custom_headers_json blob must be DPAPI ciphertext, not plaintext"
                );
            }
            other => panic!("expected DPAPI BLOB in custom_headers_json, got {other:?}"),
        }
    }

    // List decrypts headers transparently.
    let rules = db.list_site_rules().expect("list rules");
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].id, id1);
    assert_eq!(rules[0].host_pattern, "cdn.example.com");
    assert_eq!(rules[0].max_connections, Some(6));
    assert_eq!(rules[0].speed_limit_bps, Some(1_048_576));
    assert_eq!(rules[0].save_dir.as_deref(), Some(r"D:\Downloads\CDN"));
    assert_eq!(
        rules[0].custom_headers_json.as_deref(),
        Some(headers_json.as_str())
    );
    assert!(rules[0].disable_floating_button);
    assert!(!rules[0].bypass_interception);

    // Upsert on same host_pattern updates existing row and returns same id.
    let updated_id = db
        .upsert_site_rule(&NewSiteRule {
            host_pattern: "cdn.example.com".to_string(),
            enabled: true,
            max_connections: Some(12),
            speed_limit_bps: Some(2_097_152),
            save_dir: Some(r"D:\Downloads\CDN2".to_string()),
            custom_headers_json: None,
            disable_floating_button: false,
            bypass_interception: false,
            notes: Some("Updated".to_string()),
        })
        .expect("update existing rule");
    assert_eq!(updated_id, id1);

    let matched_exact = db
        .match_site_rule_for_url("https://cdn.example.com/pkg.zip")
        .expect("match exact")
        .expect("rule found");
    assert_eq!(matched_exact.id, id1);
    assert_eq!(matched_exact.max_connections, Some(12));
    assert_eq!(matched_exact.custom_headers_json, None);

    let matched_wild = db
        .match_site_rule_for_url("https://other.example.com/pkg.zip")
        .expect("match wildcard")
        .expect("rule found");
    assert_eq!(matched_wild.id, id2);
    assert!(matched_wild.bypass_interception);

    // Validation error propagates through upsert_site_rule.
    let bad = db.upsert_site_rule(&NewSiteRule {
        host_pattern: "bad..host".to_string(),
        ..Default::default()
    });
    assert!(matches!(
        bad,
        Err(DbError::SiteRule(SiteRuleError::InvalidPattern(_)))
    ));

    // Delete works and returns false on missing id.
    assert!(db.delete_site_rule(id1).expect("delete id1"));
    assert!(!db.delete_site_rule(id1).expect("delete id1 again"));
    assert_eq!(db.list_site_rules().expect("list after delete").len(), 1);
}
