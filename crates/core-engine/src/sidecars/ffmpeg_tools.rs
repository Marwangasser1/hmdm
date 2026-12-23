use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::sync::{mpsc, watch};

use crate::job_object::spawn_isolated_tokio;
use crate::sidecars::SidecarError;

const FFPROBE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaCodecInfo {
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub duration_secs: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConvertPreset {
    Mp4H264Aac,
    MkvCopy,
    Mp3_192k,
    M4aAac,
}

impl ConvertPreset {
    pub fn output_extension(self) -> &'static str {
        match self {
            Self::Mp4H264Aac => "mp4",
            Self::MkvCopy => "mkv",
            Self::Mp3_192k => "mp3",
            Self::M4aAac => "m4a",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompressPreset {
    LightCrf23,
    BalancedCrf28,
    WhatsApp720pCrf30,
}

#[derive(Debug, Deserialize)]
struct RawFfprobeOutput {
    #[serde(default)]
    streams: Vec<RawFfprobeStream>,
    format: Option<RawFfprobeFormat>,
}

#[derive(Debug, Deserialize)]
struct RawFfprobeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    duration: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct RawFfprobeFormat {
    duration: Option<serde_json::Value>,
}

fn parse_duration_value(val: Option<&serde_json::Value>) -> Option<f64> {
    let parsed = match val? {
        serde_json::Value::Number(n) => n.as_f64()?,
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    if parsed.is_finite() && parsed >= 0.0 {
        Some(parsed)
    } else {
        None
    }
}

pub fn parse_ffprobe_json(raw: &str) -> Result<MediaCodecInfo, SidecarError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SidecarError::ProbeFailed("Empty ffprobe JSON".to_string()));
    }
    let parsed: RawFfprobeOutput = serde_json::from_str(trimmed)?;

    let mut video_codec: Option<String> = None;
    let mut audio_codec: Option<String> = None;
    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut stream_duration: Option<f64> = None;

    for stream in &parsed.streams {
        let kind = stream.codec_type.as_deref().unwrap_or("");
        if stream_duration.is_none() {
            stream_duration = parse_duration_value(stream.duration.as_ref());
        }
        if kind.eq_ignore_ascii_case("video") && video_codec.is_none() {
            video_codec = stream
                .codec_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            width = stream.width;
            height = stream.height;
        } else if kind.eq_ignore_ascii_case("audio") && audio_codec.is_none() {
            audio_codec = stream
                .codec_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
        }
    }

    let duration_secs = parsed
        .format
        .as_ref()
        .and_then(|f| parse_duration_value(f.duration.as_ref()))
        .or(stream_duration);

    Ok(MediaCodecInfo {
        video_codec,
        audio_codec,
        duration_secs,
        width,
        height,
    })
}

pub async fn probe_media_codecs(
    ffprobe_exe: &Path,
    input: &Path,
) -> Result<MediaCodecInfo, SidecarError> {
    if !ffprobe_exe.is_file() {
        return Err(SidecarError::MissingBinary(
            ffprobe_exe.display().to_string(),
        ));
    }
    if !input.is_file() {
        return Err(SidecarError::ProbeFailed(format!(
            "Input media file not found: {}",
            input.display()
        )));
    }

    let args = vec![
        "-v".to_string(),
        "quiet".to_string(),
        "-print_format".to_string(),
        "json".to_string(),
        "-show_format".to_string(),
        "-show_streams".to_string(),
        "-i".to_string(),
        input.display().to_string(),
    ];

    let (guard, mut child) = spawn_isolated_tokio(ffprobe_exe, &args, &[], None)?;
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

    let status = match tokio::time::timeout(FFPROBE_TIMEOUT, child.wait()).await {
        Ok(res) => res?,
        Err(_) => {
            drop(guard);
            let _ = child.wait().await;
            return Err(SidecarError::ProbeFailed(
                "Timed out while probing media codecs with ffprobe".to_string(),
            ));
        }
    };
    drop(guard);

    let stdout_bytes = out_task.await.unwrap_or_default();
    let stderr_bytes = err_task.await.unwrap_or_default();
    if !status.success() {
        let err_msg = String::from_utf8_lossy(&stderr_bytes);
        return Err(SidecarError::ProbeFailed(
            err_msg.trim().chars().take(320).collect(),
        ));
    }

    let stdout_str = String::from_utf8_lossy(&stdout_bytes);
    parse_ffprobe_json(&stdout_str)
}

pub fn build_convert_args(input: &Path, output: &Path, preset: ConvertPreset) -> Vec<String> {
    let mut args = vec![
        "-y".to_string(),
        "-progress".to_string(),
        "pipe:1".to_string(),
        "-nostats".to_string(),
        "-i".to_string(),
        input.display().to_string(),
    ];

    match preset {
        ConvertPreset::Mp4H264Aac => {
            args.extend([
                "-c:v".to_string(),
                "libx264".to_string(),
                "-preset".to_string(),
                "medium".to_string(),
                "-crf".to_string(),
                "22".to_string(),
                "-pix_fmt".to_string(),
                "yuv420p".to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "192k".to_string(),
                "-movflags".to_string(),
                "+faststart".to_string(),
            ]);
        }
        ConvertPreset::MkvCopy => {
            args.extend(["-c".to_string(), "copy".to_string()]);
        }
        ConvertPreset::Mp3_192k => {
            args.extend([
                "-vn".to_string(),
                "-c:a".to_string(),
                "libmp3lame".to_string(),
                "-b:a".to_string(),
                "192k".to_string(),
            ]);
        }
        ConvertPreset::M4aAac => {
            args.extend([
                "-vn".to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "192k".to_string(),
                "-movflags".to_string(),
                "+faststart".to_string(),
            ]);
        }
    }

    args.push(output.display().to_string());
    args
}

pub fn build_compress_args(input: &Path, output: &Path, preset: CompressPreset) -> Vec<String> {
    let mut args = vec![
        "-y".to_string(),
        "-progress".to_string(),
        "pipe:1".to_string(),
        "-nostats".to_string(),
        "-i".to_string(),
        input.display().to_string(),
    ];

    match preset {
        CompressPreset::LightCrf23 => {
            args.extend([
                "-c:v".to_string(),
                "libx264".to_string(),
                "-preset".to_string(),
                "medium".to_string(),
                "-crf".to_string(),
                "23".to_string(),
                "-pix_fmt".to_string(),
                "yuv420p".to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "128k".to_string(),
                "-movflags".to_string(),
                "+faststart".to_string(),
            ]);
        }
        CompressPreset::BalancedCrf28 => {
            args.extend([
                "-c:v".to_string(),
                "libx264".to_string(),
                "-preset".to_string(),
                "medium".to_string(),
                "-crf".to_string(),
                "28".to_string(),
                "-pix_fmt".to_string(),
                "yuv420p".to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "128k".to_string(),
                "-movflags".to_string(),
                "+faststart".to_string(),
            ]);
        }
        CompressPreset::WhatsApp720pCrf30 => {
            args.extend([
                "-vf".to_string(),
                "scale=-2:'min(720,ih)'".to_string(),
                "-c:v".to_string(),
                "libx264".to_string(),
                "-preset".to_string(),
                "medium".to_string(),
                "-crf".to_string(),
                "30".to_string(),
                "-pix_fmt".to_string(),
                "yuv420p".to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "96k".to_string(),
                "-movflags".to_string(),
                "+faststart".to_string(),
            ]);
        }
    }

    args.push(output.display().to_string());
    args
}

pub fn parse_ffmpeg_progress_line(line: &str, total_duration_secs: Option<f64>) -> Option<f64> {
    let trimmed = line.trim();
    if trimmed == "progress=end" {
        return Some(100.0);
    }

    let raw_us = trimmed
        .strip_prefix("out_time_us=")
        .or_else(|| trimmed.strip_prefix("out_time_ms="))?;
    let total = total_duration_secs.filter(|&d| d.is_finite() && d > 0.0)?;
    let us: i64 = raw_us.trim().parse().ok()?;
    let secs = if us <= 0 {
        0.0
    } else {
        us as f64 / 1_000_000.0
    };
    Some(((secs / total) * 100.0).clamp(0.0, 100.0))
}

async fn wait_for_cancel(cancel_rx: &mut watch::Receiver<bool>) {
    while !*cancel_rx.borrow_and_update() {
        if cancel_rx.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

pub async fn run_ffmpeg_tool(
    ffmpeg_exe: &Path,
    args: &[String],
    total_duration_secs: Option<f64>,
    progress_tx: Option<mpsc::UnboundedSender<f64>>,
    mut cancel_rx: watch::Receiver<bool>,
) -> Result<(), SidecarError> {
    if !ffmpeg_exe.is_file() {
        return Err(SidecarError::MissingBinary(
            ffmpeg_exe.display().to_string(),
        ));
    }
    if *cancel_rx.borrow() {
        return Err(SidecarError::Cancelled);
    }

    let (guard, mut child) = spawn_isolated_tokio(ffmpeg_exe, args, &[], None)?;
    let stdout = child.stdout.take();
    let mut stderr = child.stderr.take();

    let out_task = tokio::spawn(async move {
        if let Some(out) = stdout {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(pct) = parse_ffmpeg_progress_line(&line, total_duration_secs) {
                    if let Some(ref tx) = progress_tx {
                        let _ = tx.send(pct);
                    }
                }
            }
        }
    });

    let err_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stderr {
            let _ = r.read_to_end(&mut buf).await;
        }
        buf
    });

    let status = tokio::select! {
        biased;
        _ = wait_for_cancel(&mut cancel_rx) => {
            drop(guard);
            let _ = child.wait().await;
            let _ = out_task.await;
            let _ = err_task.await;
            return Err(SidecarError::Cancelled);
        }
        res = child.wait() => res?,
    };
    drop(guard);

    let _ = out_task.await;
    let stderr_bytes = err_task.await.unwrap_or_default();

    if !status.success() {
        let err_str = String::from_utf8_lossy(&stderr_bytes);
        let summary: String = err_str.trim().chars().take(320).collect();
        let detail = if summary.is_empty() {
            format!("ffmpeg exited with status {status}")
        } else {
            summary
        };
        return Err(SidecarError::ProcessFailed(detail));
    }

    Ok(())
}
