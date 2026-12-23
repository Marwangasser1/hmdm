use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use core_engine::formats::FormatPreset;
use core_engine::job_object::spawn_isolated_tokio;
use core_engine::sidecars::fast_video::{
    run_fast_video_download, FastVideoError, FastVideoRequest,
};
use core_engine::sidecars::ffmpeg_tools::{
    build_compress_args, build_convert_args, parse_ffmpeg_progress_line, parse_ffprobe_json,
    run_ffmpeg_tool, CompressPreset, ConvertPreset, MediaCodecInfo,
};
use core_engine::sidecars::m3u8dl::{build_m3u8dl_args, parse_m3u8dl_line, M3u8Event, M3u8JobSpec};
use core_engine::sidecars::yt_dlp::{
    build_yt_dlp_args, build_yt_dlp_probe_args, decide_yt_dlp_update, parse_sha256sums_for_asset,
    parse_yt_dlp_line, parse_yt_dlp_probe_json, NetscapeCookie, TempCookiesFile, UpdateDecision,
    YtDlpEvent, YtDlpJobSpec, YtDlpUpdateChannel,
};
use core_engine::sidecars::SidecarError;
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

#[tokio::test]
async fn job_object_kills_spawned_child_on_drop() {
    let ping = Path::new(r"C:\Windows\System32\PING.EXE");
    let args = vec!["-n".to_string(), "30".to_string(), "127.0.0.1".to_string()];
    let (guard, mut child) =
        spawn_isolated_tokio(ping, &args, &[], None).expect("spawn_isolated_tokio must succeed");

    let pid = child.id().expect("spawned child must have PID");
    // SAFETY: OpenProcess queries an owned handle for exit status only and closes on drop.
    let proc_handle = unsafe {
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .expect("OpenProcess on live child")
    };

    let mut code = 0u32;
    let alive = unsafe { GetExitCodeProcess(proc_handle, &mut code).is_ok() }
        && code == STILL_ACTIVE.0 as u32;
    assert!(
        alive,
        "spawned child must be alive before dropping JobObjectGuard"
    );

    // Dropping JobObjectGuard must terminate the process via KILL_ON_JOB_CLOSE.
    drop(guard);

    let deadline = Instant::now();
    let mut terminated = false;
    while deadline.elapsed() < Duration::from_secs(3) {
        if let Ok(Some(_)) = child.try_wait() {
            terminated = true;
            break;
        }
        let mut exit_code = 0u32;
        if unsafe { GetExitCodeProcess(proc_handle, &mut exit_code).is_ok() }
            && exit_code != STILL_ACTIVE.0 as u32
        {
            terminated = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    unsafe {
        let _ = CloseHandle(proc_handle);
    }
    assert!(
        terminated,
        "child process was not killed when JobObjectGuard dropped"
    );
}

#[test]
fn format_presets_cover_mp4_variants_other_video_and_audio_only() {
    assert_eq!(FormatPreset::default(), FormatPreset::Mp4720p);
    assert_eq!(FormatPreset::all().len(), 9);
    assert_eq!(FormatPreset::from_id("unknown"), FormatPreset::Mp4720p);
    assert_eq!(FormatPreset::from_id("MP4_1080P"), FormatPreset::Mp41080p);

    assert_eq!(
        FormatPreset::Mp4720p.yt_dlp_args(),
        &[
            "-S",
            "res:720,vcodec:h264,acodec:m4a",
            "--merge-output-format",
            "mp4"
        ]
    );
    assert!(FormatPreset::AudioMp3.is_audio_only());
    assert!(FormatPreset::AudioM4a.is_audio_only());
    assert!(FormatPreset::AudioOpus.is_audio_only());
    assert!(!FormatPreset::Mp4720p.is_audio_only());
    assert!(!FormatPreset::MkvBest.is_audio_only());

    for preset in FormatPreset::all() {
        let round_trip = FormatPreset::from_id(preset.as_str());
        assert_eq!(round_trip, *preset);
        assert!(!preset.yt_dlp_args().is_empty());
    }
}

#[test]
fn yt_dlp_args_enforce_deno_double_dash_and_temp_cookies_cleanup() {
    let dir = tempdir().expect("tempdir");
    let cookie_path: PathBuf;

    {
        let cookies = TempCookiesFile::create_in(
            dir.path(),
            &[NetscapeCookie {
                domain: ".youtube.com".to_string(),
                include_subdomains: true,
                path: "/".to_string(),
                secure: true,
                expires_at: 1_900_000_000,
                name: "SID".to_string(),
                value: "secret_sid_value".to_string(),
            }],
        )
        .expect("create TempCookiesFile");
        cookie_path = cookies.path().to_path_buf();
        assert!(cookie_path.is_file());
        let text = std::fs::read_to_string(&cookie_path).expect("read cookies");
        assert!(text.starts_with("# Netscape HTTP Cookie File"));
        assert!(text.contains("secret_sid_value"));

        let mut headers = BTreeMap::new();
        headers.insert(
            "Referer".to_string(),
            "https://www.youtube.com/watch?v=1".to_string(),
        );
        let spec = YtDlpJobSpec {
            url: "https://www.youtube.com/watch?v=abc123".to_string(),
            output_template: dir.path().join("%(title)s.%(ext)s"),
            format_preset: FormatPreset::Mp4720p,
            format_selector: None,
            deno_path: PathBuf::from(r"C:\Tools\deno\deno.exe"),
            ffmpeg_path: PathBuf::from(r"C:\Tools\ffmpeg\bin\ffmpeg.exe"),
            cookies_path: Some(cookie_path.clone()),
            headers,
            impersonate: None,
        };

        let args = build_yt_dlp_args(&spec).expect("build_yt_dlp_args");
        assert!(
            args.windows(2)
                .any(|w| w[0] == "--concurrent-fragments" && w[1] == "16"),
            "must set --concurrent-fragments 16: {args:?}"
        );
        assert!(
            args.windows(2)
                .any(|w| w[0] == "--http-chunk-size" && w[1] == "10M"),
            "must set --http-chunk-size 10M: {args:?}"
        );
        assert!(
            args.windows(2)
                .any(|w| w[0] == "--js-runtimes" && w[1].starts_with("deno:")),
            "must configure Deno runtime: {args:?}"
        );
        assert!(
            !args.iter().any(|a| a.to_ascii_lowercase().contains("bun")),
            "must NEVER configure Bun: {args:?}"
        );
        let len = args.len();
        assert_eq!(args[len - 2], "--");
        assert_eq!(args[len - 1], "https://www.youtube.com/watch?v=abc123");

        let custom_spec = YtDlpJobSpec {
            format_selector: Some("299+140/best".to_string()),
            ..spec
        };
        let custom_args = build_yt_dlp_args(&custom_spec).expect("custom selector");
        assert!(custom_args
            .windows(2)
            .any(|w| w[0] == "-f" && w[1] == "299+140/best"));
        assert!(!custom_args.iter().any(|a| a == "-S"));
    }

    assert!(
        !cookie_path.exists(),
        "TempCookiesFile must delete temporary cookies on drop"
    );

    // Reject injection URL and CRLF header values.
    let bad_url_spec = YtDlpJobSpec {
        url: "--exec=calc.exe".to_string(),
        output_template: dir.path().join("out.mp4"),
        format_preset: FormatPreset::Mp4720p,
        format_selector: None,
        deno_path: PathBuf::from(r"C:\Tools\deno\deno.exe"),
        ffmpeg_path: PathBuf::from(r"C:\Tools\ffmpeg\bin\ffmpeg.exe"),
        cookies_path: None,
        headers: BTreeMap::new(),
        impersonate: None,
    };
    assert!(matches!(
        build_yt_dlp_args(&bad_url_spec),
        Err(SidecarError::Security(_))
    ));

    let mut bad_headers = BTreeMap::new();
    bad_headers.insert("X-Test".to_string(), "ok\r\n--exec=calc.exe".to_string());
    let bad_header_spec = YtDlpJobSpec {
        url: "https://example.com/watch?v=1".to_string(),
        output_template: dir.path().join("out.mp4"),
        format_preset: FormatPreset::Mp4720p,
        format_selector: None,
        deno_path: PathBuf::from(r"C:\Tools\deno\deno.exe"),
        ffmpeg_path: PathBuf::from(r"C:\Tools\ffmpeg\bin\ffmpeg.exe"),
        cookies_path: None,
        headers: bad_headers,
        impersonate: None,
    };
    assert!(matches!(
        build_yt_dlp_args(&bad_header_spec),
        Err(SidecarError::InvalidHeader(_))
    ));
}

#[test]
fn yt_dlp_golden_progress_age_gate_drm_and_update_policy() {
    let raw = include_str!("../../../tests/fixtures/sidecars/yt_dlp_output.txt");
    let events: Vec<YtDlpEvent> = raw.lines().filter_map(parse_yt_dlp_line).collect();

    assert!(events.iter().any(|e| matches!(
        e,
        YtDlpEvent::Progress(p) if (p.percent - 25.0).abs() < 0.01 && p.downloaded_bytes == 1_048_576
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        YtDlpEvent::Progress(p) if (p.percent - 25.0).abs() < 0.01 && p.total_bytes == Some(8_388_608)
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        YtDlpEvent::Progress(p) if (p.percent - 100.0).abs() < 0.01
    )));
    assert!(events
        .iter()
        .any(|e| matches!(e, YtDlpEvent::PostProcessing { .. })));
    assert!(events
        .iter()
        .any(|e| matches!(e, YtDlpEvent::AgeGateDetected)));
    assert!(events
        .iter()
        .any(|e| matches!(e, YtDlpEvent::DrmDetected(_))));

    let sums = include_str!("../../../tests/fixtures/sidecars/yt_dlp_sha256sums.txt");
    assert_eq!(
        parse_sha256sums_for_asset(sums, "yt-dlp_win.zip").as_deref(),
        Some("f5b1b60670e58b85079603c2c86e4a55ca71f50247061322ed7eec193dd65ea5")
    );
    assert_eq!(parse_sha256sums_for_asset(sums, "missing.zip"), None);

    let now = 1_700_000_000i64;
    assert_eq!(
        decide_yt_dlp_update(now - 3600, now, false, YtDlpUpdateChannel::Stable),
        UpdateDecision::UpToDate
    );
    assert_eq!(
        decide_yt_dlp_update(now - 86_400, now, false, YtDlpUpdateChannel::Stable),
        UpdateDecision::CheckStable
    );
    assert_eq!(
        decide_yt_dlp_update(now - 7_200, now, true, YtDlpUpdateChannel::Stable),
        UpdateDecision::TryStableThenNightly
    );
    assert_eq!(
        decide_yt_dlp_update(now - 300, now, true, YtDlpUpdateChannel::Stable),
        UpdateDecision::FallbackToNightly
    );
}

#[test]
fn m3u8dl_args_and_golden_output_parser() {
    let dir = tempdir().expect("tempdir");
    let mut headers = BTreeMap::new();
    headers.insert(
        "Referer".to_string(),
        "https://cinema.example.com/".to_string(),
    );
    headers.insert("Cookie".to_string(), "cf=123".to_string());

    let spec = M3u8JobSpec {
        url: "https://cdn.example.com/episode/master.m3u8".to_string(),
        save_dir: dir.path().to_path_buf(),
        save_name: "فيلم\u{202E}4pm".to_string(),
        ffmpeg_path: PathBuf::from(r"C:\Tools\ffmpeg\bin\ffmpeg.exe"),
        prefer_arabic_audio: true,
        prefer_arabic_subtitles: true,
        external_subtitles: vec![dir.path().join("ar.vtt")],
        headers,
    };

    let args = build_m3u8dl_args(&spec).expect("build_m3u8dl_args");
    assert!(args
        .windows(2)
        .any(|w| w[0] == "--thread-count" && w[1] == "16"));
    assert!(
        args.windows(2)
            .any(|w| w[0] == "-M" && w[1] == "format=mp4"),
        "expected N_m3u8DL-RE mux flag '-M format=mp4', got: {args:?}"
    );
    assert!(args
        .windows(2)
        .any(|w| w[0] == "--save-name" && !w[1].contains('\u{202E}')));
    assert!(args.iter().any(|a| a == "--ffmpeg-binary-path"));
    assert!(args.iter().any(|a| a == "--select-audio"));
    assert!(args.iter().any(|a| a == "--select-subtitle"));
    assert!(args.iter().any(|a| a == "--mux-import"));
    assert!(args
        .windows(2)
        .any(|w| w[0] == "-H" && w[1].starts_with("Referer:")));
    let len = args.len();
    assert_eq!(args[len - 2], "--");
    assert_eq!(args[len - 1], "https://cdn.example.com/episode/master.m3u8");

    let raw = include_str!("../../../tests/fixtures/sidecars/n_m3u8dl_re_output.txt");
    let events: Vec<M3u8Event> = raw.lines().filter_map(parse_m3u8dl_line).collect();

    assert!(events.iter().any(|e| matches!(
        e,
        M3u8Event::Progress { track, progress }
            if track == "Vid" && (progress.percent - 45.2).abs() < 0.05 && progress.eta_seconds == Some(14)
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        M3u8Event::Progress { track, progress }
            if track == "Aud" && (progress.percent - 100.0).abs() < 0.01
    )));
    assert!(events.iter().any(|e| matches!(e, M3u8Event::Muxing(_))));
    assert!(events
        .iter()
        .any(|e| matches!(e, M3u8Event::DrmDetected(_))));
    assert!(events.iter().any(|e| matches!(e, M3u8Event::Done)));
}

#[test]
fn yt_dlp_probe_json_curates_qualities_fast_eligibility_and_drm() {
    let raw = include_str!("../../../tests/fixtures/sidecars/yt_dlp_probe.json");
    let info = parse_yt_dlp_probe_json(raw).expect("probe json must parse");
    assert!(!info.is_drm);
    assert_eq!(info.title, "HMDM Speed & Quality Test — حلقة تجربة");
    assert_eq!(info.duration_secs, Some(612.5));

    let f1080 = info
        .formats
        .iter()
        .find(|f| f.height == Some(1080) && f.container == "mp4")
        .expect("expected 1080p mp4 option");
    assert!(f1080.is_fast_direct_eligible);
    assert_eq!(f1080.yt_dlp_selector, "299+140/299+bestaudio/best");
    assert_eq!(f1080.filesize_bytes, Some(128_000_000 + 9_800_000));
    assert!(f1080.video_stream_url.is_some());
    assert!(f1080.audio_stream_url.is_some());

    let f720 = info
        .formats
        .iter()
        .find(|f| f.height == Some(720) && f.container == "mp4")
        .expect("expected 720p mp4 option");
    assert!(f720.is_fast_direct_eligible);

    let m4a = info
        .formats
        .iter()
        .find(|f| f.is_audio_only && f.container == "m4a")
        .expect("expected M4A audio option");
    assert!(m4a.is_fast_direct_eligible);
    assert!(m4a.video_stream_url.is_some());

    let drm_json = r#"{"title":"Protected","has_drm":true,"formats":[{"format_id":"1","ext":"mp4","has_drm":true}]}"#;
    let drm_info = parse_yt_dlp_probe_json(drm_json).expect("drm json must parse");
    assert!(drm_info.is_drm);
    assert!(drm_info.formats.is_empty());
}

/// Minimal Range-capable HTTP/1.1 server serving `payload` for any path.
async fn spawn_range_server(
    payload: Vec<u8>,
) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
    let payload_arc = std::sync::Arc::new(payload);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let srv_payload = std::sync::Arc::clone(&payload_arc);
    let srv = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let data = std::sync::Arc::clone(&srv_payload);
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                let req_str = String::from_utf8_lossy(&buf[..n]);
                let total = data.len();
                let range_line = req_str
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                    .and_then(|l| l.split_once(':'))
                    .map(|(_, v)| v.trim().to_string());
                let (s, e, is_partial) = if let Some(spec) =
                    range_line.as_deref().and_then(|r| r.strip_prefix("bytes="))
                {
                    let (a, b) = spec.split_once('-').unwrap();
                    let start: usize = a.parse().unwrap_or(0);
                    let end: usize = if b.is_empty() {
                        total - 1
                    } else {
                        b.parse::<usize>().unwrap_or(total - 1).min(total - 1)
                    };
                    (start, end, true)
                } else {
                    (0, total - 1, false)
                };
                let slice = &data[s..=e];
                let hdr = if is_partial {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{e}/{total}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        slice.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        slice.len()
                    )
                };
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(slice).await;
            });
        }
    });
    (addr, srv)
}

#[tokio::test]
async fn fast_video_single_stream_downloads_multi_segment_and_applies_motw() {
    let dir = tempdir().expect("tempdir");
    let payload: Vec<u8> = (0..(1024 * 1024 + 513))
        .map(|i| ((i * 29 + 7) & 0xff) as u8)
        .collect();
    let expected_sha = hex::encode(Sha256::digest(&payload));
    let (addr, srv) = spawn_range_server(payload).await;

    let save_path = dir.path().join("fast_stream.mp4");
    let (_tx, cancel_rx) = watch::channel(false);
    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel();

    let outcome = run_fast_video_download(
        FastVideoRequest {
            download_id: 77,
            page_url: Some("https://example.com/watch".to_string()),
            save_path: save_path.clone(),
            video_url: format!("http://{addr}/videoplayback.mp4"),
            audio_url: None,
            headers: BTreeMap::new(),
            ffmpeg_path: PathBuf::from(r"C:\nonexistent\ffmpeg.exe"),
            max_connections: 4,
            speed_limit_bps: None,
            allow_insecure_loopback: true,
        },
        cancel_rx,
        Some(prog_tx),
    )
    .await
    .expect("fast_video single stream must succeed");

    srv.abort();
    let written = std::fs::read(&outcome.final_path).expect("read output");
    assert_eq!(hex::encode(Sha256::digest(&written)), expected_sha);
    assert!(prog_rx.try_recv().is_ok());
}

#[tokio::test]
async fn fast_video_adaptive_pair_without_ffmpeg_fails_cleanly_and_removes_temps() {
    let dir = tempdir().expect("tempdir");
    let payload: Vec<u8> = (0..(600 * 1024)).map(|i| (i % 251) as u8).collect();
    let (addr, srv) = spawn_range_server(payload).await;

    let save_path = dir.path().join("adaptive.mp4");
    let (_tx, cancel_rx) = watch::channel(false);
    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel();

    let err = run_fast_video_download(
        FastVideoRequest {
            download_id: 78,
            page_url: None,
            save_path: save_path.clone(),
            video_url: format!("http://{addr}/video.mp4"),
            audio_url: Some(format!("http://{addr}/audio.m4a")),
            headers: BTreeMap::new(),
            ffmpeg_path: PathBuf::from(r"C:\nonexistent\ffmpeg.exe"),
            max_connections: 4,
            speed_limit_bps: None,
            allow_insecure_loopback: true,
        },
        cancel_rx,
        Some(prog_tx),
    )
    .await
    .expect_err("muxing without ffmpeg must fail");
    srv.abort();

    assert!(
        matches!(err, FastVideoError::MuxFailed(_)),
        "unexpected error: {err:?}"
    );
    // Combined progress covers both streams (video + audio totals).
    let mut max_total = 0u64;
    while let Ok(evt) = prog_rx.try_recv() {
        max_total = max_total.max(evt.total_bytes.unwrap_or(0));
    }
    assert_eq!(max_total, 2 * 600 * 1024);
    assert!(!save_path.exists());
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .expect("read_dir")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        leftovers.is_empty(),
        "temp stream files must be cleaned up: {leftovers:?}"
    );
}

#[test]
fn yt_dlp_strips_cookies_for_account_lock_sites_and_preserves_for_youtube() {
    let dir = tempdir().expect("tempdir");
    let cookies_path = dir.path().join("cookies.txt");
    std::fs::write(&cookies_path, "# Netscape HTTP Cookie File\n").expect("write cookies");
    let deno_path = PathBuf::from(r"C:\Tools\deno\deno.exe");
    let ffmpeg_path = PathBuf::from(r"C:\Tools\ffmpeg\bin\ffmpeg.exe");

    let mut headers = BTreeMap::new();
    headers.insert("Cookie".to_string(), "sessionid=super_secret".to_string());
    headers.insert("cookie".to_string(), "lower=secret2".to_string());
    headers.insert("Referer".to_string(), "https://example.com/".to_string());

    let locked_urls = [
        "https://instagram.com/reel/abc",
        "https://www.instagram.com/p/xyz",
        "https://facebook.com/watch?v=1",
        "https://m.facebook.com/reel/2",
        "https://fb.watch/abc/",
        "https://linkedin.com/posts/test",
        "https://threads.net/@user/post/1",
    ];

    for url in locked_urls {
        let spec = YtDlpJobSpec {
            url: url.to_string(),
            output_template: dir.path().join("%(title)s.%(ext)s"),
            format_preset: FormatPreset::Mp4720p,
            format_selector: None,
            deno_path: deno_path.clone(),
            ffmpeg_path: ffmpeg_path.clone(),
            cookies_path: Some(cookies_path.clone()),
            headers: headers.clone(),
            impersonate: None,
        };
        let dl_args = build_yt_dlp_args(&spec).expect("build_yt_dlp_args");
        assert!(
            !dl_args.iter().any(|a| a == "--cookies"),
            "download args MUST NOT emit --cookies for {url}: {dl_args:?}"
        );
        assert!(
            !dl_args
                .windows(2)
                .any(|w| w[0] == "--add-header" && w[1].to_ascii_lowercase().starts_with("cookie:")),
            "download args MUST strip Cookie header for {url}: {dl_args:?}"
        );
        assert!(
            dl_args
                .windows(2)
                .any(|w| w[0] == "--add-header" && w[1].starts_with("Referer:")),
            "non-cookie headers should be preserved for {url}"
        );

        let probe_args =
            build_yt_dlp_probe_args(url, &deno_path, Some(&cookies_path), &headers, None)
                .expect("build_yt_dlp_probe_args");
        assert!(
            !probe_args.iter().any(|a| a == "--cookies"),
            "probe args MUST NOT emit --cookies for {url}: {probe_args:?}"
        );
        assert!(
            !probe_args
                .windows(2)
                .any(|w| w[0] == "--add-header" && w[1].to_ascii_lowercase().starts_with("cookie:")),
            "probe args MUST strip Cookie header for {url}: {probe_args:?}"
        );
    }

    // YouTube MUST preserve --cookies and Cookie header
    let yt_url = "https://www.youtube.com/watch?v=abc123";
    let yt_spec = YtDlpJobSpec {
        url: yt_url.to_string(),
        output_template: dir.path().join("%(title)s.%(ext)s"),
        format_preset: FormatPreset::Mp4720p,
        format_selector: None,
        deno_path: deno_path.clone(),
        ffmpeg_path,
        cookies_path: Some(cookies_path.clone()),
        headers: headers.clone(),
        impersonate: None,
    };
    let yt_dl_args = build_yt_dlp_args(&yt_spec).expect("youtube dl args");
    assert!(yt_dl_args.iter().any(|a| a == "--cookies"));
    assert!(yt_dl_args
        .windows(2)
        .any(|w| w[0] == "--add-header" && w[1].to_ascii_lowercase().starts_with("cookie:")));

    let yt_probe_args =
        build_yt_dlp_probe_args(yt_url, &deno_path, Some(&cookies_path), &headers, None)
            .expect("youtube probe args");
    assert!(yt_probe_args.iter().any(|a| a == "--cookies"));
    assert!(yt_probe_args
        .windows(2)
        .any(|w| w[0] == "--add-header" && w[1].to_ascii_lowercase().starts_with("cookie:")));

    // M2: Strip Authorization, X-CSRFToken, and X-IG-* headers on lock sites while allowing Referer/UA/Accept-Language.
    let mut auth_headers = BTreeMap::new();
    auth_headers.insert("Authorization".to_string(), "Bearer secret".to_string());
    auth_headers.insert("X-CSRFToken".to_string(), "csrf123".to_string());
    auth_headers.insert("X-IG-App-ID".to_string(), "99999".to_string());
    auth_headers.insert(
        "Referer".to_string(),
        "https://www.instagram.com/".to_string(),
    );
    auth_headers.insert("Accept-Language".to_string(), "en-US".to_string());
    let ig_spec = YtDlpJobSpec {
        url: "https://www.instagram.com/reel/xyz/".to_string(),
        output_template: dir.path().join("ig.%(ext)s"),
        format_preset: FormatPreset::Mp4720p,
        format_selector: None,
        deno_path: deno_path.clone(),
        ffmpeg_path: dir.path().join("ffmpeg.exe"),
        cookies_path: Some(cookies_path.clone()),
        headers: auth_headers,
        impersonate: None,
    };
    let ig_args = build_yt_dlp_args(&ig_spec).expect("ig args");
    for forbidden in ["authorization:", "x-csrftoken:", "x-ig-app-id:"] {
        assert!(
            !ig_args
                .windows(2)
                .any(|w| w[0] == "--add-header" && w[1].to_ascii_lowercase().starts_with(forbidden)),
            "forbidden header {forbidden} leaked on lock site: {ig_args:?}"
        );
    }
    assert!(ig_args
        .windows(2)
        .any(|w| w[0] == "--add-header" && w[1].starts_with("Referer:")));
    assert!(ig_args
        .windows(2)
        .any(|w| w[0] == "--add-header" && w[1].starts_with("Accept-Language:")));

    // H2: sweep_stale_cookie_files cleans leftover .hmdm-cookies-*.txt while keeping normal files.
    let stale_cookie = dir.path().join(".hmdm-cookies-1234-999-0.txt");
    let keep_file = dir.path().join("keep.txt");
    std::fs::write(&stale_cookie, b"session=secret").unwrap();
    std::fs::write(&keep_file, b"ok").unwrap();
    let swept = core_engine::sidecars::yt_dlp::sweep_stale_cookie_files(dir.path());
    assert_eq!(swept, 1);
    assert!(!stale_cookie.exists());
    assert!(keep_file.exists());
}

#[test]
fn ffmpeg_tools_probe_parse_presets_args_and_progress_golden() {
    let ffprobe_raw = r#"{
        "streams": [
            { "codec_type": "video", "codec_name": "av1", "width": 1920, "height": 1080 },
            { "codec_type": "audio", "codec_name": "opus" }
        ],
        "format": { "duration": "125.500000" }
    }"#;
    let info = parse_ffprobe_json(ffprobe_raw).expect("parse_ffprobe_json");
    assert_eq!(
        info,
        MediaCodecInfo {
            video_codec: Some("av1".to_string()),
            audio_codec: Some("opus".to_string()),
            duration_secs: Some(125.5),
            width: Some(1920),
            height: Some(1080),
        }
    );

    let audio_only = r#"{
        "streams": [
            { "codec_type": "audio", "codec_name": "mp3", "duration": "42.25" }
        ],
        "format": {}
    }"#;
    let audio_info = parse_ffprobe_json(audio_only).expect("audio only probe");
    assert_eq!(audio_info.video_codec, None);
    assert_eq!(audio_info.audio_codec.as_deref(), Some("mp3"));
    assert_eq!(audio_info.duration_secs, Some(42.25));
    assert!(parse_ffprobe_json("").is_err());

    // ConvertPreset extensions & serde
    assert_eq!(ConvertPreset::Mp4H264Aac.output_extension(), "mp4");
    assert_eq!(ConvertPreset::MkvCopy.output_extension(), "mkv");
    assert_eq!(ConvertPreset::Mp3_192k.output_extension(), "mp3");
    assert_eq!(ConvertPreset::M4aAac.output_extension(), "m4a");
    assert_eq!(
        serde_json::to_string(&ConvertPreset::Mp4H264Aac).unwrap(),
        "\"mp4_h264_aac\""
    );
    assert_eq!(
        serde_json::to_string(&ConvertPreset::Mp3_192k).unwrap(),
        "\"mp3_192k\""
    );
    assert_eq!(
        serde_json::to_string(&CompressPreset::LightCrf23).unwrap(),
        "\"light_crf23\""
    );

    let input = Path::new(r"C:\Videos\source.webm");
    let out_mp4 = Path::new(r"C:\Videos\out.mp4");
    let mp4_args = build_convert_args(input, out_mp4, ConvertPreset::Mp4H264Aac);
    assert!(mp4_args
        .windows(2)
        .any(|w| w[0] == "-progress" && w[1] == "pipe:1"));
    assert!(mp4_args.iter().any(|a| a == "-nostats"));
    assert!(mp4_args.iter().any(|a| a == "-y"));
    assert!(mp4_args
        .windows(2)
        .any(|w| w[0] == "-c:v" && w[1] == "libx264"));
    assert!(mp4_args.windows(2).any(|w| w[0] == "-c:a" && w[1] == "aac"));
    assert!(mp4_args
        .windows(2)
        .any(|w| w[0] == "-movflags" && w[1] == "+faststart"));
    assert_eq!(
        mp4_args.last().map(String::as_str),
        Some(r"C:\Videos\out.mp4")
    );

    let mkv_args = build_convert_args(
        input,
        Path::new(r"C:\Videos\out.mkv"),
        ConvertPreset::MkvCopy,
    );
    assert!(mkv_args.windows(2).any(|w| w[0] == "-c" && w[1] == "copy"));

    let mp3_args = build_convert_args(
        input,
        Path::new(r"C:\Videos\out.mp3"),
        ConvertPreset::Mp3_192k,
    );
    assert!(mp3_args.iter().any(|a| a == "-vn"));
    assert!(mp3_args
        .windows(2)
        .any(|w| w[0] == "-b:a" && w[1] == "192k"));

    let m4a_args = build_convert_args(
        input,
        Path::new(r"C:\Videos\out.m4a"),
        ConvertPreset::M4aAac,
    );
    assert!(m4a_args.iter().any(|a| a == "-vn"));
    assert!(m4a_args.windows(2).any(|w| w[0] == "-c:a" && w[1] == "aac"));
    assert!(m4a_args
        .windows(2)
        .any(|w| w[0] == "-movflags" && w[1] == "+faststart"));

    // CompressPreset args
    let light = build_compress_args(input, out_mp4, CompressPreset::LightCrf23);
    assert!(light.windows(2).any(|w| w[0] == "-crf" && w[1] == "23"));
    assert!(light
        .windows(2)
        .any(|w| w[0] == "-movflags" && w[1] == "+faststart"));

    let balanced = build_compress_args(input, out_mp4, CompressPreset::BalancedCrf28);
    assert!(balanced.windows(2).any(|w| w[0] == "-crf" && w[1] == "28"));

    let wa = build_compress_args(input, out_mp4, CompressPreset::WhatsApp720pCrf30);
    assert!(wa.windows(2).any(|w| w[0] == "-crf" && w[1] == "30"));
    assert!(wa
        .windows(2)
        .any(|w| w[0] == "-vf" && w[1] == "scale=-2:'min(720,ih)'"));
    assert!(wa
        .windows(2)
        .any(|w| w[0] == "-movflags" && w[1] == "+faststart"));

    // Progress line parser
    assert_eq!(
        parse_ffmpeg_progress_line("out_time_us=50000000", Some(100.0)),
        Some(50.0)
    );
    assert_eq!(
        parse_ffmpeg_progress_line("out_time_ms=25000000", Some(100.0)),
        Some(25.0)
    );
    assert_eq!(
        parse_ffmpeg_progress_line("out_time_us=200000000", Some(100.0)),
        Some(100.0)
    );
    assert_eq!(
        parse_ffmpeg_progress_line("out_time_us=-500", Some(100.0)),
        Some(0.0)
    );
    assert_eq!(
        parse_ffmpeg_progress_line("out_time_us=50000000", None),
        None
    );
    assert_eq!(
        parse_ffmpeg_progress_line("progress=end", None),
        Some(100.0)
    );
    assert_eq!(
        parse_ffmpeg_progress_line("progress=continue", Some(100.0)),
        None
    );
    assert_eq!(parse_ffmpeg_progress_line("frame=120", Some(100.0)), None);
}

#[tokio::test]
async fn run_ffmpeg_tool_streams_progress_and_supports_cancellation() {
    let (_tx, rx) = watch::channel(false);
    let missing_err = run_ffmpeg_tool(
        Path::new(r"C:\nonexistent\ffmpeg.exe"),
        &[],
        Some(10.0),
        None,
        rx,
    )
    .await
    .expect_err("missing binary must fail");
    assert!(matches!(missing_err, SidecarError::MissingBinary(_)));

    // Use cmd.exe to emit ffmpeg -progress style lines and verify real isolated execution.
    let cmd_exe = Path::new(r"C:\Windows\System32\cmd.exe");
    let (prog_tx, mut prog_rx) = mpsc::unbounded_channel();
    let (_cancel_tx, cancel_rx) = watch::channel(false);
    let args = vec![
        "/C".to_string(),
        "echo out_time_us=5000000& echo progress=end".to_string(),
    ];
    run_ffmpeg_tool(cmd_exe, &args, Some(10.0), Some(prog_tx), cancel_rx)
        .await
        .expect("run_ffmpeg_tool mock execution");

    let mut samples = Vec::new();
    while let Ok(p) = prog_rx.try_recv() {
        samples.push(p);
    }
    assert!(
        samples.iter().any(|&p| (p - 50.0).abs() < 0.01),
        "expected ~50% progress sample, got: {samples:?}"
    );
    assert!(
        samples.iter().any(|&p| (p - 100.0).abs() < 0.01),
        "expected 100% progress sample, got: {samples:?}"
    );

    // Pre-cancelled run returns Cancelled immediately.
    let (cancel_tx2, cancel_rx2) = watch::channel(true);
    let _ = cancel_tx2;
    let err = run_ffmpeg_tool(
        cmd_exe,
        &["/C".to_string(), "echo hi".to_string()],
        None,
        None,
        cancel_rx2,
    )
    .await
    .expect_err("cancelled run must fail");
    assert!(matches!(err, SidecarError::Cancelled));
}
