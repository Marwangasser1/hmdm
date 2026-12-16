use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use tokio::process::Child;

use crate::formats::FormatPreset;
use crate::job_object::{spawn_isolated_tokio, JobObjectGuard};
use crate::security::build_sidecar_args;
use crate::sidecars::{strip_ansi_codes, validate_http_header, SidecarError, SidecarProgress};

pub const YT_DLP_PROGRESS_PREFIX: &str = "HMDM_PROGRESS:";
pub const YT_DLP_PROGRESS_TEMPLATE: &str = "download:HMDM_PROGRESS:%(progress)j";

const ONE_HOUR_SECS: i64 = 3_600;
const TWENTY_FOUR_HOURS_SECS: i64 = 86_400;

#[derive(Debug, Clone)]
pub struct YtDlpJobSpec {
    pub url: String,
    pub output_template: PathBuf,
    pub format_preset: FormatPreset,
    pub deno_path: PathBuf,
    pub ffmpeg_path: PathBuf,
    pub cookies_path: Option<PathBuf>,
    pub headers: BTreeMap<String, String>,
    pub impersonate: Option<String>,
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
        let path = dir.join(format!(".hmdm-cookies-{}-{nanos}.txt", std::process::id()));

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

        let mut file = File::create(&path)?;
        file.write_all(content.as_bytes())?;
        file.flush()?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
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

pub fn build_yt_dlp_args(spec: &YtDlpJobSpec) -> Result<Vec<String>, SidecarError> {
    let mut flags: Vec<String> = vec![
        "--no-playlist".to_string(),
        "--newline".to_string(),
        "--no-colors".to_string(),
        "--progress-template".to_string(),
        YT_DLP_PROGRESS_TEMPLATE.to_string(),
        "--js-runtimes".to_string(),
        format!("deno:{}", spec.deno_path.display()),
        "--ffmpeg-location".to_string(),
        spec.ffmpeg_path.display().to_string(),
    ];

    for arg in spec.format_preset.yt_dlp_args() {
        flags.push((*arg).to_string());
    }

    flags.push("-o".to_string());
    flags.push(spec.output_template.display().to_string());

    if let Some(cookies) = &spec.cookies_path {
        flags.push("--cookies".to_string());
        flags.push(cookies.display().to_string());
    }

    for (k, v) in &spec.headers {
        let (clean_k, clean_v) = validate_http_header(k, v)?;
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

    let flag_refs: Vec<&str> = flags.iter().map(String::as_str).collect();
    Ok(build_sidecar_args(&flag_refs, &spec.url)?)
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
    let args = build_yt_dlp_args(spec)?;
    Ok(spawn_isolated_tokio(yt_dlp_exe, &args, &[], None)?)
}
