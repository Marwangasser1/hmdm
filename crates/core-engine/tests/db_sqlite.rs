use core_engine::db::{
    migrations, Database, DownloadSourceKind, DownloadStatus, NewDownload, SegmentInput,
    SegmentState, StreamInput, StreamType,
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
    for expected in ["Video", "Compressed", "Documents", "Music", "Programs"] {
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
