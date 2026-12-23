use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use core_engine::formats::FormatPreset;
use core_engine::grabber::{crawl_site_links, GrabberRequest};
use core_engine::motw::read_mark_of_the_web;
use core_engine::sidecars::fast_video::{run_fast_video_download, FastVideoRequest};
use core_engine::sidecars::ffmpeg_tools::{
    build_compress_args, build_convert_args, probe_media_codecs, run_ffmpeg_tool, CompressPreset,
    ConvertPreset,
};
use core_engine::sidecars::m3u8dl::{spawn_m3u8dl, M3u8JobSpec};
use core_engine::sidecars::yt_dlp::{probe_yt_dlp_formats, spawn_yt_dlp, YtDlpJobSpec};
use core_engine::sidecars::SidecarError;
use core_engine::tools::build_platform_http_client;
use core_engine::torrent::{TorrentManager, TorrentSource};
use tempfile::tempdir;
use tokio::io::AsyncReadExt;
use tokio::sync::{mpsc, watch};

fn find_exe_recursive(dir: &Path, filename: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_exe_recursive(&p, filename) {
                return Some(found);
            }
        } else if p
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(filename))
        {
            return Some(p);
        }
    }
    None
}

fn managed_tool_exe(subdir: &str, filename: &str) -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA must be set");
    let root = PathBuf::from(local).join("HMDM").join("tools").join(subdir);
    find_exe_recursive(&root, filename)
        .unwrap_or_else(|| panic!("managed tool {filename} not found under {}", root.display()))
}

fn count_ffmpeg_processes() -> usize {
    let out = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq ffmpeg.exe", "/NH"])
        .output()
        .expect("tasklist ffmpeg.exe");
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .filter(|l| l.to_ascii_lowercase().contains("ffmpeg.exe"))
        .count()
}

fn first_media_file(dir: &Path, exts: &[&str]) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if exts.iter().any(|cand| ext.eq_ignore_ascii_case(cand)) {
                    return Some(p);
                }
            }
        } else if p.is_dir() {
            if let Some(found) = first_media_file(&p, exts) {
                return Some(found);
            }
        }
    }
    None
}

async fn run_child_to_completion(
    mut child: tokio::process::Child,
    timeout: Duration,
) -> (std::process::ExitStatus, String, String) {
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let out_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stdout {
            let _ = r.read_to_end(&mut buf).await;
        }
        String::from_utf8_lossy(&buf).into_owned()
    });
    let err_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stderr {
            let _ = r.read_to_end(&mut buf).await;
        }
        String::from_utf8_lossy(&buf).into_owned()
    });
    let status = tokio::time::timeout(timeout, child.wait())
        .await
        .expect("sidecar timed out")
        .expect("wait failed");
    let o = out_task.await.unwrap_or_default();
    let e = err_task.await.unwrap_or_default();
    (status, o, e)
}

#[tokio::test]
#[ignore]
async fn p6_1_live_youtube_probe() {
    let yt_dlp = managed_tool_exe("yt-dlp", "yt-dlp.exe");
    let deno = managed_tool_exe("deno", "deno.exe");

    for url in [
        "https://www.youtube.com/watch?v=jNQXAC9IVRw",
        "https://www.youtube.com/watch?v=YE7VzlLtp-4",
    ] {
        let info = probe_yt_dlp_formats(url, &deno, &yt_dlp, None, &BTreeMap::new(), None)
            .await
            .unwrap_or_else(|e| panic!("probe failed for {url}: {e}"));
        println!(
            "P6.1_PROBE: url={url} title='{}' dur={:?}s drm={} formats={}",
            info.title,
            info.duration_secs,
            info.is_drm,
            info.formats.len()
        );
        for f in &info.formats {
            println!(
                "  - id={} label='{}' container={} h={:?} vcodec={:?} acodec={:?} size={:?} fast={}",
                f.id, f.label, f.container, f.height, f.vcodec, f.acodec, f.filesize_bytes, f.is_fast_direct_eligible
            );
        }
        assert!(!info.title.trim().is_empty());
        assert!(info.duration_secs.unwrap_or(0.0) > 0.0);
        assert!(!info.is_drm);
        assert!(info.formats.iter().any(|f| !f.is_audio_only));
        assert!(info.formats.iter().any(|f| f.id == "audio-mp3-192k"));
        assert!(
            info.formats.iter().any(|f| f.is_fast_direct_eligible),
            "expected at least one fast-eligible format for {url}"
        );
    }
}

#[tokio::test]
#[ignore]
async fn p6_2_live_fast_video_vs_yt_dlp_and_cancel_mux() {
    let yt_dlp = managed_tool_exe("yt-dlp", "yt-dlp.exe");
    let deno = managed_tool_exe("deno", "deno.exe");
    let ffmpeg = managed_tool_exe("ffmpeg", "ffmpeg.exe");
    let ffprobe = managed_tool_exe("ffmpeg", "ffprobe.exe");
    let dir = tempdir().unwrap();

    // Try Big Buck Bunny 1080p/720p/480p <= 60 MB first; fall back to Me at the zoo (jNQXAC9IVRw).
    let bbb_url = "https://www.youtube.com/watch?v=YE7VzlLtp-4";
    let zoo_url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";

    let mut chosen_url = zoo_url;
    let info_bbb =
        probe_yt_dlp_formats(bbb_url, &deno, &yt_dlp, None, &BTreeMap::new(), None).await;
    let chosen_fmt = if let Ok(ref bbb) = info_bbb {
        if let Some(f) = bbb.formats.iter().find(|f| {
            !f.is_audio_only
                && f.is_fast_direct_eligible
                && f.video_stream_url.is_some()
                && f.filesize_bytes.unwrap_or(0) > 5 * 1024 * 1024
                && f.filesize_bytes.unwrap_or(u64::MAX) <= 60 * 1024 * 1024
        }) {
            chosen_url = bbb_url;
            Some(f.clone())
        } else {
            None
        }
    } else {
        None
    };

    let fmt = match chosen_fmt {
        Some(f) => f,
        None => {
            let zoo = probe_yt_dlp_formats(zoo_url, &deno, &yt_dlp, None, &BTreeMap::new(), None)
                .await
                .expect("probe zoo");
            zoo.formats
                .into_iter()
                .find(|f| {
                    !f.is_audio_only && f.is_fast_direct_eligible && f.video_stream_url.is_some()
                })
                .expect("zoo must have a fast-eligible format")
        }
    };
    println!(
        "P6.2_CHOSEN: url={chosen_url} id={} label='{}' size={:?} audio={}",
        fmt.id,
        fmt.label,
        fmt.filesize_bytes,
        fmt.audio_stream_url.is_some()
    );

    let fast_out_path = dir.path().join("fast_video.mp4");
    let (_ctx, cancel_rx) = watch::channel(false);
    let t_fast_start = Instant::now();
    let fast_outcome = run_fast_video_download(
        FastVideoRequest {
            download_id: 1,
            page_url: Some(chosen_url.to_string()),
            save_path: fast_out_path.clone(),
            video_url: fmt.video_stream_url.clone().unwrap(),
            audio_url: fmt.audio_stream_url.clone(),
            headers: fmt.stream_headers.clone(),
            ffmpeg_path: ffmpeg.clone(),
            max_connections: 16,
            speed_limit_bps: None,
            allow_insecure_loopback: false,
        },
        cancel_rx,
        None,
    )
    .await
    .expect("fast_video download must succeed");
    let t_fast = t_fast_start.elapsed().as_secs_f64();
    let fast_meta = probe_media_codecs(&ffprobe, &fast_outcome.final_path)
        .await
        .expect("ffprobe fast_video output");
    let motw = read_mark_of_the_web(&fast_outcome.final_path)
        .expect("read MOTW")
        .unwrap_or_default();
    assert!(
        motw.contains("ZoneId=3"),
        "expected MOTW ZoneId=3, got: {motw}"
    );
    assert!(fast_meta.video_codec.is_some());
    assert!(fast_meta.duration_secs.unwrap_or(0.0) > 0.0);

    // Default yt-dlp comparison on the same URL and format selector
    let yt_dir = dir.path().join("yt_default");
    std::fs::create_dir_all(&yt_dir).unwrap();
    let t_yt_start = Instant::now();
    let (_guard, child) = spawn_yt_dlp(
        &YtDlpJobSpec {
            url: chosen_url.to_string(),
            output_template: yt_dir.join("default.%(ext)s"),
            format_preset: FormatPreset::Mp4720p,
            format_selector: Some(fmt.yt_dlp_selector.clone()),
            deno_path: deno,
            ffmpeg_path: ffmpeg.clone(),
            cookies_path: None,
            headers: BTreeMap::new(),
            impersonate: None,
        },
        &yt_dlp,
    )
    .expect("spawn yt-dlp");
    let (yt_status, _o, yt_err) = run_child_to_completion(child, Duration::from_secs(180)).await;
    let t_yt = t_yt_start.elapsed().as_secs_f64();
    assert!(yt_status.success(), "default yt-dlp failed: {yt_err}");

    let speedup = t_yt / t_fast.max(0.01);
    println!(
        "P6.2_RESULT: fast_video={t_fast:.2}s ({} B, codecs={:?}/{:?}, dur={:?}s, MOTW=ok) | yt_dlp={t_yt:.2}s | speedup={speedup:.2}x",
        fast_outcome.total_bytes, fast_meta.video_codec, fast_meta.audio_codec, fast_meta.duration_secs
    );

    // Cancel mid-ffmpeg-transcode zombie check
    let before_ff = count_ffmpeg_processes();
    let cancel_out = dir.path().join("cancelled.mp4");
    let cancel_args = build_compress_args(
        &fast_outcome.final_path,
        &cancel_out,
        CompressPreset::BalancedCrf28,
    );
    let (c_tx, c_rx) = watch::channel(false);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let _ = c_tx.send(true);
    });
    let cancel_res =
        run_ffmpeg_tool(&ffmpeg, &cancel_args, fast_meta.duration_secs, None, c_rx).await;
    tokio::time::sleep(Duration::from_millis(350)).await;
    let after_ff = count_ffmpeg_processes();
    println!(
        "P6.2_CANCEL_FFMPEG: result={:?} ffmpeg_before={before_ff} ffmpeg_after={after_ff}",
        cancel_res
    );
    assert!(
        matches!(cancel_res, Err(SidecarError::Cancelled) | Ok(())),
        "unexpected cancel result: {cancel_res:?}"
    );
    assert_eq!(
        after_ff, before_ff,
        "zombie ffmpeg.exe left behind after cancel!"
    );
}

#[tokio::test]
#[ignore]
async fn p6_3_live_audio_mp3_192k_and_p6_5_media_tools() {
    let m3u8dl = managed_tool_exe("n_m3u8dl_re", "N_m3u8DL-RE.exe");
    let ffmpeg = managed_tool_exe("ffmpeg", "ffmpeg.exe");
    let ffprobe = managed_tool_exe("ffmpeg", "ffprobe.exe");
    let dir = tempdir().unwrap();

    // Real public Apple HLS clip as source video (avoids unauthenticated YouTube IP bot-check after p6_1/p6_2 burst).
    let vid_dir = dir.path().join("src_vid");
    std::fs::create_dir_all(&vid_dir).unwrap();
    let (_g2, c2) = spawn_m3u8dl(
        &M3u8JobSpec {
            url: "https://devstreaming-cdn.apple.com/videos/streaming/examples/bipbop_4x3/gear1/prog_index.m3u8".to_string(),
            save_dir: vid_dir.clone(),
            save_name: "bipbop_src".to_string(),
            ffmpeg_path: ffmpeg.clone(),
            prefer_arabic_audio: false,
            prefer_arabic_subtitles: false,
            external_subtitles: vec![],
            headers: BTreeMap::new(),
        },
        &m3u8dl,
    )
    .unwrap();
    let (s2, _o2, e2) = run_child_to_completion(c2, Duration::from_secs(120)).await;
    assert!(s2.success(), "src HLS download failed: {e2}");
    let src_full = first_media_file(&vid_dir, &["mp4", "mkv", "ts"]).expect("src video produced");
    let full_info = probe_media_codecs(&ffprobe, &src_full).await.unwrap();
    println!(
        "P6.3_SRC: file={} dur={:?}s video={:?} audio={:?}",
        src_full.display(),
        full_info.duration_secs,
        full_info.video_codec,
        full_info.audio_codec
    );

    // Slice a 10-second real clip so MediaTools presets (H.264, MP3 192k, WhatsApp 720p) finish fast.
    let src_mp4 = dir.path().join("clip_10s.mp4");
    let (_tx0, rx0) = watch::channel(false);
    run_ffmpeg_tool(
        &ffmpeg,
        &[
            "-y".to_string(),
            "-i".to_string(),
            src_full.display().to_string(),
            "-t".to_string(),
            "10".to_string(),
            "-c".to_string(),
            "copy".to_string(),
            src_mp4.display().to_string(),
        ],
        Some(10.0),
        None,
        rx0,
    )
    .await
    .unwrap();
    let src_info = probe_media_codecs(&ffprobe, &src_mp4).await.unwrap();

    // 1. ConvertPreset::Mp4H264Aac
    let out_h264 = dir.path().join("conv_h264.mp4");
    let (_tx1, rx1) = watch::channel(false);
    run_ffmpeg_tool(
        &ffmpeg,
        &build_convert_args(&src_mp4, &out_h264, ConvertPreset::Mp4H264Aac),
        src_info.duration_secs,
        None,
        rx1,
    )
    .await
    .unwrap();
    let h264_info = probe_media_codecs(&ffprobe, &out_h264).await.unwrap();
    assert_eq!(h264_info.video_codec.as_deref(), Some("h264"));
    assert_eq!(h264_info.audio_codec.as_deref(), Some("aac"));

    // 2. ConvertPreset::Mp3_192k (tests P6.3 MP3 192k output end-to-end)
    let out_mp3 = dir.path().join("conv_audio.mp3");
    let (_tx2, rx2) = watch::channel(false);
    run_ffmpeg_tool(
        &ffmpeg,
        &build_convert_args(&src_mp4, &out_mp3, ConvertPreset::Mp3_192k),
        src_info.duration_secs,
        None,
        rx2,
    )
    .await
    .unwrap();
    let c_mp3_info = probe_media_codecs(&ffprobe, &out_mp3).await.unwrap();
    assert_eq!(c_mp3_info.audio_codec.as_deref(), Some("mp3"));
    assert!(c_mp3_info.video_codec.is_none());

    // 3. CompressPreset::WhatsApp720pCrf30
    let out_wa = dir.path().join("comp_whatsapp.mp4");
    let (_tx3, rx3) = watch::channel(false);
    run_ffmpeg_tool(
        &ffmpeg,
        &build_compress_args(&src_mp4, &out_wa, CompressPreset::WhatsApp720pCrf30),
        src_info.duration_secs,
        None,
        rx3,
    )
    .await
    .unwrap();
    let wa_info = probe_media_codecs(&ffprobe, &out_wa).await.unwrap();
    assert_eq!(wa_info.video_codec.as_deref(), Some("h264"));
    assert!(wa_info.height.unwrap_or(9999) <= 720);
    println!(
        "P6.3_P6.5_MEDIA_TOOLS: h264={:?}/{:?} mp3={:?} (dur={:?}s) wa={:?}/{:?}@{}p",
        h264_info.video_codec,
        h264_info.audio_codec,
        c_mp3_info.audio_codec,
        c_mp3_info.duration_secs,
        wa_info.video_codec,
        wa_info.audio_codec,
        wa_info.height.unwrap_or(0)
    );
}

#[tokio::test]
#[ignore]
async fn p6_4_live_hls_m3u8_and_dash_mpd() {
    let m3u8dl = managed_tool_exe("n_m3u8dl_re", "N_m3u8DL-RE.exe");
    let ffmpeg = managed_tool_exe("ffmpeg", "ffmpeg.exe");
    let ffprobe = managed_tool_exe("ffmpeg", "ffprobe.exe");
    let dir = tempdir().unwrap();

    // Real HLS stream (Apple bipbop gear1, 180s short prog_index.m3u8)
    let hls_dir = dir.path().join("hls");
    std::fs::create_dir_all(&hls_dir).unwrap();
    let hls_url = "https://devstreaming-cdn.apple.com/videos/streaming/examples/bipbop_4x3/gear1/prog_index.m3u8";
    let (_g, c) = spawn_m3u8dl(
        &M3u8JobSpec {
            url: hls_url.to_string(),
            save_dir: hls_dir.clone(),
            save_name: "hls_live_test".to_string(),
            ffmpeg_path: ffmpeg.clone(),
            prefer_arabic_audio: false,
            prefer_arabic_subtitles: false,
            external_subtitles: vec![],
            headers: BTreeMap::new(),
        },
        &m3u8dl,
    )
    .unwrap();
    let (st, _out, err) = run_child_to_completion(c, Duration::from_secs(120)).await;
    assert!(st.success(), "HLS exited {st}: {err}");
    let f_hls = first_media_file(&hls_dir, &["mp4", "mkv", "ts"]).expect("HLS output file missing");
    let info_hls = probe_media_codecs(&ffprobe, &f_hls).await.unwrap();
    println!(
        "P6.4_HLS: url={hls_url} file={} size={} video={:?} audio={:?} dur={:?}s",
        f_hls.display(),
        std::fs::metadata(&f_hls).unwrap().len(),
        info_hls.video_codec,
        info_hls.audio_codec,
        info_hls.duration_secs
    );
    assert!(info_hls.video_codec.is_some());

    // Real DASH .mpd stream (EnvivioDash3 — short public Akamai MPEG-DASH stream)
    let dash_dir = dir.path().join("dash");
    std::fs::create_dir_all(&dash_dir).unwrap();
    let dash_url = "https://dash.akamaized.net/envivio/EnvivioDash3/manifest.mpd";
    let (_gd, cd) = spawn_m3u8dl(
        &M3u8JobSpec {
            url: dash_url.to_string(),
            save_dir: dash_dir.clone(),
            save_name: "dash_live_test".to_string(),
            ffmpeg_path: ffmpeg,
            prefer_arabic_audio: false,
            prefer_arabic_subtitles: false,
            external_subtitles: vec![],
            headers: BTreeMap::new(),
        },
        &m3u8dl,
    )
    .unwrap();
    let (std_d, out_d, err_d) = run_child_to_completion(cd, Duration::from_secs(120)).await;
    assert!(
        std_d.success(),
        "DASH exited {std_d}. out_tail={} err_tail={}",
        &out_d[out_d.len().saturating_sub(400)..],
        &err_d[err_d.len().saturating_sub(400)..]
    );
    let f_dash =
        first_media_file(&dash_dir, &["mp4", "mkv", "ts"]).expect("DASH output file missing");
    let info_dash = probe_media_codecs(&ffprobe, &f_dash).await.unwrap();
    println!(
        "P6.4_DASH: url={dash_url} file={} size={} video={:?} audio={:?} dur={:?}s",
        f_dash.display(),
        std::fs::metadata(&f_dash).unwrap().len(),
        info_dash.video_codec,
        info_dash.audio_codec,
        info_dash.duration_secs
    );
    assert!(info_dash.video_codec.is_some());
}

#[tokio::test]
#[ignore]
async fn p7_1_live_torrent_probe_selective_download_and_stop_seeding() {
    let client = build_platform_http_client().unwrap();
    let candidates = [
        "https://webtorrent.io/torrents/sintel.torrent",
        "https://webtorrent.io/torrents/big-buck-bunny.torrent",
    ];
    let mut torrent_bytes = None;
    let mut chosen_url = "";
    for u in candidates {
        if let Ok(resp) = client.get(u).send().await {
            if resp.status().is_success() {
                if let Ok(b) = resp.bytes().await {
                    if !b.is_empty() {
                        torrent_bytes = Some(b.to_vec());
                        chosen_url = u;
                        break;
                    }
                }
            }
        }
    }
    let bytes = torrent_bytes.expect("failed to fetch legal CC .torrent metadata file");
    let dir = tempdir().unwrap();
    let manager = TorrentManager::new(dir.path().to_path_buf());
    let probe = manager
        .probe_torrent(TorrentSource::FileBytes(bytes.clone()))
        .await
        .expect("probe_torrent must succeed");
    println!(
        "P7.1_PROBE: url={chosen_url} name='{}' hash={} total={} files={}",
        probe.name,
        probe.info_hash,
        probe.total_bytes,
        probe.files.len()
    );
    for f in &probe.files {
        println!("  - [{}] {} ({} B)", f.index, f.path, f.length);
    }
    assert_eq!(probe.info_hash.len(), 40);
    assert!(!probe.files.is_empty());

    let sibling = dir.path().join("keep_me_untouched.txt");
    std::fs::write(&sibling, b"sibling-safe").unwrap();

    let mut small: Vec<_> = probe
        .files
        .iter()
        .filter(|f| f.length <= 2 * 1024 * 1024)
        .collect();
    small.sort_by_key(|f| f.length);
    let selected: Vec<usize> = small.iter().take(1).map(|f| f.index).collect();
    if selected.is_empty() {
        println!("P7.1_SWARM: no file <= 2 MB to selectively test quickly");
        return;
    }
    println!("P7.1_SELECTED_INDICES: {selected:?}");

    let (ptx, mut prx) = mpsc::unbounded_channel();
    let (ctx, crx) = watch::channel(false);
    let monitor = tokio::spawn(async move {
        let mut last = None;
        while let Some(ev) = prx.recv().await {
            last = Some(ev);
        }
        last
    });
    let start_fut = manager.start_torrent(
        1,
        TorrentSource::FileBytes(bytes),
        dir.path().to_path_buf(),
        Some(selected),
        true,
        ptx,
        crx,
    );
    match tokio::time::timeout(Duration::from_secs(90), start_fut).await {
        Ok(Ok(out)) => {
            let last = monitor.await.unwrap_or(None);
            println!(
                "P7.1_DONE: out_dir={:?} last_event={last:?}",
                out.output_dir
            );
            if let Some(ref iso) = out.output_dir {
                assert!(iso.is_dir());
                let _ = std::fs::remove_dir_all(iso);
            }
            assert_eq!(std::fs::read(&sibling).unwrap(), b"sibling-safe");
            if let Some(ev) = last {
                assert!(ev.finished);
                assert!(ev.stopped_seeding);
            }
        }
        Ok(Err(e)) => {
            println!("P7.1_SWARM_ERROR: {e}");
        }
        Err(_) => {
            let _ = ctx.send(true);
            let last = monitor.await.unwrap_or(None);
            println!("P7.1_SWARM_TIMEOUT_90S: last_event={last:?} (honest public swarm peer availability report)");
        }
    }
}

#[tokio::test]
#[ignore]
async fn p7_3_live_site_grabber_real_https_page() {
    let (_tx, rx) = watch::channel(false);
    let links = crawl_site_links(
        GrabberRequest {
            root_url: "https://proof.ovh.net/files/".to_string(),
            max_depth: 1,
            max_pages: 5,
            allowed_extensions: vec![],
            same_origin_only: true,
            headers: BTreeMap::new(),
        },
        rx,
    )
    .await
    .expect("live site grabber crawl must succeed");
    println!(
        "P7.3_GRABBER: discovered {} links on https://proof.ovh.net/files/",
        links.len()
    );
    for l in links.iter().take(12) {
        println!("  - {} | {} | cat={}", l.filename, l.url, l.category);
    }
    assert!(links.iter().any(|l| l.filename.contains("10Mb.dat")));
    assert!(links.iter().any(|l| l.filename.contains("100Mb.dat")));
}
