use core_engine::db::{
    migrations, resolve_data_root, Database, DownloadDialogUpdate, DownloadSourceKind,
    DownloadStatus, NewDownload, QueueRecord, SegmentInput, SegmentState, StreamInput, StreamType,
};
use serde_json::json;
use tempfile::tempdir;

#[test]
fn migrations_validate_cleanly() {
    migrations()
        .validate()
        .expect("SQLite migrations must pass validation");
}

#[test]
fn v2_database_upgrades_to_v3_preserving_rows_and_user_settings() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("legacy.sqlite");
    {
        // Build a V2-only schema using the canonical migration list.
        let mut conn = rusqlite::Connection::open(&db_path).expect("open raw");
        migrations()
            .to_version(&mut conn, 2)
            .expect("migrate to v2");
        conn.execute(
            "INSERT INTO settings (key, value_json, updated_at) VALUES ('max_connections', '8', 1)",
            [],
        )
        .expect("pre-existing user setting");
        conn.execute(
            "INSERT INTO downloads (url, source_kind, filename, save_path, created_at)
             VALUES ('https://cdn.example.com/old.bin', 'direct', 'old.bin', 'C:\\old.bin', 1)",
            [],
        )
        .expect("legacy row");
    }

    let db = Database::open(&db_path).expect("upgrade to latest");
    let settings = db.get_all_settings().expect("settings");
    // INSERT OR IGNORE must keep the user's existing value.
    assert_eq!(settings.get("max_connections"), Some(&json!(8)));
    assert_eq!(settings.get("auto_update_tools"), Some(&json!(true)));
    let list = db.list_downloads().expect("list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].download.filename, "old.bin");
    assert_eq!(list[0].download.format_selector, None);
}

#[test]
fn file_backed_db_enables_wal_and_foreign_keys_and_seeds_defaults() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("nested").join("hmdm.sqlite");

    let db = Database::open(&db_path).expect("open file-backed SQLite DB");
    assert_eq!(
        db.journal_mode()
            .expect("journal_mode")
            .to_ascii_lowercase(),
        "wal"
    );

    let settings = db.get_all_settings().expect("get_all_settings");
    assert_eq!(settings.get("theme"), Some(&json!("auto")));
    assert_eq!(settings.get("lang"), Some(&json!("en")));
    assert_eq!(settings.get("one_click_download"), Some(&json!(true)));
    assert_eq!(settings.get("compat_h264_720p"), Some(&json!(true)));
    assert_eq!(
        settings.get("default_format_preset"),
        Some(&json!("mp4_720p"))
    );
    // V3 speed / queue / tooling defaults.
    assert_eq!(settings.get("max_connections"), Some(&json!(16)));
    assert_eq!(settings.get("max_concurrent_downloads"), Some(&json!(3)));
    assert_eq!(settings.get("speed_limit_bps"), Some(&json!(0)));
    assert_eq!(settings.get("use_category_subfolders"), Some(&json!(false)));
    assert_eq!(settings.get("auto_update_tools"), Some(&json!(true)));

    let categories = db.list_categories().expect("list_categories");
    let names: Vec<_> = categories.iter().map(|c| c.name.as_str()).collect();
    for expected in [
        "Video",
        "Images",
        "Compressed",
        "Documents",
        "Music",
        "Programs",
    ] {
        assert!(
            names.contains(&expected),
            "missing seeded category '{expected}': {names:?}"
        );
    }

    drop(db);

    // Re-opening existing DB must remain idempotent and keep WAL.
    let reopened = Database::open(&db_path).expect("reopen existing SQLite DB");
    assert_eq!(
        reopened
            .journal_mode()
            .expect("reopen journal_mode")
            .to_ascii_lowercase(),
        "wal"
    );
    assert_eq!(
        reopened.list_categories().expect("categories").len(),
        categories.len()
    );
}

#[test]
fn downloads_segments_streams_crud_and_cascade_delete() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("crud.sqlite");
    let mut db = Database::open(&db_path).expect("open SQLite DB");

    let headers_json = r#"{"Cookie":"session=secret=123","Referer":"https://example.com/watch"}"#;
    let download_id = db
        .insert_download(&NewDownload {
            url: "https://cdn.example.com/movie.mp4".to_string(),
            final_url: None,
            page_url: Some("https://example.com/watch".to_string()),
            source_kind: DownloadSourceKind::Direct,
            title: Some("فيلم وثائقي - الحلقة ١".to_string()),
            filename: "فيلم وثائقي.mp4".to_string(),
            save_path: r"C:\Users\Test\Videos\HMDM\فيلم وثائقي.mp4".to_string(),
            category_id: Some("video".to_string()),
            queue_id: Some("main".to_string()),
            priority: 0,
            total_bytes: Some(4096),
            expected_size_estimated: false,
            etag: Some("\"etag-1\"".to_string()),
            last_modified: None,
            supports_range: true,
            format_preset: Some("mp4_1080p".to_string()),
            format_selector: Some("137+140".to_string()),
            headers_json: Some(headers_json.to_string()),
            ..Default::default()
        })
        .expect("insert_download");

    // Verify DPAPI encrypted headers_dpapi_blob on disk does NOT leak plaintext cookies.
    db.checkpoint_wal().expect("checkpoint WAL");
    let raw_db_bytes = std::fs::read(&db_path).expect("read raw sqlite file");
    assert!(
        !raw_db_bytes
            .windows(b"secret=123".len())
            .any(|w| w == b"secret=123"),
        "raw SQLite file must never contain plaintext Cookie secret"
    );

    let decrypted = db
        .decrypt_download_headers(download_id)
        .expect("decrypt headers")
        .expect("headers must exist before completion");
    assert_eq!(decrypted, headers_json);

    // Upsert 4 segments out of order and verify list_downloads returns them ordered by segment_index.
    db.upsert_segments(
        download_id,
        &[
            SegmentInput {
                segment_index: 3,
                start_byte: 3072,
                end_byte: Some(4095),
                downloaded_bytes: 0,
                state: SegmentState::Pending,
            },
            SegmentInput {
                segment_index: 0,
                start_byte: 0,
                end_byte: Some(1023),
                downloaded_bytes: 1024,
                state: SegmentState::Completed,
            },
            SegmentInput {
                segment_index: 1,
                start_byte: 1024,
                end_byte: Some(2047),
                downloaded_bytes: 512,
                state: SegmentState::Active,
            },
            SegmentInput {
                segment_index: 2,
                start_byte: 2048,
                end_byte: Some(3071),
                downloaded_bytes: 256,
                state: SegmentState::Active,
            },
        ],
    )
    .expect("upsert_segments");

    let list = db.list_downloads().expect("list_downloads");
    assert_eq!(list.len(), 1);
    let item = &list[0];
    assert_eq!(item.download.id, download_id);
    assert_eq!(item.download.format_preset, "mp4_1080p");
    assert_eq!(item.download.format_selector.as_deref(), Some("137+140"));
    assert_eq!(
        item.download.title.as_deref(),
        Some("فيلم وثائقي - الحلقة ١")
    );
    assert_eq!(item.segments.len(), 4);
    assert_eq!(item.segments[0].segment_index, 0);
    assert_eq!(item.segments[0].state, SegmentState::Completed);
    assert_eq!(item.segments[1].state, SegmentState::Active);
    assert_eq!(item.segments[3].state, SegmentState::Pending);

    // Replace streams (video, audio, subtitle).
    db.replace_streams(
        download_id,
        &[
            StreamInput {
                stream_type: StreamType::Video,
                label: "720p H.264".to_string(),
                language: None,
                resolution: Some("1280x720".to_string()),
                bandwidth: Some(2_500_000),
                url: "https://cdn.example.com/v720.m3u8".to_string(),
                selected: true,
            },
            StreamInput {
                stream_type: StreamType::Audio,
                label: "Arabic AAC".to_string(),
                language: Some("ar".to_string()),
                resolution: None,
                bandwidth: Some(128_000),
                url: "https://cdn.example.com/audio_ar.m3u8".to_string(),
                selected: true,
            },
            StreamInput {
                stream_type: StreamType::Subtitle,
                label: "Arabic VTT".to_string(),
                language: Some("ar".to_string()),
                resolution: None,
                bandwidth: None,
                url: "https://cdn.example.com/sub_ar.vtt".to_string(),
                selected: true,
            },
        ],
    )
    .expect("replace_streams");

    let streams = db.list_streams(download_id).expect("list_streams");
    assert_eq!(streams.len(), 3);

    // Mark completed -> must auto-wipe DPAPI secrets & set completed_at.
    db.update_download_status(download_id, DownloadStatus::Completed, None, None)
        .expect("mark completed");
    let completed = db
        .get_download(download_id)
        .expect("get_download")
        .expect("download exists");
    assert_eq!(completed.status, DownloadStatus::Completed);
    assert!(completed.completed_at.is_some());
    assert_eq!(
        db.decrypt_download_headers(download_id)
            .expect("decrypt after complete"),
        None,
        "DPAPI headers blob must be wiped on completion"
    );

    // Delete download -> must cascade-delete segments and streams.
    assert!(db.delete_download(download_id).expect("delete_download"));
    assert!(db
        .list_segments(download_id)
        .expect("list_segments")
        .is_empty());
    assert!(db
        .list_streams(download_id)
        .expect("list_streams")
        .is_empty());
    assert_eq!(db.count_table_rows("segments").expect("count segments"), 0);
    assert_eq!(db.count_table_rows("streams").expect("count streams"), 0);
}

fn sample_new_download(format_selector: Option<&str>) -> NewDownload {
    NewDownload {
        url: "https://www.youtube.com/watch?v=abc123".to_string(),
        final_url: None,
        page_url: Some("https://www.youtube.com/watch?v=abc123".to_string()),
        source_kind: DownloadSourceKind::Platform,
        title: Some("Sample".to_string()),
        filename: "sample.mp4".to_string(),
        save_path: r"C:\Users\Test\Videos\HMDM\sample.mp4".to_string(),
        category_id: Some("video".to_string()),
        queue_id: Some("main".to_string()),
        priority: 0,
        total_bytes: None,
        expected_size_estimated: false,
        etag: None,
        last_modified: None,
        supports_range: false,
        format_preset: Some("mp4_720p".to_string()),
        format_selector: format_selector.map(ToString::to_string),
        headers_json: None,
        ..Default::default()
    }
}

#[test]
fn v3_format_selector_defaults_to_none_and_update_before_start_rewrites_fields() {
    let db = Database::open_in_memory().expect("in-memory DB");

    let plain_id = db
        .insert_download(&sample_new_download(None))
        .expect("insert without selector");
    let plain = db.get_download(plain_id).unwrap().unwrap();
    assert_eq!(plain.format_selector, None);

    // Empty / whitespace selectors are normalized to NULL.
    let blank_id = db
        .insert_download(&sample_new_download(Some("   ")))
        .expect("insert blank selector");
    assert_eq!(
        db.get_download(blank_id).unwrap().unwrap().format_selector,
        None
    );

    db.update_download_before_start(
        plain_id,
        "فيلم 1080p.mkv",
        r"C:\Users\Test\Videos\HMDM\Video\فيلم 1080p.mkv",
        Some("documents"),
        "mkv_best",
        Some("299+251"),
    )
    .expect("update_download_before_start");

    let updated = db.get_download(plain_id).unwrap().unwrap();
    assert_eq!(updated.filename, "فيلم 1080p.mkv");
    assert_eq!(
        updated.save_path,
        r"C:\Users\Test\Videos\HMDM\Video\فيلم 1080p.mkv"
    );
    assert_eq!(updated.category_id.as_deref(), Some("documents"));
    assert_eq!(updated.format_preset, "mkv_best");
    assert_eq!(updated.format_selector.as_deref(), Some("299+251"));

    // Unknown presets are normalized; clearing the selector writes NULL.
    db.update_download_before_start(plain_id, "x.mp4", r"C:\x.mp4", None, "not-a-preset", None)
        .expect("second update");
    let cleared = db.get_download(plain_id).unwrap().unwrap();
    assert_eq!(cleared.format_preset, "mp4_720p");
    assert_eq!(cleared.format_selector, None);
    assert_eq!(cleared.category_id, None);

    // NewDownload JSON without `format_selector` must still deserialize (serde default).
    let legacy_json = serde_json::json!({
        "url": "https://cdn.example.com/a.zip",
        "final_url": null,
        "page_url": null,
        "source_kind": "direct",
        "title": null,
        "filename": "a.zip",
        "save_path": "C:\\a.zip",
        "category_id": null,
        "queue_id": null,
        "priority": 0,
        "total_bytes": null,
        "expected_size_estimated": false,
        "etag": null,
        "last_modified": null,
        "supports_range": false,
        "format_preset": null,
        "headers_json": null
    });
    let parsed: NewDownload = serde_json::from_value(legacy_json).expect("legacy NewDownload");
    assert_eq!(parsed.format_selector, None);
}

#[test]
fn tool_versions_tracks_single_active_version_per_tool() {
    let mut db = Database::open_in_memory().expect("in-memory DB");

    db.record_tool_version(
        "yt-dlp",
        "2026.11.01",
        "aaaa1111bbbb2222cccc3333dddd4444eeee5555ffff66667777888899990000",
        r"C:\Tools\yt-dlp\2026.11.01\yt-dlp.exe",
    )
    .expect("record v1");
    db.record_tool_version(
        "yt-dlp",
        "2026.12.06",
        "f5b1b60670e58b85079603c2c86e4a55ca71f50247061322ed7eec193dd65ea5",
        r"C:\Tools\yt-dlp\2026.12.06\yt-dlp.exe",
    )
    .expect("record v2");

    let active = db
        .get_active_tool_version("yt-dlp")
        .expect("get_active_tool_version")
        .expect("active version must exist");
    assert_eq!(active.version, "2026.12.06");
    assert!(active.is_active);
    assert_eq!(
        db.count_active_tool_versions("yt-dlp")
            .expect("count active"),
        1
    );
}

#[test]
fn settings_kv_round_trip() {
    let db = Database::open_in_memory().expect("in-memory DB");

    db.set_setting_json("theme", &json!("graphite"))
        .expect("set theme");
    db.set_setting_json("one_click_download", &json!(false))
        .expect("set one_click_download");
    db.set_setting_json("custom_obj", &json!({"retries": 5, "label": "هاني منسي"}))
        .expect("set custom_obj");

    assert_eq!(
        db.get_setting_json("theme").expect("get theme"),
        Some(json!("graphite"))
    );
    assert_eq!(
        db.get_setting_json("one_click_download")
            .expect("get one_click"),
        Some(json!(false))
    );
    assert_eq!(
        db.get_setting_json("custom_obj").expect("get custom_obj"),
        Some(json!({"retries": 5, "label": "هاني منسي"}))
    );
    assert_eq!(db.get_setting_json("missing").expect("get missing"), None);
}

// ---------------------------------------------------------------------------
// V4 schema (v0.3): portable mode, site memory, queues, AV scan, torrent metadata
// ---------------------------------------------------------------------------

#[test]
fn resolve_data_root_prefers_portable_flag_beside_exe() {
    let dir = tempdir().expect("tempdir");
    let exe_dir = dir.path().join("HMDM Portable");
    std::fs::create_dir_all(&exe_dir).expect("exe dir");
    let local = std::ffi::OsString::from(r"C:\Users\Test\AppData\Local");

    // Installed mode: no flag -> %LOCALAPPDATA%\HMDM
    assert_eq!(
        resolve_data_root(Some(&exe_dir), Some(local.as_os_str())),
        Some(std::path::PathBuf::from(
            r"C:\Users\Test\AppData\Local\HMDM"
        ))
    );
    assert_eq!(resolve_data_root(Some(&exe_dir), None), None);
    assert_eq!(resolve_data_root(None, None), None);

    // Portable mode: portable.flag beside hmdm.exe -> <exe_dir>\data
    std::fs::write(exe_dir.join("portable.flag"), b"").expect("flag");
    assert_eq!(
        resolve_data_root(Some(&exe_dir), Some(local.as_os_str())),
        Some(exe_dir.join("data"))
    );
    assert_eq!(
        resolve_data_root(Some(&exe_dir), None),
        Some(exe_dir.join("data"))
    );
}

fn insert_legacy_download(conn: &rusqlite::Connection) {
    conn.execute(
        "INSERT INTO downloads (url, source_kind, filename, save_path, created_at)
         VALUES ('https://cdn.example.com/legacy.zip', 'direct', 'legacy.zip', 'C:\\legacy.zip', 1)",
        [],
    )
    .expect("legacy row");
}

fn assert_v4_defaults(db: &Database) {
    let settings = db.get_all_settings().expect("settings");
    assert_eq!(settings.get("density"), Some(&json!("comfortable")));
    assert_eq!(settings.get("av_scan_enabled"), Some(&json!(true)));
    assert_eq!(
        settings.get("torrent_stop_seeding_default"),
        Some(&json!(true))
    );
    assert_eq!(settings.get("debrid_slow_timeout_secs"), Some(&json!(120)));
    assert_eq!(settings.get("compat_h264_aac"), Some(&json!(true)));
    assert_eq!(
        settings.get("browser_fallback_on_404_410"),
        Some(&json!(true))
    );
    assert_eq!(settings.get("mini_window_enabled"), Some(&json!(false)));

    let queues = db.list_queues().expect("list_queues");
    let main = queues.iter().find(|q| q.id == "main").expect("main queue");
    assert_eq!(main.days_mask, 127);
    assert_eq!(main.retry_count, 3);
    assert!(main.move_failed_to_end);
}

#[test]
fn v1_and_v3_databases_upgrade_to_v4_with_defaults_and_preserved_rows() {
    for from_version in [1usize, 3usize] {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join(format!("legacy-v{from_version}.sqlite"));
        {
            let mut conn = rusqlite::Connection::open(&db_path).expect("open raw");
            migrations()
                .to_version(&mut conn, from_version)
                .expect("migrate to legacy version");
            insert_legacy_download(&conn);
            conn.execute(
                "INSERT INTO settings (key, value_json, updated_at) VALUES ('density', '\"compact\"', 1)",
                [],
            )
            .expect("pre-existing density");
        }

        let db = Database::open(&db_path).expect("upgrade to v4");
        let list = db.list_downloads().expect("list");
        assert_eq!(
            list.len(),
            1,
            "legacy row lost upgrading from v{from_version}"
        );
        let rec = &list[0].download;
        assert_eq!(rec.filename, "legacy.zip");
        assert_eq!(rec.max_connections_override, None);
        assert_eq!(rec.post_action, None);
        assert_eq!(rec.av_scan_status, None);
        assert_eq!(rec.av_scan_detail, None);
        assert_eq!(rec.torrent_info_hash, None);
        assert_eq!(rec.torrent_selected_files_json, None);
        assert!(
            rec.torrent_stop_seeding,
            "torrent_stop_seeding defaults to 1"
        );

        // User value preserved (INSERT OR IGNORE).
        assert_eq!(
            db.get_setting_json("density").expect("density"),
            Some(json!("compact"))
        );
        db.set_setting_json("density", &json!("comfortable"))
            .expect("reset density");
        assert_v4_defaults(&db);
        assert!(db.list_site_connections().expect("sites").is_empty());
        assert_eq!(db.get_category_last_dir("video").expect("last dir"), None);
    }
}

#[test]
fn torrent_source_kind_and_v4_download_fields_round_trip() {
    let db = Database::open_in_memory().expect("db");
    let id = db
        .insert_download(&NewDownload {
            url: "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567".to_string(),
            source_kind: DownloadSourceKind::Torrent,
            filename: "ubuntu.iso".to_string(),
            save_path: r"C:\Downloads\HMDM\ubuntu.iso".to_string(),
            max_connections_override: Some(8),
            post_action: Some("shutdown".to_string()),
            torrent_info_hash: Some("0123456789abcdef0123456789abcdef01234567".to_string()),
            torrent_selected_files_json: Some("[0,2]".to_string()),
            torrent_stop_seeding: false,
            ..Default::default()
        })
        .expect("insert torrent");
    let rec = db.get_download(id).unwrap().unwrap();
    assert_eq!(rec.source_kind, DownloadSourceKind::Torrent);
    assert_eq!(rec.max_connections_override, Some(8));
    assert_eq!(rec.post_action.as_deref(), Some("shutdown"));
    assert_eq!(
        rec.torrent_info_hash.as_deref(),
        Some("0123456789abcdef0123456789abcdef01234567")
    );
    assert_eq!(rec.torrent_selected_files_json.as_deref(), Some("[0,2]"));
    assert!(!rec.torrent_stop_seeding);

    // Defaults: NewDownload::default() keeps stop-seeding ON.
    assert!(NewDownload::default().torrent_stop_seeding);
    assert_eq!(
        serde_json::to_value(DownloadSourceKind::Torrent).unwrap(),
        json!("torrent")
    );

    db.update_download_torrent_meta(id, "fedcba9876543210fedcba9876543210fedcba98", None, true)
        .expect("torrent meta");
    let rec = db.get_download(id).unwrap().unwrap();
    assert_eq!(
        rec.torrent_info_hash.as_deref(),
        Some("fedcba9876543210fedcba9876543210fedcba98")
    );
    assert_eq!(rec.torrent_selected_files_json, None);
    assert!(rec.torrent_stop_seeding);

    db.update_av_scan_result(id, "threat", Some("Trojan:Win32/Test"))
        .expect("av result");
    db.update_download_post_action(id, Some("sleep"))
        .expect("post action");
    let rec = db.get_download(id).unwrap().unwrap();
    assert_eq!(rec.av_scan_status.as_deref(), Some("threat"));
    assert_eq!(rec.av_scan_detail.as_deref(), Some("Trojan:Win32/Test"));
    assert_eq!(rec.post_action.as_deref(), Some("sleep"));
    db.update_download_post_action(id, None)
        .expect("clear action");
    assert_eq!(db.get_download(id).unwrap().unwrap().post_action, None);
}

#[test]
fn site_connections_degrade_clamp_and_relax_after_three_successes() {
    let db = Database::open_in_memory().expect("db");
    assert_eq!(
        db.get_site_max_connections("cdn.example.com").unwrap(),
        None
    );
    // Unknown host: success is a no-op.
    db.record_site_success("cdn.example.com").unwrap();
    assert!(db.list_site_connections().unwrap().is_empty());

    db.record_site_degrade("CDN.Example.com", 8).unwrap();
    assert_eq!(
        db.get_site_max_connections("cdn.example.com").unwrap(),
        Some(8)
    );
    // Stores the minimum of existing cap and new_max.
    db.record_site_degrade("cdn.example.com", 12).unwrap();
    assert_eq!(
        db.get_site_max_connections("cdn.example.com").unwrap(),
        Some(8)
    );
    db.record_site_degrade("cdn.example.com", 0).unwrap();
    assert_eq!(
        db.get_site_max_connections("cdn.example.com").unwrap(),
        Some(1),
        "cap is clamped to >= 1"
    );
    db.record_site_degrade("big.example.com", 99).unwrap();
    assert_eq!(
        db.get_site_max_connections("big.example.com").unwrap(),
        Some(32)
    );

    // Two successes do not relax; the third relaxes by one and resets the streak.
    db.record_site_success("cdn.example.com").unwrap();
    db.record_site_success("cdn.example.com").unwrap();
    assert_eq!(
        db.get_site_max_connections("cdn.example.com").unwrap(),
        Some(1)
    );
    db.record_site_success("cdn.example.com").unwrap();
    assert_eq!(
        db.get_site_max_connections("cdn.example.com").unwrap(),
        Some(2)
    );
    let rec = db
        .list_site_connections()
        .unwrap()
        .into_iter()
        .find(|r| r.host == "cdn.example.com")
        .unwrap();
    assert_eq!(rec.consecutive_ok, 0);

    // A degrade resets the streak.
    db.record_site_success("cdn.example.com").unwrap();
    db.record_site_success("cdn.example.com").unwrap();
    db.record_site_degrade("cdn.example.com", 4).unwrap();
    db.record_site_success("cdn.example.com").unwrap();
    assert_eq!(
        db.get_site_max_connections("cdn.example.com").unwrap(),
        Some(2)
    );

    // Relaxing back to >= 16 removes the cap entirely.
    db.record_site_degrade("near.example.com", 15).unwrap();
    for _ in 0..3 {
        db.record_site_success("near.example.com").unwrap();
    }
    assert_eq!(
        db.get_site_max_connections("near.example.com").unwrap(),
        None
    );

    assert!(db.clear_site_connection("BIG.example.com").unwrap());
    assert!(!db.clear_site_connection("big.example.com").unwrap());
    let hosts: Vec<String> = db
        .list_site_connections()
        .unwrap()
        .into_iter()
        .map(|r| r.host)
        .collect();
    assert_eq!(hosts, vec!["cdn.example.com".to_string()]);
}

#[test]
fn category_last_dir_round_trip() {
    let db = Database::open_in_memory().expect("db");
    assert_eq!(db.get_category_last_dir("music").unwrap(), None);
    db.set_category_last_dir("music", r"D:\موسيقى").unwrap();
    assert_eq!(
        db.get_category_last_dir("music").unwrap().as_deref(),
        Some(r"D:\موسيقى")
    );
    db.set_category_last_dir("music", r"E:\Music").unwrap();
    assert_eq!(
        db.get_category_last_dir("music").unwrap().as_deref(),
        Some(r"E:\Music")
    );
}

#[test]
fn refresh_download_link_keeps_segments_and_progress() {
    let mut db = Database::open_in_memory().expect("db");
    let id = db
        .insert_download(&NewDownload {
            url: "https://old.example.com/file.bin".to_string(),
            final_url: Some("https://cdn1.example.com/file.bin".to_string()),
            filename: "file.bin".to_string(),
            save_path: r"C:\file.bin".to_string(),
            total_bytes: Some(4096),
            supports_range: true,
            headers_json: Some(r#"{"Cookie":"old=1"}"#.to_string()),
            ..Default::default()
        })
        .unwrap();
    db.upsert_segments(
        id,
        &[SegmentInput {
            segment_index: 0,
            start_byte: 0,
            end_byte: Some(4095),
            downloaded_bytes: 2048,
            state: SegmentState::Failed,
        }],
    )
    .unwrap();
    db.update_download_status(
        id,
        DownloadStatus::NeedsRefresh,
        Some("HTTP_403"),
        Some("expired"),
    )
    .unwrap();

    db.refresh_download_link(id, "https://new.example.com/file.bin?token=2", None)
        .unwrap();
    let rec = db.get_download(id).unwrap().unwrap();
    assert_eq!(rec.url, "https://new.example.com/file.bin?token=2");
    assert_eq!(rec.final_url, None);
    assert_eq!(rec.status, DownloadStatus::Paused);
    assert_eq!(rec.error_code, None);
    assert_eq!(rec.error_message, None);
    assert_eq!(rec.downloaded_bytes, 2048);
    assert_eq!(db.list_segments(id).unwrap().len(), 1);
    // Headers untouched when None.
    assert_eq!(
        db.decrypt_download_headers(id).unwrap().as_deref(),
        Some(r#"{"Cookie":"old=1"}"#)
    );

    db.refresh_download_link(
        id,
        "https://new2.example.com/f",
        Some(r#"{"Cookie":"new=2"}"#),
    )
    .unwrap();
    assert_eq!(
        db.decrypt_download_headers(id).unwrap().as_deref(),
        Some(r#"{"Cookie":"new=2"}"#)
    );
    assert_eq!(db.get_download(id).unwrap().unwrap().downloaded_bytes, 2048);
}

#[test]
fn dialog_options_queue_crud_and_assignment() {
    let db = Database::open_in_memory().expect("db");
    let id = db.insert_download(&sample_new_download(None)).unwrap();

    db.upsert_queue(&QueueRecord {
        id: "night".to_string(),
        name: "Night Queue".to_string(),
        max_concurrent: 2,
        schedule_enabled: true,
        start_time: Some("01:00".to_string()),
        stop_time: Some("07:00".to_string()),
        post_action: Some("shutdown".to_string()),
        days_mask: 0b001_1111,
        retry_count: 5,
        move_failed_to_end: false,
    })
    .unwrap();
    let night = db
        .list_queues()
        .unwrap()
        .into_iter()
        .find(|q| q.id == "night")
        .unwrap();
    assert_eq!(night.days_mask, 31);
    assert_eq!(night.retry_count, 5);
    assert!(!night.move_failed_to_end);
    assert!(night.schedule_enabled);

    db.update_download_dialog_options(
        id,
        &DownloadDialogUpdate {
            filename: "renamed.mkv",
            save_path: r"D:\Video\renamed.mkv",
            category_id: Some("video"),
            queue_id: Some("night"),
            format_preset: "mkv_best",
            format_selector: Some("299+251"),
            max_connections_override: Some(4),
            post_action: Some("sleep"),
            torrent_selected_files_json: Some("[1]"),
            torrent_stop_seeding: false,
        },
    )
    .unwrap();
    let rec = db.get_download(id).unwrap().unwrap();
    assert_eq!(rec.filename, "renamed.mkv");
    assert_eq!(rec.save_path, r"D:\Video\renamed.mkv");
    assert_eq!(rec.queue_id.as_deref(), Some("night"));
    assert_eq!(rec.format_preset, "mkv_best");
    assert_eq!(rec.format_selector.as_deref(), Some("299+251"));
    assert_eq!(rec.max_connections_override, Some(4));
    assert_eq!(rec.post_action.as_deref(), Some("sleep"));
    assert_eq!(rec.torrent_selected_files_json.as_deref(), Some("[1]"));
    assert!(!rec.torrent_stop_seeding);

    // `main` can never be deleted.
    assert!(!db.delete_queue("main").unwrap());
    // Deleting a queue moves its downloads to `main` first.
    assert!(db.delete_queue("night").unwrap());
    assert_eq!(
        db.get_download(id).unwrap().unwrap().queue_id.as_deref(),
        Some("main")
    );
    assert!(!db.delete_queue("night").unwrap());

    db.upsert_queue(&QueueRecord {
        id: "music".to_string(),
        name: "Music".to_string(),
        max_concurrent: 1,
        schedule_enabled: false,
        start_time: None,
        stop_time: None,
        post_action: None,
        days_mask: 127,
        retry_count: 3,
        move_failed_to_end: true,
    })
    .unwrap();
    db.assign_download_queue(id, "music").unwrap();
    assert_eq!(
        db.get_download(id).unwrap().unwrap().queue_id.as_deref(),
        Some("music")
    );
    // Upsert updates existing rows.
    let mut music = db
        .list_queues()
        .unwrap()
        .into_iter()
        .find(|q| q.id == "music")
        .unwrap();
    music.name = "Music Night".to_string();
    db.upsert_queue(&music).unwrap();
    assert!(db
        .list_queues()
        .unwrap()
        .iter()
        .any(|q| q.id == "music" && q.name == "Music Night"));
}

#[test]
fn v02_to_v03_migration_preserves_downloads_segments_and_settings() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("hmdm.db");

    // Seed an authentic v0.2.x database (schema V1 + V2, user_version = 2).
    {
        let conn = rusqlite::Connection::open(&db_path).expect("open raw sqlite");
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE categories (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 extensions_csv TEXT NOT NULL,
                 default_dir TEXT
             );
             INSERT INTO categories (id, name, extensions_csv, default_dir) VALUES
                 ('video', 'Video', 'mp4,mkv', 'Video'),
                 ('compressed', 'Compressed', 'zip,7z', 'Compressed');
             CREATE TABLE queues (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 max_concurrent INTEGER NOT NULL DEFAULT 3,
                 schedule_enabled INTEGER NOT NULL DEFAULT 0,
                 start_time TEXT,
                 stop_time TEXT,
                 post_action TEXT
             );
             INSERT INTO queues (id, name, max_concurrent, schedule_enabled, start_time, stop_time, post_action) VALUES
                 ('main', 'Main Queue', 3, 0, NULL, NULL, NULL);
             CREATE TABLE downloads (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 url TEXT NOT NULL,
                 final_url TEXT,
                 page_url TEXT,
                 source_kind TEXT NOT NULL,
                 title TEXT,
                 filename TEXT NOT NULL,
                 save_path TEXT NOT NULL,
                 category_id TEXT REFERENCES categories(id) ON DELETE SET NULL,
                 queue_id TEXT REFERENCES queues(id) ON DELETE SET NULL,
                 priority INTEGER NOT NULL DEFAULT 0,
                 status TEXT NOT NULL DEFAULT 'queued',
                 total_bytes INTEGER,
                 expected_size_estimated INTEGER NOT NULL DEFAULT 0,
                 downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                 etag TEXT,
                 last_modified TEXT,
                 supports_range INTEGER NOT NULL DEFAULT 0,
                 headers_dpapi_blob BLOB,
                 attempts INTEGER NOT NULL DEFAULT 0,
                 error_code TEXT,
                 error_message TEXT,
                 created_at INTEGER NOT NULL,
                 completed_at INTEGER,
                 format_preset TEXT NOT NULL DEFAULT 'mp4_720p'
             );
             CREATE TABLE segments (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 download_id INTEGER NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
                 segment_index INTEGER NOT NULL,
                 start_byte INTEGER NOT NULL,
                 end_byte INTEGER,
                 downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                 state TEXT NOT NULL DEFAULT 'pending',
                 UNIQUE(download_id, segment_index)
             );
             CREATE TABLE streams (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 download_id INTEGER NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
                 stream_type TEXT NOT NULL,
                 label TEXT NOT NULL,
                 language TEXT,
                 resolution TEXT,
                 bandwidth INTEGER,
                 url TEXT NOT NULL,
                 selected INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE tool_versions (
                 tool_name TEXT NOT NULL,
                 version TEXT NOT NULL,
                 sha256 TEXT NOT NULL,
                 install_path TEXT NOT NULL,
                 installed_at INTEGER NOT NULL,
                 is_active INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (tool_name, version)
             );
             CREATE TABLE settings (
                 key TEXT PRIMARY KEY,
                 value_json TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             INSERT INTO settings (key, value_json, updated_at) VALUES
                 ('theme', '\"graphite\"', 100),
                 ('lang', '\"ar\"', 100),
                 ('one_click_download', 'false', 100),
                 ('default_format_preset', '\"mp4_1080p\"', 100);
             INSERT INTO downloads (url, source_kind, filename, save_path, category_id, queue_id, status, total_bytes, downloaded_bytes, supports_range, created_at, format_preset) VALUES
                 ('https://cdn.example.com/a.mp4', 'direct', 'a.mp4', 'D:\\Downloads\\a.mp4', 'video', 'main', 'queued', 1000, 0, 1, 1, 'mp4_720p'),
                 ('https://cdn.example.com/b.mp4', 'direct', 'b.mp4', 'D:\\Downloads\\b.mp4', 'video', 'main', 'paused', 2000, 800, 1, 2, 'mp4_1080p'),
                 ('https://cdn.example.com/c.zip', 'direct', 'c.zip', 'D:\\Downloads\\c.zip', 'compressed', 'main', 'downloading', 4000, 1500, 1, 3, 'mp4_720p'),
                 ('https://cdn.example.com/d.mp4', 'platform', 'd.mp4', 'D:\\Downloads\\d.mp4', 'video', 'main', 'completed', 5000, 5000, 1, 4, 'audio_mp3');
             INSERT INTO segments (download_id, segment_index, start_byte, end_byte, downloaded_bytes, state) VALUES
                 (2, 0, 0, 1999, 800, 'active'),
                 (3, 0, 0, 3999, 1500, 'active');
             PRAGMA user_version = 2;",
        )
        .expect("seed v2 db");
    }

    let db = Database::open(&db_path).expect("upgrade v2 -> v4");
    let rows = db.list_downloads().expect("list migrated downloads");
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|r| r.download.torrent_stop_seeding));
    assert_eq!(db.list_segments(2).expect("segs for #2").len(), 1);
    assert_eq!(db.list_segments(3).expect("segs for #3").len(), 1);

    assert_eq!(
        db.get_setting_json("theme").unwrap(),
        Some(serde_json::json!("graphite"))
    );
    assert_eq!(
        db.get_setting_json("lang").unwrap(),
        Some(serde_json::json!("ar"))
    );
    assert_eq!(
        db.get_setting_json("default_format_preset").unwrap(),
        Some(serde_json::json!("mp4_1080p"))
    );

    // New v4 tables work immediately after upgrade.
    db.set_category_last_dir("video", r"D:\Videos\HMDM")
        .unwrap();
    assert_eq!(
        db.get_category_last_dir("video").unwrap().as_deref(),
        Some(r"D:\Videos\HMDM")
    );
    db.record_site_degrade("slow.example.com", 4).unwrap();
    assert_eq!(
        db.get_site_max_connections("slow.example.com").unwrap(),
        Some(4)
    );

    let conn = rusqlite::Connection::open(&db_path).expect("verify user_version");
    let ver: i64 = conn
        .query_row("PRAGMA user_version;", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ver, 7);
    assert!(
        db.list_categories()
            .expect("categories")
            .iter()
            .any(|c| c.id == "images"),
        "images category must exist after upgrade"
    );
}

#[test]
fn v6_done_ranges_lease_checkpoint_light_list_and_stale_cleanup() {
    use core_engine::db::{merge_intervals, total_interval_bytes};

    assert_eq!(
        merge_intervals(vec![(10, 20), (0, 9), (25, 30), (21, 24)]),
        vec![(0, 30)]
    );
    assert_eq!(total_interval_bytes(&[(0, 9), (5, 14), (20, 29)]), 25);

    let dir = tempdir().expect("tempdir");
    let mut db = Database::open(&dir.path().join("v6.sqlite")).expect("open");

    let dl_active = db
        .insert_download(&sample_new_download(Some("active.bin")))
        .expect("insert active");
    let dl_queued = db
        .insert_download(&sample_new_download(Some("stale.bin")))
        .expect("insert queued");
    let dl_done = db
        .insert_download(&sample_new_download(Some("done.bin")))
        .expect("insert done");

    db.save_lease_checkpoint(
        dl_active,
        &[(0, 99), (100, 199), (500, 599)],
        &[SegmentInput {
            segment_index: 0,
            start_byte: 200,
            end_byte: Some(499),
            downloaded_bytes: 50,
            state: SegmentState::Active,
        }],
    )
    .expect("save lease checkpoint");
    db.update_download_status(dl_active, DownloadStatus::Downloading, None, None)
        .expect("mark downloading");
    db.upsert_segments(
        dl_done,
        &[SegmentInput {
            segment_index: 0,
            start_byte: 0,
            end_byte: Some(99),
            downloaded_bytes: 100,
            state: SegmentState::Completed,
        }],
    )
    .expect("done seg");
    db.update_download_status(dl_done, DownloadStatus::Completed, None, None)
        .expect("mark done");

    assert_eq!(
        db.get_done_ranges(dl_active).expect("ranges"),
        vec![(0, 199), (500, 599)]
    );
    assert_eq!(db.list_segments(dl_active).expect("active segs").len(), 1);
    assert_eq!(
        db.get_download(dl_active)
            .expect("get")
            .unwrap()
            .downloaded_bytes,
        350
    );

    let light = db.list_downloads_light().expect("list_light");
    let active_row = light.iter().find(|r| r.download.id == dl_active).unwrap();
    let done_row = light.iter().find(|r| r.download.id == dl_done).unwrap();
    let queued_row = light.iter().find(|r| r.download.id == dl_queued).unwrap();
    assert_eq!(active_row.segments.len(), 1);
    assert_eq!(done_row.segments.len(), 0);
    assert_eq!(queued_row.segments.len(), 0);

    let removed = db
        .delete_stale_queued_downloads()
        .expect("delete stale queued");
    assert_eq!(removed, 1);
    assert!(db.get_download(dl_queued).expect("get").is_none());
    assert!(db.get_download(dl_active).expect("get").is_some());
    assert!(db.get_download(dl_done).expect("get").is_some());
}

#[test]
fn open_or_recover_backs_up_corrupt_db_and_recreates_fresh_persistent_db() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("hmdm.db");
    let wal_path = dir.path().join("hmdm.db-wal");
    let shm_path = dir.path().join("hmdm.db-shm");

    let garbage = b"not a valid sqlite database header - corrupted bytes 12345";
    std::fs::write(&db_path, garbage).expect("write corrupt db");
    std::fs::write(&wal_path, b"stale wal data").expect("write stale wal");
    std::fs::write(&shm_path, b"stale shm data").expect("write stale shm");

    let (db, backup_opt) = Database::open_or_recover(&db_path).expect("recover corrupt db");
    let backup_path = backup_opt.expect("backup path must be returned for corrupt db");
    assert!(backup_path.is_file(), "backup file must exist");
    assert_eq!(std::fs::read(&backup_path).unwrap(), garbage);
    let backup_wal = std::path::PathBuf::from(format!("{}-wal", backup_path.display()));
    let backup_shm = std::path::PathBuf::from(format!("{}-shm", backup_path.display()));
    let entries: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let len = e.metadata().map(|m| m.len()).unwrap_or(0);
            format!("{name}({len})")
        })
        .collect();
    assert!(
        backup_wal.is_file(),
        "stale -wal backup must exist; dir={entries:?}, backup_path={}",
        backup_path.display()
    );
    assert_eq!(std::fs::read(&backup_wal).unwrap(), b"stale wal data");
    assert!(
        backup_shm.is_file(),
        "stale -shm backup must exist; dir={entries:?}"
    );
    assert_eq!(std::fs::read(&backup_shm).unwrap(), b"stale shm data");
    if wal_path.exists() {
        assert_ne!(std::fs::read(&wal_path).unwrap(), b"stale wal data");
    }

    let id = db
        .insert_download(&sample_new_download(None))
        .expect("fresh db must be writable");
    drop(db);

    let reopened = Database::open(&db_path).expect("reopen recovered persistent db");
    assert!(reopened.get_download(id).unwrap().is_some());
}

#[test]
fn v6_to_v7_migration_preserves_rows_seeds_clipboard_settings_and_enables_site_rules() {
    use core_engine::site_rules::NewSiteRule;

    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("v6-to-v7.sqlite");
    {
        let mut conn = rusqlite::Connection::open(&db_path).expect("open raw v6");
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .expect("fk on");
        migrations()
            .to_version(&mut conn, 6)
            .expect("migrate to v6");
        conn.execute(
            "INSERT INTO downloads (url, source_kind, filename, save_path, category_id, queue_id, status, total_bytes, downloaded_bytes, supports_range, created_at)
             VALUES ('https://cdn.example.com/existing.iso', 'direct', 'existing.iso', 'D:\\Downloads\\existing.iso', 'compressed', 'main', 'paused', 4096, 1024, 1, 100)",
            [],
        )
        .expect("insert v6 download");
        let dl_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO segments (download_id, segment_index, start_byte, end_byte, downloaded_bytes, state)
             VALUES (?1, 0, 0, 4095, 1024, 'active')",
            [dl_id],
        )
        .expect("insert v6 segment");
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value_json, updated_at) VALUES ('theme', '\"graphite\"', 50)",
            [],
        )
        .expect("set user theme");
    }

    let db = Database::open(&db_path).expect("upgrade v6 -> v7");

    let conn = rusqlite::Connection::open(&db_path).expect("verify user_version");
    let ver: i64 = conn
        .query_row("PRAGMA user_version;", [], |r| r.get(0))
        .expect("user_version");
    assert_eq!(ver, 7);

    // Existing downloads, segments, and user settings remain intact.
    let list = db.list_downloads().expect("list downloads");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].download.filename, "existing.iso");
    assert_eq!(list[0].download.downloaded_bytes, 1024);
    assert_eq!(list[0].segments.len(), 1);
    assert_eq!(
        db.get_setting_json("theme").expect("theme"),
        Some(json!("graphite"))
    );

    // V7 seeded clipboard settings exist with expected defaults.
    assert_eq!(
        db.get_setting_json("clipboard_monitor_enabled")
            .expect("clipboard_monitor_enabled"),
        Some(json!(false))
    );
    assert_eq!(
        db.get_setting_json("clipboard_ignored_domains")
            .expect("clipboard_ignored_domains"),
        Some(json!([]))
    );
    assert_eq!(
        db.get_setting_json("clipboard_capture_magnets")
            .expect("clipboard_capture_magnets"),
        Some(json!(true))
    );
    assert_eq!(
        db.get_setting_json("clipboard_capture_media")
            .expect("clipboard_capture_media"),
        Some(json!(true))
    );

    // site_rules table works immediately after upgrade.
    let rule_id = db
        .upsert_site_rule(&NewSiteRule {
            host_pattern: "*.example.com".to_string(),
            max_connections: Some(4),
            ..Default::default()
        })
        .expect("insert site rule after v7 upgrade");
    assert!(rule_id > 0);
    assert_eq!(db.list_site_rules().expect("list site rules").len(), 1);
}
