use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tokio::process::Child;

use crate::job_object::{spawn_isolated_tokio, JobObjectGuard};
use crate::proxy::{n_m3u8dl_proxy_args, ProxyConfig};
use crate::sanitize::sanitize_filename;
use crate::security::build_sidecar_args;
use crate::sidecars::{strip_ansi_codes, validate_http_header, SidecarError, SidecarProgress};

#[derive(Debug, Clone)]
pub struct M3u8JobSpec {
    pub url: String,
    pub save_dir: PathBuf,
    pub save_name: String,
    pub ffmpeg_path: PathBuf,
    pub prefer_arabic_audio: bool,
    pub prefer_arabic_subtitles: bool,
    pub external_subtitles: Vec<PathBuf>,
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum M3u8Event {
    Progress {
        track: String,
        progress: SidecarProgress,
    },
    Muxing(String),
    DrmDetected(String),
    Done,
}

pub fn build_m3u8dl_args(spec: &M3u8JobSpec) -> Result<Vec<String>, SidecarError> {
    build_m3u8dl_args_with_proxy(spec, None)
}

pub fn build_m3u8dl_args_with_proxy(
    spec: &M3u8JobSpec,
    proxy: Option<&ProxyConfig>,
) -> Result<Vec<String>, SidecarError> {
    let clean_name = sanitize_filename(&spec.save_name);
    let mut flags: Vec<String> = vec![
        "--save-dir".to_string(),
        spec.save_dir.display().to_string(),
        "--save-name".to_string(),
        clean_name,
        "--ffmpeg-binary-path".to_string(),
        spec.ffmpeg_path.display().to_string(),
        "--thread-count".to_string(),
        "16".to_string(),
        "--auto-select".to_string(),
        "true".to_string(),
        "-M".to_string(),
        "format=mp4".to_string(),
        "--no-ansi-color".to_string(),
    ];

    if spec.prefer_arabic_audio {
        flags.push("--select-audio".to_string());
        flags.push("lang=ar|ara|arabic:for=best".to_string());
    }
    if spec.prefer_arabic_subtitles {
        flags.push("--select-subtitle".to_string());
        flags.push("lang=ar|ara|arabic:for=all".to_string());
    }

    for sub in &spec.external_subtitles {
        flags.push("--mux-import".to_string());
        flags.push(format!("path={}:lang=ar", sub.display()));
    }

    for (k, v) in &spec.headers {
        let (clean_k, clean_v) = validate_http_header(k, v)?;
        flags.push("-H".to_string());
        flags.push(format!("{clean_k}: {clean_v}"));
    }

    if let Some(proxy_cfg) = proxy {
        flags.extend(n_m3u8dl_proxy_args(proxy_cfg)?);
    }

    let flag_refs: Vec<&str> = flags.iter().map(String::as_str).collect();
    Ok(build_sidecar_args(&flag_refs, &spec.url)?)
}

const SIZE_UNITS: &[(&str, f64)] = &[
    ("GB", 1024.0 * 1024.0 * 1024.0),
    ("MB", 1024.0 * 1024.0),
    ("KB", 1024.0),
    ("B", 1.0),
];

const SPEED_UNITS: &[(&str, f64)] = &[
    ("GBPS", 1024.0 * 1024.0 * 1024.0),
    ("MBPS", 1024.0 * 1024.0),
    ("KBPS", 1024.0),
    ("BPS", 1.0),
];

fn parse_scaled_value(upper: &str, units: &[(&str, f64)]) -> Option<f64> {
    for &(suffix, mult) in units {
        if let Some(num_str) = upper.strip_suffix(suffix) {
            let val: f64 = num_str.trim().parse().ok()?;
            return Some((val * mult).max(0.0));
        }
    }
    None
}

fn parse_size_token(token: &str) -> Option<u64> {
    let upper = token.trim().to_ascii_uppercase();
    parse_scaled_value(&upper, SIZE_UNITS).map(|v| v as u64)
}

fn parse_speed_token(token: &str) -> Option<f64> {
    let upper = token.trim().trim_end_matches("/s").to_ascii_uppercase();
    parse_scaled_value(&upper, SPEED_UNITS)
}

fn parse_eta_hms(token: &str) -> Option<u64> {
    let mut parts = token.trim().split(':');
    let h: u64 = parts.next()?.parse().ok()?;
    let m: u64 = parts.next()?.parse().ok()?;
    let s: u64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(h * 3600 + m * 60 + s)
}

pub fn parse_m3u8dl_line(raw_line: &str) -> Option<M3u8Event> {
    let clean = strip_ansi_codes(raw_line);
    let line = clean.trim();
    if line.is_empty() {
        return None;
    }

    let lower = line.to_ascii_lowercase();
    if lower.contains("widevine")
        || lower.contains("playready")
        || lower.contains("fairplay")
        || lower.contains("cenc")
        || lower.contains("drm")
    {
        return Some(M3u8Event::DrmDetected(line.to_string()));
    }

    if lower.contains("muxing") {
        return Some(M3u8Event::Muxing(line.to_string()));
    }

    if line == "INFO : Done" || line.ends_with(": Done") {
        return Some(M3u8Event::Done);
    }

    let track = ["Vid", "Aud", "Sub"]
        .into_iter()
        .find(|prefix| line.starts_with(prefix))?;

    let mut percent: Option<f64> = None;
    let mut downloaded_bytes: u64 = 0;
    let mut total_bytes: Option<u64> = None;
    let mut speed_bytes_per_sec: Option<f64> = None;
    let mut eta_seconds: Option<u64> = None;

    for tok in line.split_whitespace() {
        if let Some(pct_str) = tok.strip_suffix('%') {
            if let Ok(p) = pct_str.parse::<f64>() {
                percent = Some(p.clamp(0.0, 100.0));
                continue;
            }
        }
        if let Some((dl_part, total_part)) = tok.split_once('/') {
            if let (Some(dl), Some(tot)) = (parse_size_token(dl_part), parse_size_token(total_part))
            {
                downloaded_bytes = dl;
                total_bytes = Some(tot);
                continue;
            }
        }
        if let Some(spd) = parse_speed_token(tok) {
            speed_bytes_per_sec = Some(spd);
            continue;
        }
        if let Some(eta) = parse_eta_hms(tok) {
            eta_seconds = Some(eta);
        }
    }

    let pct = percent?;
    Some(M3u8Event::Progress {
        track: track.to_string(),
        progress: SidecarProgress {
            percent: pct,
            downloaded_bytes,
            total_bytes,
            speed_bytes_per_sec,
            eta_seconds,
        },
    })
}

pub fn spawn_m3u8dl(
    spec: &M3u8JobSpec,
    exe_path: &Path,
) -> Result<(JobObjectGuard, Child), SidecarError> {
    spawn_m3u8dl_with_proxy(spec, exe_path, None)
}

pub fn spawn_m3u8dl_with_proxy(
    spec: &M3u8JobSpec,
    exe_path: &Path,
    proxy: Option<&ProxyConfig>,
) -> Result<(JobObjectGuard, Child), SidecarError> {
    if !exe_path.is_file() {
        return Err(SidecarError::MissingBinary(exe_path.display().to_string()));
    }
    if !spec.ffmpeg_path.is_file() {
        return Err(SidecarError::MissingBinary(
            spec.ffmpeg_path.display().to_string(),
        ));
    }
    let args = build_m3u8dl_args_with_proxy(spec, proxy)?;
    Ok(spawn_isolated_tokio(
        exe_path,
        &args,
        &[],
        Some(&spec.save_dir),
    )?)
}
