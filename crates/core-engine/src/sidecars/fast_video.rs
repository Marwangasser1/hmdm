use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use thiserror::Error;
use tokio::sync::{mpsc, watch};

use crate::db::{Database, DbError, DownloadSourceKind, NewDownload, SegmentInput};
use crate::http_engine::{
    part_path_for, resolve_unique_final_path, run_http_download, HttpDownloadRequest,
    HttpEngineConfig, HttpEngineError, HttpProgressEvent,
};
use crate::job_object::{spawn_isolated_tokio, JobError};
use crate::motw::apply_mark_of_the_web;
use crate::security::SecurityError;
use crate::tools::HttpClientOptions;

const FAST_VIDEO_CHUNK_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct FastVideoRequest {
    pub download_id: i64,
    pub page_url: Option<String>,
    pub save_path: PathBuf,
    pub video_url: String,
    pub audio_url: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub ffmpeg_path: PathBuf,
    pub max_connections: usize,
    pub speed_limit_bps: Option<u64>,
    pub allow_insecure_loopback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastVideoOutcome {
    pub final_path: PathBuf,
    pub total_bytes: u64,
}

#[derive(Debug, Error)]
pub enum FastVideoError {
    #[error("HTTP stream error: {0}")]
    Http(#[from] HttpEngineError),
    #[error("Database error: {0}")]
    Db(#[from] DbError),
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("Job Object error: {0}")]
    Job(#[from] JobError),
    #[error("Security error: {0}")]
    Security(#[from] SecurityError),
    #[error("Download paused")]
    Paused,
    #[error("FFmpeg mux failed: {0}")]
    MuxFailed(String),
}

struct TempPathsGuard(Vec<PathBuf>);

impl TempPathsGuard {
    fn push(&mut self, p: PathBuf) {
        self.0.push(p);
    }
}

impl Drop for TempPathsGuard {
    fn drop(&mut self) {
        for p in &self.0 {
            if let Ok(part) = part_path_for(p) {
                let _ = std::fs::remove_file(part);
            }
            let _ = std::fs::remove_file(p);
        }
    }
}

#[derive(Default)]
struct StreamState {
    downloaded: u64,
    total: Option<u64>,
    speed: f64,
    segments: Vec<SegmentInput>,
    segment_speeds: Vec<f64>,
}

#[derive(Default)]
struct CombinedProgress {
    video: StreamState,
    audio: StreamState,
}

impl CombinedProgress {
    fn to_event(&self, download_id: i64) -> HttpProgressEvent {
        let dl = self.video.downloaded.saturating_add(self.audio.downloaded);
        let total = match (self.video.total, self.audio.total) {
            (Some(v), Some(a)) => Some(v.saturating_add(a)),
            (Some(v), None) => Some(v),
            (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        let speed = self.video.speed + self.audio.speed;
        let eta = total.and_then(|t| {
            if speed > 1.0 && t > dl {
                Some(((t - dl) as f64 / speed).ceil() as u64)
            } else {
                None
            }
        });

        let mut segments = self.video.segments.clone();
        let base_idx = i64::try_from(segments.len()).unwrap_or(0);
        for (i, seg) in self.audio.segments.iter().enumerate() {
            let mut copy = seg.clone();
            copy.segment_index = base_idx + i as i64;
            segments.push(copy);
        }

        let mut segment_speeds = self.video.segment_speeds.clone();
        segment_speeds.extend_from_slice(&self.audio.segment_speeds);

        HttpProgressEvent {
            download_id,
            downloaded_bytes: dl,
            total_bytes: total,
            speed_bytes_per_sec: speed,
            eta_seconds: eta,
            segments,
            segment_speeds,
        }
    }
}

fn insert_substream_record(
    url: &str,
    save_path: &Path,
) -> Result<(Arc<Mutex<Database>>, i64), DbError> {
    let db = Database::open_in_memory()?;
    let dl_id = db.insert_download(&NewDownload {
        url: url.to_string(),
        final_url: None,
        page_url: None,
        source_kind: DownloadSourceKind::Direct,
        title: None,
        filename: save_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "stream.tmp".to_string()),
        save_path: save_path.display().to_string(),
        category_id: Some("video".to_string()),
        queue_id: None,
        priority: 0,
        total_bytes: None,
        expected_size_estimated: false,
        etag: None,
        last_modified: None,
        supports_range: true,
        format_preset: Some("mp4_720p".to_string()),
        format_selector: None,
        headers_json: None,
        ..Default::default()
    })?;
    Ok((Arc::new(Mutex::new(db)), dl_id))
}

struct SubstreamParams {
    url: String,
    page_url: Option<String>,
    save_path: PathBuf,
    headers: BTreeMap<String, String>,
    cfg: HttpEngineConfig,
    download_id: i64,
    is_audio: bool,
    combined: Arc<Mutex<CombinedProgress>>,
}

async fn download_substream(
    params: SubstreamParams,
    cancel_rx: watch::Receiver<bool>,
    progress_tx: Option<mpsc::UnboundedSender<HttpProgressEvent>>,
) -> Result<PathBuf, FastVideoError> {
    let (sub_db, sub_id) = insert_substream_record(&params.url, &params.save_path)?;
    let (sub_tx, mut sub_rx) = mpsc::unbounded_channel::<HttpProgressEvent>();

    let comb_clone = Arc::clone(&params.combined);
    let download_id = params.download_id;
    let is_audio = params.is_audio;
    let forwarder = tokio::spawn(async move {
        while let Some(evt) = sub_rx.recv().await {
            if let Ok(mut guard) = comb_clone.lock() {
                let target = if is_audio {
                    &mut guard.audio
                } else {
                    &mut guard.video
                };
                target.downloaded = evt.downloaded_bytes;
                target.total = evt.total_bytes;
                target.speed = evt.speed_bytes_per_sec;
                target.segments = evt.segments;
                target.segment_speeds = evt.segment_speeds;
                if let Some(ref outer_tx) = progress_tx {
                    let _ = outer_tx.send(guard.to_event(download_id));
                }
            }
        }
    });

    let outcome = run_http_download(
        sub_db,
        HttpDownloadRequest {
            download_id: sub_id,
            url: params.url,
            referrer_url: params.page_url,
            save_path: params.save_path,
            headers: params.headers,
        },
        params.cfg,
        cancel_rx,
        Some(sub_tx),
    )
    .await;
    let _ = forwarder.await;

    match outcome {
        Ok(res) => Ok(res.final_path),
        Err(HttpEngineError::Paused) => Err(FastVideoError::Paused),
        Err(err) => Err(FastVideoError::Http(err)),
    }
}

pub async fn run_fast_video_download(
    req: FastVideoRequest,
    cancel_rx: watch::Receiver<bool>,
    progress_tx: Option<mpsc::UnboundedSender<HttpProgressEvent>>,
) -> Result<FastVideoOutcome, FastVideoError> {
    run_fast_video_download_with_options(req, &HttpClientOptions::default(), cancel_rx, progress_tx)
        .await
}

pub async fn run_fast_video_download_with_options(
    req: FastVideoRequest,
    client_opts: &HttpClientOptions,
    mut cancel_rx: watch::Receiver<bool>,
    progress_tx: Option<mpsc::UnboundedSender<HttpProgressEvent>>,
) -> Result<FastVideoOutcome, FastVideoError> {
    let save_dir = req.save_path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(save_dir)?;

    let vid_temp = save_dir.join(format!(".hmdm-fv-{}-vid.tmp", req.download_id));
    let aud_temp = save_dir.join(format!(".hmdm-fv-{}-aud.tmp", req.download_id));

    let mut cleanup = TempPathsGuard(Vec::new());
    cleanup.push(vid_temp.clone());
    if req.audio_url.is_some() {
        cleanup.push(aud_temp.clone());
    }

    let vid_conns = req.max_connections.clamp(1, 32);
    let aud_conns = (vid_conns / 2).clamp(2, 8);

    // Split shared bandwidth limit proportionally when downloading video + audio simultaneously.
    let (vid_limit, aud_limit) = match (req.speed_limit_bps.filter(|&b| b > 0), &req.audio_url) {
        (Some(total_bps), Some(_)) => {
            let v_bps = (total_bps * 4 / 5).max(1);
            let a_bps = total_bps.saturating_sub(v_bps).max(1);
            (Some(v_bps), Some(a_bps))
        }
        (limit, _) => (limit, None),
    };

    let vid_cfg = HttpEngineConfig {
        segment_count: vid_conns,
        checkpoint_interval: Duration::from_millis(250),
        allow_insecure_loopback: req.allow_insecure_loopback,
        max_request_chunk_bytes: Some(FAST_VIDEO_CHUNK_BYTES),
        speed_limit_bps: vid_limit,
        proxy: client_opts.proxy.clone(),
        enable_http2: client_opts.enable_http2,
        ..Default::default()
    };

    let combined = Arc::new(Mutex::new(CombinedProgress::default()));

    let (vid_final_temp, aud_final_temp) = if let Some(aud_url) = req.audio_url.clone() {
        let aud_cfg = HttpEngineConfig {
            segment_count: aud_conns,
            checkpoint_interval: Duration::from_millis(250),
            allow_insecure_loopback: req.allow_insecure_loopback,
            max_request_chunk_bytes: Some(FAST_VIDEO_CHUNK_BYTES),
            speed_limit_bps: aud_limit,
            proxy: client_opts.proxy.clone(),
            enable_http2: client_opts.enable_http2,
            ..Default::default()
        };
        let vid_fut = download_substream(
            SubstreamParams {
                url: req.video_url.clone(),
                page_url: req.page_url.clone(),
                save_path: vid_temp,
                headers: req.headers.clone(),
                cfg: vid_cfg,
                download_id: req.download_id,
                is_audio: false,
                combined: Arc::clone(&combined),
            },
            cancel_rx.clone(),
            progress_tx.clone(),
        );
        let aud_fut = download_substream(
            SubstreamParams {
                url: aud_url,
                page_url: req.page_url.clone(),
                save_path: aud_temp,
                headers: req.headers.clone(),
                cfg: aud_cfg,
                download_id: req.download_id,
                is_audio: true,
                combined: Arc::clone(&combined),
            },
            cancel_rx.clone(),
            progress_tx.clone(),
        );
        let (v, a) = tokio::try_join!(vid_fut, aud_fut)?;
        (v, Some(a))
    } else {
        let v = download_substream(
            SubstreamParams {
                url: req.video_url.clone(),
                page_url: req.page_url.clone(),
                save_path: vid_temp,
                headers: req.headers.clone(),
                cfg: vid_cfg,
                download_id: req.download_id,
                is_audio: false,
                combined: Arc::clone(&combined),
            },
            cancel_rx.clone(),
            progress_tx.clone(),
        )
        .await?;
        (v, None)
    };

    cleanup.push(vid_final_temp.clone());
    if let Some(ref a_path) = aud_final_temp {
        cleanup.push(a_path.clone());
    }

    if *cancel_rx.borrow() {
        return Err(FastVideoError::Paused);
    }

    let final_path = resolve_unique_final_path(&req.save_path);

    if let Some(aud_path) = aud_final_temp {
        if !req.ffmpeg_path.is_file() {
            return Err(FastVideoError::MuxFailed(format!(
                "ffmpeg missing at {}",
                req.ffmpeg_path.display()
            )));
        }
        let mut args = vec![
            "-y".to_string(),
            "-i".to_string(),
            vid_final_temp.display().to_string(),
            "-i".to_string(),
            aud_path.display().to_string(),
            "-c".to_string(),
            "copy".to_string(),
        ];
        let ext_lower = final_path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        if matches!(ext_lower.as_deref(), Some("mp4" | "m4a")) {
            args.push("-movflags".to_string());
            args.push("+faststart".to_string());
        }
        args.push("--".to_string());
        args.push(final_path.display().to_string());

        let (job_guard, mut child) =
            spawn_isolated_tokio(&req.ffmpeg_path, &args, &[], Some(save_dir))?;

        let status = tokio::select! {
            biased;
            _ = async {
                while !*cancel_rx.borrow_and_update() {
                    if cancel_rx.changed().await.is_err() {
                        std::future::pending::<()>().await;
                    }
                }
            } => {
                drop(job_guard);
                let _ = child.wait().await;
                let _ = std::fs::remove_file(&final_path);
                return Err(FastVideoError::Paused);
            }
            res = child.wait() => res?,
        };
        drop(job_guard);

        if !status.success() || !final_path.is_file() {
            let _ = std::fs::remove_file(&final_path);
            return Err(FastVideoError::MuxFailed(format!(
                "ffmpeg exited with status {status}"
            )));
        }
    } else {
        std::fs::rename(&vid_final_temp, &final_path)?;
    }

    apply_mark_of_the_web(&final_path, &req.video_url, req.page_url.as_deref())?;
    let total_bytes = std::fs::metadata(&final_path)?.len();
    drop(cleanup);

    Ok(FastVideoOutcome {
        final_path,
        total_bytes,
    })
}
