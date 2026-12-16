use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use core_engine::formats::FormatPreset;
use core_engine::job_object::spawn_isolated_tokio;
use core_engine::sidecars::m3u8dl::{build_m3u8dl_args, parse_m3u8dl_line, M3u8Event, M3u8JobSpec};
use core_engine::sidecars::yt_dlp::{
    build_yt_dlp_args, decide_yt_dlp_update, parse_sha256sums_for_asset, parse_yt_dlp_line,
    NetscapeCookie, TempCookiesFile, UpdateDecision, YtDlpEvent, YtDlpJobSpec, YtDlpUpdateChannel,
};
use core_engine::sidecars::SidecarError;
use tempfile::tempdir;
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
            deno_path: PathBuf::from(r"C:\Tools\deno\deno.exe"),
            ffmpeg_path: PathBuf::from(r"C:\Tools\ffmpeg\bin\ffmpeg.exe"),
            cookies_path: Some(cookie_path.clone()),
            headers,
            impersonate: None,
        };

        let args = build_yt_dlp_args(&spec).expect("build_yt_dlp_args");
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
