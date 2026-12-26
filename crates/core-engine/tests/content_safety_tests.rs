use std::fs;
use std::path::PathBuf;

use core_engine::content_safety::{
    check_html_adult_metadata, check_masquerading_filename, check_redirect_chain_safety,
    check_url_safety, check_yt_dlp_age_limit, domain_hash64, load_external_blocklist_if_valid,
    ContentSafetyError, SafetyBlockReason, SafetyCategory,
};
use sha2::{Digest, Sha256};
use tempfile::tempdir;

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn build_test_hmsb(adult_hashes: &[u64], gambling_hashes: &[u64]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + (adult_hashes.len() + gambling_hashes.len()) * 8);
    out.extend_from_slice(b"HMSB");
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(adult_hashes.len() as u32).to_le_bytes());
    out.extend_from_slice(&(gambling_hashes.len() as u32).to_le_bytes());
    for h in adult_hashes {
        out.extend_from_slice(&h.to_le_bytes());
    }
    for h in gambling_hashes {
        out.extend_from_slice(&h.to_le_bytes());
    }
    out
}

fn build_test_hmsb_v2(
    adult_hashes: &[u64],
    gambling_hashes: &[u64],
    malware_hashes: &[u64],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(
        20 + (adult_hashes.len() + gambling_hashes.len() + malware_hashes.len()) * 8,
    );
    out.extend_from_slice(b"HMSB");
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(adult_hashes.len() as u32).to_le_bytes());
    out.extend_from_slice(&(gambling_hashes.len() as u32).to_le_bytes());
    out.extend_from_slice(&(malware_hashes.len() as u32).to_le_bytes());
    for h in adult_hashes {
        out.extend_from_slice(&h.to_le_bytes());
    }
    for h in gambling_hashes {
        out.extend_from_slice(&h.to_le_bytes());
    }
    for h in malware_hashes {
        out.extend_from_slice(&h.to_le_bytes());
    }
    out
}

#[test]
fn domain_hash64_matches_standard_fnv1a_vectors_and_normalizes_host() {
    assert_eq!(domain_hash64(""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(domain_hash64("a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(domain_hash64("foobar"), 0x8594_4171_f739_67e8);
    assert_eq!(domain_hash64("example.com"), 0x5768_4663_4e27_14c6);
    assert_eq!(domain_hash64("github.com"), 0x6b1b_f3db_c775_5d59);
    assert_eq!(
        domain_hash64("  Example.COM.  "),
        domain_hash64("example.com")
    );
}

#[test]
fn blocks_direct_and_subdomain_adult_hosts_with_bilingual_messages() {
    let cases = [
        "https://pornhub.com/view_video.php?viewkey=123",
        "https://cdn-01.ev.pornhub.com/stream/master.m3u8",
        "https://www.xvideos.com/video999/clip",
        "https://m.xhamster.com/videos/sample",
        "https://onlyfans.com/creator/media.mp4",
        "https://chaturbate.com/room/stream.m3u8",
    ];

    for url in cases {
        let decision = check_url_safety(url, None, None);
        assert!(decision.blocked, "expected adult URL to be blocked: {url}");
        assert!(
            matches!(
                decision.reason,
                Some(SafetyBlockReason::BlockedDomain {
                    category: SafetyCategory::Adult,
                    ..
                })
            ),
            "expected Adult BlockedDomain for {url}, got {:?}",
            decision.reason
        );
        let ar = decision
            .user_message_ar
            .as_deref()
            .expect("Arabic message required when blocked");
        let en = decision
            .user_message_en
            .as_deref()
            .expect("English message required when blocked");
        assert!(!ar.trim().is_empty());
        assert!(!en.trim().is_empty());
    }
}

#[test]
fn blocks_uppercase_trailing_dot_port_and_userinfo_bypass_tricks() {
    let bypass_urls = [
        "HTTPS://WWW.PORNHUB.COM.:8443/watch/clip.mp4",
        "https://github.com@pornhub.com/video.mp4",
        "https://safe-user:secret@xhamster.com:443/stream.m3u8",
        "https://en.wikipedia.org@bet365.com./live",
    ];

    for url in bypass_urls {
        let decision = check_url_safety(url, None, None);
        assert!(
            decision.blocked,
            "expected bypass attempt to be blocked: {url}"
        );
        assert!(matches!(
            decision.reason,
            Some(SafetyBlockReason::BlockedDomain { .. })
        ));
    }
}

#[test]
fn blocks_gambling_domains_and_subdomains() {
    let gambling_urls = [
        "https://www.bet365.com/",
        "https://m.1xbet.com/en/live",
        "https://stake.com/casino/games",
        "https://poker.pokerstars.com/download/client.exe",
        "https://casino.888casino.com/lobby",
        "https://sportsbook.draftkings.com/leagues",
    ];

    for url in gambling_urls {
        let decision = check_url_safety(url, None, None);
        assert!(
            decision.blocked,
            "expected gambling URL to be blocked: {url}"
        );
        assert!(
            matches!(
                decision.reason,
                Some(SafetyBlockReason::BlockedDomain {
                    category: SafetyCategory::Gambling,
                    ..
                })
            ),
            "expected Gambling BlockedDomain for {url}, got {:?}",
            decision.reason
        );
        assert!(decision.user_message_ar.is_some());
        assert!(decision.user_message_en.is_some());
    }
}

#[test]
fn blocks_when_page_url_or_referrer_url_is_blocked_even_for_generic_cdn() {
    let media_url = "https://cdn-media.example.net/assets/video_720p.mp4";

    let via_page = check_url_safety(media_url, Some("https://www.xvideos.com/video42"), None);
    assert!(via_page.blocked);
    assert!(matches!(
        via_page.reason,
        Some(SafetyBlockReason::BlockedDomain {
            category: SafetyCategory::Adult,
            ..
        })
    ));

    let via_referrer = check_url_safety(
        media_url,
        Some("https://cdn-media.example.net/player"),
        Some("https://www.bet365.com/live"),
    );
    assert!(via_referrer.blocked);
    assert!(matches!(
        via_referrer.reason,
        Some(SafetyBlockReason::BlockedDomain {
            category: SafetyCategory::Gambling,
            ..
        })
    ));
}

#[test]
fn check_redirect_chain_safety_catches_hidden_redirects_and_allows_clean_chains() {
    let blocked_chain = [
        "https://short.example.com/r/abc123",
        "https://tracker.example.org/click?id=9",
        "https://cdn.pornhub.com/video/final.mp4",
    ];
    let decision = check_redirect_chain_safety(&blocked_chain);
    assert!(decision.blocked);
    assert!(matches!(
        decision.reason,
        Some(SafetyBlockReason::BlockedDomain {
            category: SafetyCategory::Adult,
            ..
        })
    ));

    let clean_chain = [
        "https://short.example.com/r/ubuntu",
        "https://releases.ubuntu.com/24.04/ubuntu-24.04-desktop-amd64.iso",
    ];
    let clean = check_redirect_chain_safety(&clean_chain);
    assert!(!clean.blocked);
    assert!(clean.reason.is_none());
    assert!(clean.user_message_ar.is_none());
    assert!(clean.user_message_en.is_none());
}

#[test]
fn checks_magnet_dn_explicit_heuristics_and_blocked_trackers() {
    let explicit_magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Exclusive.Porn.XXX.1080p.mp4";
    let decision = check_url_safety(explicit_magnet, None, None);
    assert!(decision.blocked);
    assert!(matches!(
        decision.reason,
        Some(SafetyBlockReason::ExplicitMagnetOrFilename { .. })
    ));
    assert!(decision.user_message_ar.is_some());
    assert!(decision.user_message_en.is_some());

    let blocked_tracker_magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Archive.2026&tr=https%3A%2F%2Ftracker.pornhub.com%2Fannounce";
    let tracker_decision = check_url_safety(blocked_tracker_magnet, None, None);
    assert!(tracker_decision.blocked);
    assert!(matches!(
        tracker_decision.reason,
        Some(SafetyBlockReason::BlockedDomain {
            category: SafetyCategory::Adult,
            ..
        })
    ));

    let clean_magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Ubuntu+24.04+LTS+Desktop+ISO&tr=https%3A%2F%2Ftorrent.ubuntu.com%2Fannounce";
    let clean = check_url_safety(clean_magnet, None, None);
    assert!(!clean.blocked, "clean Ubuntu magnet should not be blocked");
}

#[test]
fn blocks_explicit_path_keywords_without_false_positives_on_normal_sites() {
    let explicit_direct = check_url_safety(
        "https://files.example.net/uploads/hardcore-porn-clip.mp4",
        None,
        None,
    );
    assert!(explicit_direct.blocked);
    assert!(matches!(
        explicit_direct.reason,
        Some(SafetyBlockReason::ExplicitMagnetOrFilename { .. })
    ));

    let safe_urls = [
        "https://github.com/rust-lang/rust",
        "https://github.com/infinitered/nsfwjs",
        "https://www.reddit.com/r/rust/comments/123/async_guide",
        "https://en.wikipedia.org/wiki/Scunthorpe_problem",
        "https://en.wikipedia.org/wiki/Essex",
        "https://scunthorpe.example.com/council/minutes.pdf",
        "https://classic.example.com/archive/symphony.flac",
        "https://assessment.example.com/reports/2026/summary.pdf",
        "https://www.rust-lang.org/learn",
        "https://crates.io/crates/tokio",
        "https://archive.org/download/public-domain-film/clip.mp4",
    ];

    for url in safe_urls {
        let decision = check_url_safety(url, Some(url), None);
        assert!(
            !decision.blocked,
            "false positive on safe URL '{url}': {:?}",
            decision.reason
        );
        assert!(decision.reason.is_none());
        assert!(decision.user_message_ar.is_none());
        assert!(decision.user_message_en.is_none());
    }
}

#[test]
fn detects_html_rta_and_adult_rating_meta_tags_case_insensitively() {
    let rta_head = r#"<head><meta name="RATING" content="RTA-5042-1996-1400-1577-RTA"></head>"#;
    let d1 = check_html_adult_metadata(rta_head);
    assert!(d1.blocked);
    assert!(matches!(
        d1.reason,
        Some(SafetyBlockReason::AdultPageMetadata { .. })
    ));
    assert!(d1.user_message_ar.is_some());
    assert!(d1.user_message_en.is_some());

    let adult_meta = r#"<head><META content='adult' name='rating'></head>"#;
    let d2 = check_html_adult_metadata(adult_meta);
    assert!(d2.blocked);
    assert!(matches!(
        d2.reason,
        Some(SafetyBlockReason::AdultPageMetadata { .. })
    ));

    let mature_meta = r#"<meta name="rating" content="MATURE">"#;
    let d3 = check_html_adult_metadata(mature_meta);
    assert!(d3.blocked);

    let rta_lowercase = r#"<meta content="rta-5042-1996-1400-1577-rta" name="rating">"#;
    let d4 = check_html_adult_metadata(rta_lowercase);
    assert!(d4.blocked);

    let general_meta = r#"<head><title>Rust Docs</title><meta name="rating" content="general"><meta name="description" content="Programming"></head>"#;
    let clean = check_html_adult_metadata(general_meta);
    assert!(!clean.blocked);
    assert!(clean.reason.is_none());
}

#[test]
fn checks_yt_dlp_age_limit_threshold_at_18() {
    for allowed in [None, Some(0), Some(13), Some(17)] {
        let decision = check_yt_dlp_age_limit(allowed);
        assert!(
            !decision.blocked,
            "age_limit {allowed:?} should not be blocked"
        );
    }

    for blocked in [18u32, 21u32] {
        let decision = check_yt_dlp_age_limit(Some(blocked));
        assert!(decision.blocked, "age_limit {blocked} must be blocked");
        assert_eq!(
            decision.reason,
            Some(SafetyBlockReason::AgeRestrictedMedia { age_limit: blocked })
        );
        assert!(decision.user_message_ar.is_some());
        assert!(decision.user_message_en.is_some());
    }
}

#[test]
fn loads_verified_external_blocklist_and_rejects_tampered_or_malformed_files() {
    let dir = tempdir().expect("create tempdir");

    // 1. Valid HMSB v1 binary with matching SHA-256
    let mut adult = vec![
        domain_hash64("alpha.invalid"),
        domain_hash64("beta.invalid"),
    ];
    adult.sort_unstable();
    let mut gambling = vec![domain_hash64("gamma.invalid")];
    gambling.sort_unstable();
    let valid_bytes = build_test_hmsb(&adult, &gambling);
    let valid_sha = sha256_hex(&valid_bytes);
    let valid_path = dir.path().join("valid.bin");
    fs::write(&valid_path, &valid_bytes).expect("write valid.bin");

    let loaded = load_external_blocklist_if_valid(&valid_path, &valid_sha)
        .expect("valid verified blocklist must load");
    assert_eq!(loaded.len(), 3);
    assert!(loaded.contains(&domain_hash64("alpha.invalid")));
    assert!(loaded.contains(&domain_hash64("gamma.invalid")));

    // 2. Tampered file fails SHA-256 verification
    let mut tampered = valid_bytes.clone();
    tampered[16] ^= 0xff;
    let tampered_path = dir.path().join("tampered.bin");
    fs::write(&tampered_path, &tampered).expect("write tampered.bin");
    let err = load_external_blocklist_if_valid(&tampered_path, &valid_sha)
        .expect_err("tampered file must fail SHA-256 check");
    assert!(matches!(err, ContentSafetyError::HashMismatch { .. }));

    // 3. Invalid expected SHA-256 string rejected
    let bad_sha = load_external_blocklist_if_valid(&valid_path, "not-a-sha256")
        .expect_err("invalid expected hash must fail");
    assert!(matches!(
        bad_sha,
        ContentSafetyError::InvalidExpectedHash(_)
    ));

    // 4. Malformed binary (wrong magic) rejected even with matching SHA-256
    let bad_magic = b"NOPE\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00";
    let bad_magic_path = dir.path().join("bad_magic.bin");
    fs::write(&bad_magic_path, bad_magic).expect("write bad_magic.bin");
    let bad_magic_err = load_external_blocklist_if_valid(&bad_magic_path, &sha256_hex(bad_magic))
        .expect_err("wrong magic must be rejected");
    assert!(matches!(
        bad_magic_err,
        ContentSafetyError::MalformedBlocklist(_)
    ));

    // 5. Unsorted hashes rejected even with matching SHA-256
    let unsorted_bytes = build_test_hmsb(&[200, 100], &[]);
    let unsorted_path = dir.path().join("unsorted.bin");
    fs::write(&unsorted_path, &unsorted_bytes).expect("write unsorted.bin");
    let unsorted_err =
        load_external_blocklist_if_valid(&unsorted_path, &sha256_hex(&unsorted_bytes))
            .expect_err("unsorted hashes must be rejected");
    assert!(matches!(
        unsorted_err,
        ContentSafetyError::MalformedBlocklist(_)
    ));

    // 6. Valid HMSB v2 binary with adult, gambling, and malware sections
    let mut malware = vec![
        domain_hash64("dropper.invalid"),
        domain_hash64("phish.invalid"),
    ];
    malware.sort_unstable();
    let v2_bytes = build_test_hmsb_v2(&adult, &gambling, &malware);
    let v2_sha = sha256_hex(&v2_bytes);
    let v2_path = dir.path().join("valid_v2.bin");
    fs::write(&v2_path, &v2_bytes).expect("write valid_v2.bin");

    let v2_loaded = load_external_blocklist_if_valid(&v2_path, &v2_sha)
        .expect("valid verified HMSB v2 blocklist must load");
    assert_eq!(v2_loaded.len(), 5);
    assert!(v2_loaded.contains(&domain_hash64("dropper.invalid")));
    assert!(v2_loaded.contains(&domain_hash64("phish.invalid")));

    // 7. Unsorted malware section in HMSB v2 rejected
    let unsorted_v2 = build_test_hmsb_v2(&adult, &gambling, &[999, 111]);
    let unsorted_v2_path = dir.path().join("unsorted_v2.bin");
    fs::write(&unsorted_v2_path, &unsorted_v2).expect("write unsorted_v2.bin");
    let unsorted_v2_err =
        load_external_blocklist_if_valid(&unsorted_v2_path, &sha256_hex(&unsorted_v2))
            .expect_err("unsorted malware section must be rejected");
    assert!(matches!(
        unsorted_v2_err,
        ContentSafetyError::MalformedBlocklist(_)
    ));

    // 8. Real seeded data/safety_hashes.bin is valid HMSB v2 with >= 220 entries
    let repo_bin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/safety_hashes.bin");
    let repo_bytes = fs::read(&repo_bin).expect("read crates/core-engine/data/safety_hashes.bin");
    assert_eq!(
        u16::from_le_bytes([repo_bytes[4], repo_bytes[5]]),
        2,
        "seeded safety_hashes.bin should be HMSB v2"
    );
    let repo_loaded = load_external_blocklist_if_valid(&repo_bin, &sha256_hex(&repo_bytes))
        .expect("seeded safety_hashes.bin must parse cleanly");
    assert!(
        repo_loaded.len() >= 220,
        "expected >= 220 seeded safety hashes (120 adult + 80 gambling + malware), got {}",
        repo_loaded.len()
    );
}

#[test]
fn blocks_malware_and_phishing_domains_without_blocking_benign_mainstream_sites() {
    let malware_urls = [
        "https://malware.testing.google.test/testing/malware/",
        "https://sub.malware.testing.google.test/payload.bin",
        "https://testsafebrowsing.appspot.com/s/phishing.html",
        "https://phishing.testing.google.test/login",
        "https://steamcommunnity.com/tradeoffer/new",
        "https://coinhive.com/lib/coinhive.min.js",
    ];

    for url in malware_urls {
        let decision = check_url_safety(url, None, None);
        assert!(
            decision.blocked,
            "expected malware/phishing URL blocked: {url}"
        );
        assert!(
            matches!(
                decision.reason,
                Some(SafetyBlockReason::BlockedDomain {
                    category: SafetyCategory::MalwarePhishing,
                    ..
                })
            ),
            "expected MalwarePhishing BlockedDomain for {url}, got {:?}",
            decision.reason
        );
        assert!(
            decision
                .user_message_ar
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            "Arabic message required for malware block"
        );
        assert!(
            decision
                .user_message_en
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            "English message required for malware block"
        );
    }

    let via_ref = check_url_safety(
        "https://cdn.example.net/payload.zip",
        None,
        Some("https://testsafebrowsing.appspot.com/s/malware.html"),
    );
    assert!(via_ref.blocked);
    assert!(matches!(
        via_ref.reason,
        Some(SafetyBlockReason::BlockedDomain {
            category: SafetyCategory::MalwarePhishing,
            ..
        })
    ));

    let benign_mainstream = [
        "https://github.com/Marwangasser1/hmdm/releases/download/v0.3.0/HMDM_0.3.0_x64-setup.exe",
        "https://www.google.com/search?q=rust",
        "https://www.microsoft.com/en-us/windows",
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://discord.com/download",
        "https://steamcommunity.com/",
        "https://www.paypal.com/",
        "https://www.apple.com/",
        "https://my-app.appspot.com/index.html",
    ];
    for url in benign_mainstream {
        let decision = check_url_safety(url, Some(url), None);
        assert!(
            !decision.blocked,
            "benign mainstream URL must NEVER be blocked: {url} -> {:?}",
            decision.reason
        );
    }
}

#[test]
fn detects_masquerading_double_extension_executables_and_allows_legitimate_installers() {
    let deceptive_filenames = [
        "invoice.pdf.exe",
        "vacation_clip.mp4.scr",
        "PHOTO.JPG.EXE",
        "archive.zip.bat",
        "report.docx.lnk",
        "track.mp3.ps1",
        "readme.txt.vbs",
        "movie.mkv.cmd",
        "budget.xlsx.hta",
        "deck.pptx.js",
        "avatar.png.pif",
        "disc.iso.com",
        "clip.avi.jse",
        "pic.webp.wsf",
        "bundle.rar.msc",
        "backup.7z.vbe",
        "invoice.pdf.exe   .",
        "movie.mp4  .scr..",
        "photo.jpeg\u{202E}.exe",
        "contract_\u{202E}fdp.exe",
    ];

    for name in deceptive_filenames {
        let decision = check_masquerading_filename(name);
        assert!(
            decision.blocked,
            "expected masquerading filename to be blocked: {name:?}"
        );
        assert!(
            matches!(
                decision.reason,
                Some(SafetyBlockReason::MasqueradingExecutable { .. })
            ),
            "expected MasqueradingExecutable for {name:?}, got {:?}",
            decision.reason
        );
        assert!(decision.user_message_ar.is_some());
        assert!(decision.user_message_en.is_some());
    }

    let url_masquerade = check_url_safety(
        "https://files.example.net/downloads/receipt.pdf.exe",
        None,
        None,
    );
    assert!(url_masquerade.blocked);
    assert!(matches!(
        url_masquerade.reason,
        Some(SafetyBlockReason::MasqueradingExecutable { .. })
    ));

    let legitimate_filenames = [
        "HMDM_0.3.0_x64-setup.exe",
        "installer.msi",
        "vcredist_x64.exe",
        "app.bundle.min.js",
        "document.pdf",
        "movie.1080p.mp4",
        "archive.tar.gz",
        "backup.2026.01.zip",
        "pdf.exe",
        "تثبيت_البرنامج.exe",
    ];
    for name in legitimate_filenames {
        let decision = check_masquerading_filename(name);
        assert!(
            !decision.blocked,
            "legitimate filename must NOT be blocked: {name:?} -> {:?}",
            decision.reason
        );
    }
}

#[test]
fn yt_dlp_probe_json_extracts_age_limit_for_enforcement() {
    let json_18 = r#"{
        "title": "Age Restricted Clip",
        "age_limit": 18,
        "formats": []
    }"#;
    let info_18 = core_engine::sidecars::yt_dlp::parse_yt_dlp_probe_json(json_18)
        .expect("parse age_limit=18 probe json");
    assert_eq!(info_18.age_limit, Some(18));
    assert!(check_yt_dlp_age_limit(info_18.age_limit).blocked);

    let json_0 = r#"{
        "title": "General Tutorial",
        "age_limit": 0,
        "formats": []
    }"#;
    let info_0 = core_engine::sidecars::yt_dlp::parse_yt_dlp_probe_json(json_0)
        .expect("parse age_limit=0 probe json");
    assert_eq!(info_0.age_limit, Some(0));
    assert!(!check_yt_dlp_age_limit(info_0.age_limit).blocked);
}
