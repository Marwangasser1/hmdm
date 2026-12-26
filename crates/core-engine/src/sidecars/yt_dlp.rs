use std::collections::{BTreeMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::process::Child;

use crate::formats::FormatPreset;
use crate::job_object::{spawn_isolated_tokio, JobObjectGuard};
use crate::proxy::{yt_dlp_proxy_args, ProxyConfig};
use crate::security::{build_sidecar_args, is_account_lock_site, validate_download_url};
use crate::sidecars::{strip_ansi_codes, validate_http_header, SidecarError, SidecarProgress};

pub const YT_DLP_PROGRESS_PREFIX: &str = "HMDM_PROGRESS:";
pub const YT_DLP_PROGRESS_TEMPLATE: &str = "download:HMDM_PROGRESS:%(progress)j";

const ONE_HOUR_SECS: i64 = 3_600;
const TWENTY_FOUR_HOURS_SECS: i64 = 86_400;
const PROBE_TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Debug, Clone)]
pub struct YtDlpJobSpec {
    pub url: String,
    pub output_template: PathBuf,
    pub format_preset: FormatPreset,
    pub format_selector: Option<String>,
    pub deno_path: PathBuf,
    pub ffmpeg_path: PathBuf,
    pub cookies_path: Option<PathBuf>,
    pub headers: BTreeMap<String, String>,
    pub impersonate: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProbedVideoFormat {
    pub id: String,
    pub label: String,
    pub container: String,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub filesize_bytes: Option<u64>,
    pub is_audio_only: bool,
    pub yt_dlp_selector: String,
    pub video_stream_url: Option<String>,
    pub audio_stream_url: Option<String>,
    pub stream_headers: BTreeMap<String, String>,
    pub is_fast_direct_eligible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProbedVideoInfo {
    pub title: String,
    pub duration_secs: Option<f64>,
    pub thumbnail_url: Option<String>,
    pub uploader: Option<String>,
    pub webpage_url: Option<String>,
    #[serde(default)]
    pub age_limit: Option<u32>,
    pub is_drm: bool,
    pub formats: Vec<ProbedVideoFormat>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum YtDlpEvent {
    Progress(SidecarProgress),
    PostProcessing(String),
    AgeGateDetected,
    DrmDetected(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetscapeCookie {
    pub domain: String,
    pub include_subdomains: bool,
    pub path: String,
    pub secure: bool,
    pub expires_at: u64,
    pub name: String,
    pub value: String,
}

/// Ephemeral Netscape cookies file written only for age-gated jobs and wiped on Drop.
pub struct TempCookiesFile {
    path: PathBuf,
}

fn sanitize_cookie_field(raw: &str) -> String {
    raw.chars()
        .filter(|&c| !matches!(c, '\r' | '\n' | '\t' | '\0'))
        .collect()
}

impl TempCookiesFile {
    pub fn create_in(dir: &Path, cookies: &[NetscapeCookie]) -> Result<Self, SidecarError> {
        std::fs::create_dir_all(dir)?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);

        let mut content = String::from("# Netscape HTTP Cookie File\n");
        for c in cookies {
            let domain = sanitize_cookie_field(&c.domain);
            let sub = if c.include_subdomains {
                "TRUE"
            } else {
                "FALSE"
            };
            let cookie_path = sanitize_cookie_field(&c.path);
            let secure = if c.secure { "TRUE" } else { "FALSE" };
            let name = sanitize_cookie_field(&c.name);
            let value = sanitize_cookie_field(&c.value);
            content.push_str(&format!(
                "{domain}\t{sub}\t{cookie_path}\t{secure}\t{}\t{name}\t{value}\n",
                c.expires_at
            ));
        }

        let mut file = None;
        let base_pid = std::process::id();
        let mut last_err = None;
        for attempt in 0..16u32 {
            let candidate = dir.join(format!(".hmdm-cookies-{base_pid}-{nanos}-{attempt}.txt"));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(f) => {
                    file = Some((candidate, f));
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    last_err = Some(e);
                }
                Err(e) => return Err(e.into()),
            }
        }
        let (path, mut file) = file.ok_or_else(|| {
            SidecarError::Io(last_err.unwrap_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "unable to allocate unique temp cookie file",
                )
            }))
        })?;
        file.write_all(content.as_bytes())?;
        file.flush()?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Removes any leftover `.hmdm-cookies-*.txt` files left behind by an abrupt crash.
pub fn sweep_stale_cookie_files(dir: &Path) -> usize {
    let mut removed = 0usize;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with(".hmdm-cookies-") && name.ends_with(".txt") {
            if let Ok(meta) = entry.metadata() {
                if let Ok(mut file) = OpenOptions::new().write(true).open(&path) {
                    let len = usize::try_from(meta.len()).unwrap_or(4096).min(1_048_576);
                    let zeros = vec![0u8; len];
                    let _ = file.write_all(&zeros);
                    let _ = file.flush();
                }
            }
            if std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

fn is_safe_lock_site_header(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "user-agent" | "referer" | "accept-language"
    )
}

impl Drop for TempCookiesFile {
    fn drop(&mut self) {
        if let Ok(meta) = std::fs::metadata(&self.path) {
            if let Ok(mut file) = OpenOptions::new().write(true).open(&self.path) {
                let len = usize::try_from(meta.len()).unwrap_or(4096).min(1_048_576);
                let zeros = vec![0u8; len];
                let _ = file.write_all(&zeros);
                let _ = file.flush();
            }
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn preset_merge_container(preset: FormatPreset) -> &'static str {
    match preset {
        FormatPreset::Mp4720p
        | FormatPreset::Mp41080p
        | FormatPreset::Mp4Best
        | FormatPreset::Mp4480p => "mp4",
        FormatPreset::MkvBest => "mkv",
        FormatPreset::WebmBest => "webm",
        FormatPreset::AudioMp3 => "mp3",
        FormatPreset::AudioM4a => "m4a",
        FormatPreset::AudioOpus => "opus",
    }
}

pub fn build_yt_dlp_args(spec: &YtDlpJobSpec) -> Result<Vec<String>, SidecarError> {
    build_yt_dlp_args_with_proxy(spec, None)
}

pub fn build_yt_dlp_args_with_proxy(
    spec: &YtDlpJobSpec,
    proxy: Option<&ProxyConfig>,
) -> Result<Vec<String>, SidecarError> {
    let mut flags: Vec<String> = vec![
        "--no-playlist".to_string(),
        "--newline".to_string(),
        "--no-colors".to_string(),
        "--concurrent-fragments".to_string(),
        "16".to_string(),
        "--http-chunk-size".to_string(),
        "10M".to_string(),
        "--buffer-size".to_string(),
        "64K".to_string(),
        "--retries".to_string(),
        "5".to_string(),
        "--fragment-retries".to_string(),
        "5".to_string(),
        "--progress-template".to_string(),
        YT_DLP_PROGRESS_TEMPLATE.to_string(),
        "--js-runtimes".to_string(),
        format!("deno:{}", spec.deno_path.display()),
        "--ffmpeg-location".to_string(),
        spec.ffmpeg_path.display().to_string(),
    ];

    if let Some(sel) = spec
        .format_selector
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        flags.push("-f".to_string());
        flags.push(sel.to_string());
        if !spec.format_preset.is_audio_only() {
            flags.push("--merge-output-format".to_string());
            flags.push(preset_merge_container(spec.format_preset).to_string());
        } else {
            for arg in spec.format_preset.yt_dlp_args() {
                flags.push((*arg).to_string());
            }
        }
    } else {
        for arg in spec.format_preset.yt_dlp_args() {
            flags.push((*arg).to_string());
        }
    }

    flags.push("-o".to_string());
    flags.push(spec.output_template.display().to_string());

    let strip_cookies = is_account_lock_site(&spec.url);
    if !strip_cookies {
        if let Some(cookies) = &spec.cookies_path {
            flags.push("--cookies".to_string());
            flags.push(cookies.display().to_string());
        }
    }

    for (k, v) in &spec.headers {
        let (clean_k, clean_v) = validate_http_header(k, v)?;
        if strip_cookies && !is_safe_lock_site_header(&clean_k) {
            continue;
        }
        flags.push("--add-header".to_string());
        flags.push(format!("{clean_k}:{clean_v}"));
    }

    if let Some(target) = &spec.impersonate {
        let clean_target = target.trim();
        if !clean_target.is_empty() && !clean_target.chars().any(char::is_control) {
            flags.push("--impersonate".to_string());
            flags.push(clean_target.to_string());
        }
    }

    if let Some(proxy_cfg) = proxy {
        flags.extend(yt_dlp_proxy_args(proxy_cfg)?);
    }

    let flag_refs: Vec<&str> = flags.iter().map(String::as_str).collect();
    Ok(build_sidecar_args(&flag_refs, &spec.url)?)
}

#[derive(Debug, Deserialize)]
struct RawProbeRoot {
    title: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
    uploader: Option<String>,
    webpage_url: Option<String>,
    #[serde(default)]
    age_limit: Option<serde_json::Value>,
    has_drm: Option<bool>,
    #[serde(default)]
    formats: Vec<RawProbeFormat>,
    #[serde(default)]
    entries: Vec<RawProbeRoot>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawProbeFormat {
    format_id: Option<String>,
    ext: Option<String>,
    protocol: Option<String>,
    url: Option<String>,
    height: Option<u32>,
    fps: Option<f64>,
    vcodec: Option<String>,
    acodec: Option<String>,
    abr: Option<f64>,
    tbr: Option<f64>,
    filesize: Option<u64>,
    filesize_approx: Option<u64>,
    has_drm: Option<bool>,
    format_note: Option<String>,
    #[serde(default)]
    http_headers: BTreeMap<String, String>,
}

fn is_codec_present(codec: Option<&str>) -> bool {
    matches!(codec.map(str::trim), Some(c) if !c.is_empty() && !c.eq_ignore_ascii_case("none"))
}

fn is_plain_direct_stream(fmt: &RawProbeFormat) -> bool {
    if fmt.has_drm == Some(true) {
        return false;
    }
    let Some(proto) = fmt.protocol.as_deref() else {
        return false;
    };
    if !matches!(proto.to_ascii_lowercase().as_str(), "https" | "http") {
        return false;
    }
    let Some(url) = fmt.url.as_deref() else {
        return false;
    };
    let Ok(parsed) = validate_download_url(url) else {
        return false;
    };
    let lower_path = parsed.path().to_ascii_lowercase();
    !lower_path.ends_with(".m3u8") && !lower_path.ends_with(".mpd")
}

fn format_size(fmt: &RawProbeFormat) -> Option<u64> {
    fmt.filesize.or(fmt.filesize_approx).filter(|&s| s > 0)
}

fn short_codec_name(codec: Option<&str>) -> Option<String> {
    let raw = codec?.trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("none") {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("avc1") || lower.contains("h264") {
        Some("H.264".to_string())
    } else if lower.starts_with("av01") {
        Some("AV1".to_string())
    } else if lower.starts_with("vp9") || lower.starts_with("vp09") {
        Some("VP9".to_string())
    } else if lower.starts_with("hev1") || lower.starts_with("hvc1") {
        Some("HEVC".to_string())
    } else if lower.starts_with("mp4a") {
        Some("AAC".to_string())
    } else if lower.contains("opus") {
        Some("Opus".to_string())
    } else {
        Some(raw.split('.').next().unwrap_or(raw).to_ascii_uppercase())
    }
}

fn merge_headers(
    a: &BTreeMap<String, String>,
    b: Option<&BTreeMap<String, String>>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (k, v) in a {
        if let Ok((ck, cv)) = validate_http_header(k, v) {
            out.insert(ck, cv);
        }
    }
    if let Some(other) = b {
        for (k, v) in other {
            if let Ok((ck, cv)) = validate_http_header(k, v) {
                out.entry(ck).or_insert(cv);
            }
        }
    }
    out
}

pub fn parse_yt_dlp_probe_json(raw: &str) -> Result<ProbedVideoInfo, SidecarError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SidecarError::ProbeFailed("Empty probe JSON".to_string()));
    }
    let root_parsed: RawProbeRoot = serde_json::from_str(trimmed)?;
    let root = if root_parsed.formats.is_empty() && !root_parsed.entries.is_empty() {
        root_parsed.entries.into_iter().next().unwrap()
    } else {
        root_parsed
    };

    let mut saw_drm = root.has_drm == Some(true);
    let mut clean_formats: Vec<RawProbeFormat> = Vec::new();
    for fmt in root.formats {
        let note_lower = fmt
            .format_note
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase();
        let proto_lower = fmt.protocol.as_deref().unwrap_or("").to_ascii_lowercase();
        if fmt.has_drm == Some(true) || note_lower.contains("drm") || proto_lower.contains("drm") {
            saw_drm = true;
            continue;
        }
        clean_formats.push(fmt);
    }

    let age_limit = root
        .age_limit
        .as_ref()
        .and_then(|x| x.as_u64())
        .map(|n| n as u32);
    let is_drm = saw_drm && clean_formats.is_empty();
    let title = root
        .title
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "video".to_string());

    if is_drm {
        return Ok(ProbedVideoInfo {
            title,
            duration_secs: root.duration,
            thumbnail_url: root.thumbnail,
            uploader: root.uploader,
            webpage_url: root.webpage_url,
            age_limit,
            is_drm: true,
            formats: Vec::new(),
        });
    }

    let audio_candidates: Vec<&RawProbeFormat> = clean_formats
        .iter()
        .filter(|f| is_codec_present(f.acodec.as_deref()) && !is_codec_present(f.vcodec.as_deref()))
        .collect();

    let pick_best_audio = |prefer_ext: &[&str]| -> Option<&RawProbeFormat> {
        audio_candidates
            .iter()
            .copied()
            .filter(|f| {
                let ext = f.ext.as_deref().unwrap_or("").to_ascii_lowercase();
                prefer_ext.iter().any(|p| ext == *p)
            })
            .max_by(|a, b| {
                let a_dir = is_plain_direct_stream(a);
                let b_dir = is_plain_direct_stream(b);
                a_dir
                    .cmp(&b_dir)
                    .then_with(|| {
                        a.abr
                            .or(a.tbr)
                            .unwrap_or(0.0)
                            .partial_cmp(&b.abr.or(b.tbr).unwrap_or(0.0))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .then_with(|| {
                        format_size(a)
                            .unwrap_or(0)
                            .cmp(&format_size(b).unwrap_or(0))
                    })
            })
    };

    let best_m4a = pick_best_audio(&["m4a", "mp4", "aac"]);
    let best_opus = pick_best_audio(&["webm", "opus"]);
    let best_any_audio = audio_candidates
        .iter()
        .copied()
        .max_by(|a, b| {
            is_plain_direct_stream(a)
                .cmp(&is_plain_direct_stream(b))
                .then_with(|| {
                    a.abr
                        .or(a.tbr)
                        .unwrap_or(0.0)
                        .partial_cmp(&b.abr.or(b.tbr).unwrap_or(0.0))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        })
        .or(best_m4a)
        .or(best_opus);

    let mut video_candidates: Vec<(u8, u32, bool, f64, bool, ProbedVideoFormat)> = Vec::new();
    let mut seen_video_keys: HashSet<(String, u32, bool)> = HashSet::new();

    let mut sorted_videos: Vec<&RawProbeFormat> = clean_formats
        .iter()
        .filter(|f| {
            f.height.is_some_and(|h| h >= 144)
                && is_codec_present(f.vcodec.as_deref())
                && matches!(
                    f.ext.as_deref().map(str::to_ascii_lowercase).as_deref(),
                    Some("mp4" | "webm" | "mkv")
                )
        })
        .collect();

    // Sort best candidates first before deduplication per (container, height, high_fps).
    sorted_videos.sort_by(|a, b| {
        let a_h = a.height.unwrap_or(0);
        let b_h = b.height.unwrap_or(0);
        let a_dir = is_plain_direct_stream(a);
        let b_dir = is_plain_direct_stream(b);
        let a_h264 = a
            .vcodec
            .as_deref()
            .is_some_and(|c| c.to_ascii_lowercase().starts_with("avc1"));
        let b_h264 = b
            .vcodec
            .as_deref()
            .is_some_and(|c| c.to_ascii_lowercase().starts_with("avc1"));
        b_h.cmp(&a_h)
            .then_with(|| b_dir.cmp(&a_dir))
            .then_with(|| b_h264.cmp(&a_h264))
            .then_with(|| {
                b.tbr
                    .unwrap_or(0.0)
                    .partial_cmp(&a.tbr.unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    for v in sorted_videos {
        let Some(vid_id) = v.format_id.as_deref().filter(|s| !s.is_empty()) else {
            continue;
        };
        let height = v.height.unwrap_or(0);
        let ext = v.ext.as_deref().unwrap_or("mp4").to_ascii_lowercase();
        let high_fps = v.fps.unwrap_or(30.0) >= 50.0;
        let key = (ext.clone(), height, high_fps);
        if !seen_video_keys.insert(key) {
            continue;
        }

        let has_embedded_audio = is_codec_present(v.acodec.as_deref());
        let paired_audio = if has_embedded_audio {
            None
        } else if ext == "webm" {
            best_opus.or(best_any_audio)
        } else {
            best_m4a.or(best_any_audio)
        };

        let container = if ext == "webm" {
            if paired_audio.is_some_and(|a| a.ext.as_deref() == Some("m4a")) {
                "mkv".to_string()
            } else {
                "webm".to_string()
            }
        } else {
            ext.clone()
        };

        let vid_direct = is_plain_direct_stream(v);
        let aud_direct = paired_audio.is_none_or(is_plain_direct_stream);
        let is_fast_direct_eligible = vid_direct
            && aud_direct
            && (has_embedded_audio || paired_audio.is_some())
            && v.url.is_some();

        let selector = match paired_audio.and_then(|a| a.format_id.as_deref()) {
            Some(aud_id) => format!("{vid_id}+{aud_id}/{vid_id}+bestaudio/best"),
            None => vid_id.to_string(),
        };

        let combined_size = match (format_size(v), paired_audio.and_then(format_size)) {
            (Some(vs), Some(asize)) => Some(vs.saturating_add(asize)),
            (Some(vs), None) => Some(vs),
            _ => None,
        };

        let fps_tag = if high_fps {
            format!(" {}fps", v.fps.unwrap_or(60.0).round() as u32)
        } else {
            String::new()
        };
        let v_short = short_codec_name(v.vcodec.as_deref());
        let label = match v_short {
            Some(vc) => format!(
                "{height}p{fps_tag} {} ({vc})",
                container.to_ascii_uppercase()
            ),
            None => format!("{height}p{fps_tag} {}", container.to_ascii_uppercase()),
        };

        let container_rank = match container.as_str() {
            "mp4" => 0u8,
            "webm" => 1u8,
            _ => 2u8,
        };
        let headers = merge_headers(&v.http_headers, paired_audio.map(|a| &a.http_headers));
        let item = ProbedVideoFormat {
            id: match paired_audio.and_then(|a| a.format_id.as_deref()) {
                Some(aud_id) => format!("{vid_id}+{aud_id}"),
                None => vid_id.to_string(),
            },
            label,
            container,
            height: Some(height),
            fps: v.fps,
            vcodec: v.vcodec.clone(),
            acodec: paired_audio
                .and_then(|a| a.acodec.clone())
                .or_else(|| v.acodec.clone()),
            filesize_bytes: combined_size,
            is_audio_only: false,
            yt_dlp_selector: selector,
            video_stream_url: if is_fast_direct_eligible {
                v.url.clone()
            } else {
                None
            },
            audio_stream_url: if is_fast_direct_eligible {
                paired_audio.and_then(|a| a.url.clone())
            } else {
                None
            },
            stream_headers: headers,
            is_fast_direct_eligible,
        };
        video_candidates.push((
            container_rank,
            height,
            high_fps,
            v.fps.unwrap_or(30.0),
            is_fast_direct_eligible,
            item,
        ));
    }

    video_candidates.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| b.4.cmp(&a.4))
    });

    let mut out_formats: Vec<ProbedVideoFormat> = video_candidates
        .into_iter()
        .map(|(_, _, _, _, _, item)| item)
        .take(10)
        .collect();

    if let Some(m4a) = best_m4a {
        if let Some(id) = m4a.format_id.as_deref() {
            let direct = is_plain_direct_stream(m4a);
            out_formats.push(ProbedVideoFormat {
                id: format!("audio-m4a-{id}"),
                label: "M4A — Audio Only (AAC)".to_string(),
                container: "m4a".to_string(),
                height: None,
                fps: None,
                vcodec: None,
                acodec: m4a.acodec.clone(),
                filesize_bytes: format_size(m4a),
                is_audio_only: true,
                yt_dlp_selector: format!("{id}/bestaudio[ext=m4a]/bestaudio"),
                video_stream_url: if direct { m4a.url.clone() } else { None },
                audio_stream_url: None,
                stream_headers: merge_headers(&m4a.http_headers, None),
                is_fast_direct_eligible: direct,
            });
        }
    }

    if let Some(opus) = best_opus {
        if let Some(id) = opus.format_id.as_deref() {
            out_formats.push(ProbedVideoFormat {
                id: format!("audio-opus-{id}"),
                label: "Opus — Audio Only (WebM)".to_string(),
                container: "opus".to_string(),
                height: None,
                fps: None,
                vcodec: None,
                acodec: opus.acodec.clone(),
                filesize_bytes: format_size(opus),
                is_audio_only: true,
                yt_dlp_selector: format!("{id}/bestaudio[ext=webm]/bestaudio"),
                video_stream_url: None,
                audio_stream_url: None,
                stream_headers: merge_headers(&opus.http_headers, None),
                is_fast_direct_eligible: false,
            });
        }
    }

    if best_any_audio.is_some() || !out_formats.is_empty() {
        out_formats.push(ProbedVideoFormat {
            id: "audio-mp3-192k".to_string(),
            label: "MP3 — Audio Only (192K)".to_string(),
            container: "mp3".to_string(),
            height: None,
            fps: None,
            vcodec: None,
            acodec: Some("mp3".to_string()),
            filesize_bytes: best_m4a.or(best_any_audio).and_then(format_size),
            is_audio_only: true,
            yt_dlp_selector: "bestaudio/best".to_string(),
            video_stream_url: None,
            audio_stream_url: None,
            stream_headers: BTreeMap::new(),
            is_fast_direct_eligible: false,
        });
    }

    Ok(ProbedVideoInfo {
        title,
        duration_secs: root.duration,
        thumbnail_url: root.thumbnail,
        uploader: root.uploader,
        webpage_url: root.webpage_url,
        age_limit,
        is_drm: false,
        formats: out_formats,
    })
}

pub fn build_yt_dlp_probe_args(
    url: &str,
    deno_path: &Path,
    cookies_path: Option<&Path>,
    headers: &BTreeMap<String, String>,
    impersonate: Option<&str>,
) -> Result<Vec<String>, SidecarError> {
    build_yt_dlp_probe_args_with_proxy(url, deno_path, cookies_path, headers, impersonate, None)
}

pub fn build_yt_dlp_probe_args_with_proxy(
    url: &str,
    deno_path: &Path,
    cookies_path: Option<&Path>,
    headers: &BTreeMap<String, String>,
    impersonate: Option<&str>,
    proxy: Option<&ProxyConfig>,
) -> Result<Vec<String>, SidecarError> {
    let mut flags = vec![
        "--no-playlist".to_string(),
        "--dump-single-json".to_string(),
        "--no-warnings".to_string(),
        "--no-colors".to_string(),
        "--js-runtimes".to_string(),
        format!("deno:{}", deno_path.display()),
    ];
    let strip_cookies = is_account_lock_site(url);
    if !strip_cookies {
        if let Some(cookies) = cookies_path {
            flags.push("--cookies".to_string());
            flags.push(cookies.display().to_string());
        }
    }
    for (k, v) in headers {
        let (clean_k, clean_v) = validate_http_header(k, v)?;
        if strip_cookies && !is_safe_lock_site_header(&clean_k) {
            continue;
        }
        flags.push("--add-header".to_string());
        flags.push(format!("{clean_k}:{clean_v}"));
    }
    if let Some(target) = impersonate {
        let clean_target = target.trim();
        if !clean_target.is_empty() && !clean_target.chars().any(char::is_control) {
            flags.push("--impersonate".to_string());
            flags.push(clean_target.to_string());
        }
    }

    if let Some(proxy_cfg) = proxy {
        flags.extend(yt_dlp_proxy_args(proxy_cfg)?);
    }

    let flag_refs: Vec<&str> = flags.iter().map(String::as_str).collect();
    Ok(build_sidecar_args(&flag_refs, url)?)
}

pub async fn probe_yt_dlp_formats(
    url: &str,
    deno_path: &Path,
    yt_dlp_exe: &Path,
    cookies_path: Option<&Path>,
    headers: &BTreeMap<String, String>,
    impersonate: Option<&str>,
) -> Result<ProbedVideoInfo, SidecarError> {
    probe_yt_dlp_formats_with_proxy(
        url,
        deno_path,
        yt_dlp_exe,
        cookies_path,
        headers,
        impersonate,
        None,
    )
    .await
}

pub async fn probe_yt_dlp_formats_with_proxy(
    url: &str,
    deno_path: &Path,
    yt_dlp_exe: &Path,
    cookies_path: Option<&Path>,
    headers: &BTreeMap<String, String>,
    impersonate: Option<&str>,
    proxy: Option<&ProxyConfig>,
) -> Result<ProbedVideoInfo, SidecarError> {
    if !yt_dlp_exe.is_file() {
        return Err(SidecarError::MissingBinary(
            yt_dlp_exe.display().to_string(),
        ));
    }
    if !deno_path.is_file() {
        return Err(SidecarError::MissingBinary(deno_path.display().to_string()));
    }

    let args = build_yt_dlp_probe_args_with_proxy(
        url,
        deno_path,
        cookies_path,
        headers,
        impersonate,
        proxy,
    )?;
    let (guard, mut child) = spawn_isolated_tokio(yt_dlp_exe, &args, &[], None)?;

    let mut stdout_reader = child.stdout.take();
    let mut stderr_reader = child.stderr.take();

    let out_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stdout_reader {
            let _ = r.read_to_end(&mut buf).await;
        }
        buf
    });
    let err_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stderr_reader {
            let _ = r.read_to_end(&mut buf).await;
        }
        buf
    });

    let wait_res = tokio::time::timeout(PROBE_TIMEOUT, child.wait()).await;
    let status = match wait_res {
        Ok(res) => res?,
        Err(_) => {
            drop(guard);
            let _ = child.wait().await;
            return Err(SidecarError::ProbeFailed(
                "Timed out while probing video formats".to_string(),
            ));
        }
    };
    drop(guard);

    let stdout_bytes = out_task.await.unwrap_or_default();
    let stderr_bytes = err_task.await.unwrap_or_default();

    if !status.success() {
        let err_str = String::from_utf8_lossy(&stderr_bytes);
        let lower = err_str.to_ascii_lowercase();
        if lower.contains("drm")
            || lower.contains("widevine")
            || lower.contains("playready")
            || lower.contains("fairplay")
        {
            return Ok(ProbedVideoInfo {
                title: "DRM Protected".to_string(),
                duration_secs: None,
                thumbnail_url: None,
                uploader: None,
                webpage_url: None,
                age_limit: None,
                is_drm: true,
                formats: Vec::new(),
            });
        }
        return Err(SidecarError::ProbeFailed(
            err_str.trim().chars().take(320).collect(),
        ));
    }

    let stdout_str = String::from_utf8_lossy(&stdout_bytes);
    parse_yt_dlp_probe_json(&stdout_str)
}

#[derive(Debug, Deserialize)]
struct YtDlpProgressJson {
    status: String,
    downloaded_bytes: Option<u64>,
    total_bytes: Option<u64>,
    total_bytes_estimate: Option<u64>,
    speed: Option<f64>,
    eta: Option<u64>,
}

pub fn parse_yt_dlp_line(raw_line: &str) -> Option<YtDlpEvent> {
    let clean = strip_ansi_codes(raw_line);
    let line = clean.trim();
    if line.is_empty() {
        return None;
    }

    if let Some(json_part) = line.strip_prefix(YT_DLP_PROGRESS_PREFIX) {
        let parsed: YtDlpProgressJson = serde_json::from_str(json_part).ok()?;
        let downloaded = parsed.downloaded_bytes.unwrap_or(0);
        let total = parsed.total_bytes.or(parsed.total_bytes_estimate);
        let percent = if parsed.status == "finished" {
            100.0
        } else if let Some(t) = total.filter(|&v| v > 0) {
            ((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        return Some(YtDlpEvent::Progress(SidecarProgress {
            percent,
            downloaded_bytes: downloaded,
            total_bytes: total,
            speed_bytes_per_sec: parsed.speed,
            eta_seconds: parsed.eta,
        }));
    }

    if line.starts_with("[Merger]")
        || line.starts_with("[ExtractAudio]")
        || line.starts_with("[VideoRemuxer]")
    {
        return Some(YtDlpEvent::PostProcessing(line.to_string()));
    }

    let lower = line.to_ascii_lowercase();
    if lower.contains("confirm your age")
        || lower.contains("sign in to confirm")
        || lower.contains("age-restricted")
    {
        return Some(YtDlpEvent::AgeGateDetected);
    }

    if lower.contains("drm protected")
        || lower.contains("widevine")
        || lower.contains("playready")
        || lower.contains("fairplay")
    {
        return Some(YtDlpEvent::DrmDetected(line.to_string()));
    }

    None
}

pub fn parse_sha256sums_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(file_token) = parts.next() else {
            continue;
        };
        let clean_name = file_token.trim_start_matches('*');
        if hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
            && clean_name == asset_name
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YtDlpUpdateChannel {
    Stable,
    Nightly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateDecision {
    UpToDate,
    CheckStable,
    TryStableThenNightly,
    FallbackToNightly,
}

pub fn decide_yt_dlp_update(
    last_checked_unix: i64,
    now_unix: i64,
    failed_recently: bool,
    current_channel: YtDlpUpdateChannel,
) -> UpdateDecision {
    let elapsed = now_unix.saturating_sub(last_checked_unix);
    if failed_recently {
        return match current_channel {
            YtDlpUpdateChannel::Stable => {
                if elapsed < ONE_HOUR_SECS {
                    UpdateDecision::FallbackToNightly
                } else {
                    UpdateDecision::TryStableThenNightly
                }
            }
            YtDlpUpdateChannel::Nightly => UpdateDecision::FallbackToNightly,
        };
    }

    if elapsed >= TWENTY_FOUR_HOURS_SECS {
        UpdateDecision::CheckStable
    } else {
        UpdateDecision::UpToDate
    }
}

pub fn spawn_yt_dlp(
    spec: &YtDlpJobSpec,
    yt_dlp_exe: &Path,
) -> Result<(JobObjectGuard, Child), SidecarError> {
    spawn_yt_dlp_with_proxy(spec, yt_dlp_exe, None)
}

pub fn spawn_yt_dlp_with_proxy(
    spec: &YtDlpJobSpec,
    yt_dlp_exe: &Path,
    proxy: Option<&ProxyConfig>,
) -> Result<(JobObjectGuard, Child), SidecarError> {
    if !yt_dlp_exe.is_file() {
        return Err(SidecarError::MissingBinary(
            yt_dlp_exe.display().to_string(),
        ));
    }
    if !spec.deno_path.is_file() {
        return Err(SidecarError::MissingBinary(
            spec.deno_path.display().to_string(),
        ));
    }
    if !spec.ffmpeg_path.is_file() {
        return Err(SidecarError::MissingBinary(
            spec.ffmpeg_path.display().to_string(),
        ));
    }
    let args = build_yt_dlp_args_with_proxy(spec, proxy)?;
    Ok(spawn_isolated_tokio(yt_dlp_exe, &args, &[], None)?)
}

/// Spawns ffmpeg inside a Windows Job Object (used for fast-video muxing).
pub fn spawn_ffmpeg_isolated(
    ffmpeg_exe: &Path,
    args: &[String],
    work_dir: Option<&Path>,
) -> Result<(JobObjectGuard, Child), SidecarError> {
    if !ffmpeg_exe.is_file() {
        return Err(SidecarError::MissingBinary(
            ffmpeg_exe.display().to_string(),
        ));
    }
    let _ = Stdio::null();
    Ok(spawn_isolated_tokio(ffmpeg_exe, args, &[], work_dir)?)
}
