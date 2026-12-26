//! Local offline Visual NSFW Image Filter powered by ONNX Runtime (`ort`) + quantized ViT model.
//!
//! 100% local CPU inference — zero images or telemetry ever leave the user's machine.
//! Enabled by default (`visual_nsfw_filter_enabled = true`) and toggleable in Settings.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use image::imageops::FilterType;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::db::Database;
use crate::tools::{
    build_platform_http_client, extract_zip_verified, verify_file_sha256, ToolError,
};

pub const VISUAL_NSFW_SETTING_KEY: &str = "visual_nsfw_filter_enabled";
pub const DEFAULT_NSFW_THRESHOLD: f32 = 0.92;
pub const MAX_SCAN_IMAGE_BYTES: u64 = 25 * 1024 * 1024;
pub const VISUAL_NSFW_TOTAL_SIZE_MB_HINT: u32 = 180;

pub const ONNX_RUNTIME_VERSION: &str = "1.32.0";
pub const ONNX_RUNTIME_ZIP_URL: &str =
    "https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/onnxruntime-win-x64-1.32.0.zip";
pub const ONNX_RUNTIME_ZIP_SHA256: &str =
    "aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127";
pub const ONNX_RUNTIME_ZIP_ENTRYPOINT: &str = "onnxruntime-win-x64-1.32.0/lib/onnxruntime.dll";

pub const NSFW_MODEL_URL: &str =
    "https://huggingface.co/onnx-community/nsfw_image_detection-ONNX/resolve/main/onnx/model_quantized.onnx";
pub const NSFW_MODEL_SHA256: &str =
    "d9afb1e057104e6cc8616d174f0f6a8b8b0389c839eea7d5efa4bdf1a77efd27";

const NSFW_VISION_SUBDIR: &str = "nsfw_vision";
const RUNTIME_DLL_FILENAME: &str = "onnxruntime.dll";
const MODEL_ONNX_FILENAME: &str = "model_quantized.onnx";
const MODEL_INPUT_SIZE: u32 = 224;

const MSG_VISUAL_NSFW_AR: &str =
    "تم حذف هذه الصورة تلقائيًا بواسطة مرشّح الأمان البصري المحلي في HMDM (محتوى +18 غير مسموح به).";
const MSG_VISUAL_NSFW_EN: &str =
    "This image was automatically removed by HMDM's local Visual Safety Filter (explicit 18+ content is not permitted).";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VisualNsfwStatus {
    pub runtime_installed: bool,
    pub model_installed: bool,
    pub ready: bool,
    pub runtime_path: String,
    pub model_path: String,
    pub total_size_mb_hint: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VisualScanOutcome {
    Clean {
        nsfw_probability: f32,
    },
    BlockedNsfw {
        nsfw_probability: f32,
        message_ar: String,
        message_en: String,
    },
    SkippedNotImage,
    SkippedModelNotInstalled,
    Error(String),
}

#[derive(Debug, Error)]
pub enum VisualNsfwError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Asset download or verification error: {0}")]
    Tool(#[from] ToolError),
    #[error("Image decode error: {0}")]
    ImageDecode(String),
    #[error("ONNX inference error: {0}")]
    Inference(String),
    #[error("Expected asset file missing after extraction: {0}")]
    MissingAsset(String),
}

struct TempPathGuard(Option<PathBuf>);

impl TempPathGuard {
    fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }

    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for TempPathGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(&path);
            } else if path.exists() {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn vision_dir(tools_base_dir: &Path) -> PathBuf {
    tools_base_dir.join(NSFW_VISION_SUBDIR)
}

fn runtime_dll_path(tools_base_dir: &Path) -> PathBuf {
    vision_dir(tools_base_dir).join(RUNTIME_DLL_FILENAME)
}

fn model_onnx_path(tools_base_dir: &Path) -> PathBuf {
    vision_dir(tools_base_dir).join(MODEL_ONNX_FILENAME)
}

/// Returns `true` by default when unset; `false` only when explicitly set to `false` in DB.
pub fn is_visual_nsfw_filter_enabled(db: &Database) -> bool {
    match db.get_setting_json(VISUAL_NSFW_SETTING_KEY) {
        Ok(Some(serde_json::Value::Bool(enabled))) => enabled,
        _ => true,
    }
}

/// Inspects installation status of the local ONNX Runtime DLL and quantized NSFW vision model.
pub fn inspect_visual_nsfw_status(tools_base_dir: &Path) -> VisualNsfwStatus {
    let runtime_path = runtime_dll_path(tools_base_dir);
    let model_path = model_onnx_path(tools_base_dir);
    let runtime_installed = runtime_path.is_file();
    let model_installed = model_path.is_file();
    VisualNsfwStatus {
        runtime_installed,
        model_installed,
        ready: runtime_installed && model_installed,
        runtime_path: runtime_path.display().to_string(),
        model_path: model_path.display().to_string(),
        total_size_mb_hint: VISUAL_NSFW_TOTAL_SIZE_MB_HINT,
    }
}

/// Checks whether a file path has a scannable raster image extension.
pub fn is_scannable_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp"
    )
}

/// Decodes raster image bytes, resizes to RGB8 `224x224` (`FilterType::Triangle`), and returns
/// an NCHW `[1, 3, 224, 224]` `f32` vector normalized with `(v / 255.0 - 0.5) / 0.5`.
pub fn preprocess_image_to_nchw(bytes: &[u8]) -> Result<Vec<f32>, VisualNsfwError> {
    let dyn_img =
        image::load_from_memory(bytes).map_err(|e| VisualNsfwError::ImageDecode(e.to_string()))?;
    let resized = dyn_img
        .resize_exact(MODEL_INPUT_SIZE, MODEL_INPUT_SIZE, FilterType::Triangle)
        .to_rgb8();

    let side = MODEL_INPUT_SIZE as usize;
    let plane = side * side;
    let mut nchw = vec![0.0_f32; 3 * plane];

    for (idx, pixel) in resized.pixels().enumerate() {
        let [r, g, b] = pixel.0;
        nchw[idx] = (f32::from(r) / 255.0 - 0.5) / 0.5;
        nchw[plane + idx] = (f32::from(g) / 255.0 - 0.5) / 0.5;
        nchw[2 * plane + idx] = (f32::from(b) / 255.0 - 0.5) / 0.5;
    }

    Ok(nchw)
}

/// Evaluates `[normal, nsfw]` logits using a numerically stable softmax and returns
/// `(nsfw_probability, nsfw_probability >= threshold)`.
pub fn evaluate_nsfw_logits(normal_logit: f32, nsfw_logit: f32, threshold: f32) -> (f32, bool) {
    if !normal_logit.is_finite() || !nsfw_logit.is_finite() || !threshold.is_finite() {
        return (0.0, false);
    }
    let max_val = normal_logit.max(nsfw_logit);
    let exp_normal = (normal_logit - max_val).exp();
    let exp_nsfw = (nsfw_logit - max_val).exp();
    let denom = exp_normal + exp_nsfw;
    if !denom.is_finite() || denom <= 0.0 {
        return (0.0, false);
    }
    let nsfw_prob = exp_nsfw / denom;
    (nsfw_prob, nsfw_prob >= threshold)
}

async fn download_https_to_temp(
    client: &reqwest::Client,
    url: &str,
    dest_tmp: &Path,
) -> Result<(), VisualNsfwError> {
    let parsed = reqwest::Url::parse(url)
        .map_err(|e| ToolError::InsecureUrl(format!("invalid URL '{url}': {e}")))?;
    if parsed.scheme() != "https" {
        return Err(ToolError::InsecureUrl(url.to_string()).into());
    }

    let mut resp = client
        .get(parsed)
        .send()
        .await
        .map_err(|e| ToolError::Http(format!("download failed for {url}: {e}")))?;
    if !resp.status().is_success() {
        return Err(ToolError::Http(format!("HTTP {} downloading {url}", resp.status())).into());
    }

    let mut out_file = File::create(dest_tmp)?;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| ToolError::Http(format!("stream failed for {url}: {e}")))?
    {
        out_file.write_all(&chunk)?;
    }
    out_file.flush()?;
    Ok(())
}

/// Downloads and SHA-256-verifies both ONNX Runtime (`v1.32.0`) and the quantized NSFW vision model
/// into `<tools_base_dir>/nsfw_vision/`.
pub async fn ensure_visual_nsfw_assets_installed(
    tools_base_dir: &Path,
) -> Result<VisualNsfwStatus, VisualNsfwError> {
    let dir = vision_dir(tools_base_dir);
    std::fs::create_dir_all(&dir)?;

    let runtime_dest = runtime_dll_path(tools_base_dir);
    let model_dest = model_onnx_path(tools_base_dir);
    let client = build_platform_http_client()?;

    if !runtime_dest.is_file() {
        let unique = format!("{}-{}", std::process::id(), now_nanos());
        let tmp_zip = dir.join(format!(".ort-{unique}.zip.tmp"));
        let staging_dir = dir.join(format!(".ort-staging-{unique}"));
        let _zip_guard = TempPathGuard::new(tmp_zip.clone());
        let _stage_guard = TempPathGuard::new(staging_dir.clone());

        download_https_to_temp(&client, ONNX_RUNTIME_ZIP_URL, &tmp_zip).await?;
        extract_zip_verified(&tmp_zip, ONNX_RUNTIME_ZIP_SHA256, &staging_dir)?;

        let extracted_dll = staging_dir.join(ONNX_RUNTIME_ZIP_ENTRYPOINT);
        if !extracted_dll.is_file() {
            return Err(VisualNsfwError::MissingAsset(
                ONNX_RUNTIME_ZIP_ENTRYPOINT.to_string(),
            ));
        }

        let tmp_dll = dir.join(format!(".onnxruntime-{unique}.dll.tmp"));
        let mut tmp_dll_guard = TempPathGuard::new(tmp_dll.clone());
        std::fs::copy(&extracted_dll, &tmp_dll)?;
        if runtime_dest.exists() {
            let _ = std::fs::remove_file(&runtime_dest);
        }
        std::fs::rename(&tmp_dll, &runtime_dest)?;
        tmp_dll_guard.disarm();
    }

    let model_valid =
        model_dest.is_file() && verify_file_sha256(&model_dest, NSFW_MODEL_SHA256).is_ok();
    if !model_valid {
        let unique = format!("{}-{}", std::process::id(), now_nanos());
        let tmp_model = dir.join(format!(".model-{unique}.onnx.tmp"));
        let mut model_guard = TempPathGuard::new(tmp_model.clone());

        download_https_to_temp(&client, NSFW_MODEL_URL, &tmp_model).await?;
        verify_file_sha256(&tmp_model, NSFW_MODEL_SHA256)?;

        if model_dest.exists() {
            let _ = std::fs::remove_file(&model_dest);
        }
        std::fs::rename(&tmp_model, &model_dest)?;
        model_guard.disarm();
    }

    Ok(inspect_visual_nsfw_status(tools_base_dir))
}

static ORT_ENV: OnceLock<ort::environment::Environment> = OnceLock::new();
static ORT_INIT_MUTEX: Mutex<()> = Mutex::new(());
static CACHED_SESSION: OnceLock<Mutex<Option<(PathBuf, ort::session::Session)>>> = OnceLock::new();

fn get_or_init_ort_env(
    runtime_path: &Path,
) -> Result<ort::environment::Environment, VisualNsfwError> {
    if let Some(env) = ORT_ENV.get() {
        return Ok(env.clone());
    }
    let _guard = ORT_INIT_MUTEX
        .lock()
        .map_err(|_| VisualNsfwError::Inference("ONNX Runtime init mutex poisoned".to_string()))?;
    if let Some(env) = ORT_ENV.get() {
        return Ok(env.clone());
    }
    let env = ort::init_from(runtime_path)
        .map_err(|e| VisualNsfwError::Inference(format!("failed to load ONNX Runtime DLL: {e}")))?
        .with_name("hmdm-visual-nsfw")
        .with_telemetry(false)
        .build()
        .map_err(|e| VisualNsfwError::Inference(format!("failed to init ONNX environment: {e}")))?;
    let _ = ORT_ENV.set(env.clone());
    Ok(env)
}

fn run_inference_logits(
    runtime_path: &Path,
    model_path: &Path,
    nchw: Vec<f32>,
) -> Result<(f32, f32), VisualNsfwError> {
    let env = get_or_init_ort_env(runtime_path)?;
    let session_mutex = CACHED_SESSION.get_or_init(|| Mutex::new(None));
    let mut slot = session_mutex
        .lock()
        .map_err(|_| VisualNsfwError::Inference("ONNX session mutex poisoned".to_string()))?;

    let needs_reload = slot
        .as_ref()
        .is_none_or(|(cached_path, _)| cached_path != model_path);
    if needs_reload {
        let session = ort::session::Session::builder(&env)
            .map_err(|e| VisualNsfwError::Inference(format!("Session::builder failed: {e}")))?
            .with_intra_threads(2)
            .map_err(|e| VisualNsfwError::Inference(format!("with_intra_threads failed: {e}")))?
            .commit_from_file(model_path)
            .map_err(|e| VisualNsfwError::Inference(format!("failed to load ONNX model: {e}")))?;
        *slot = Some((model_path.to_path_buf(), session));
    }

    let (_, session) = slot
        .as_mut()
        .ok_or_else(|| VisualNsfwError::Inference("ONNX session unavailable".to_string()))?;

    let input_name = session
        .inputs()
        .iter()
        .find(|i| i.name() == "pixel_values")
        .or_else(|| session.inputs().first())
        .map(|i| i.name().to_string())
        .ok_or_else(|| VisualNsfwError::Inference("ONNX model has no inputs".to_string()))?;

    let tensor = ort::value::Tensor::from_array((
        [
            1usize,
            3usize,
            MODEL_INPUT_SIZE as usize,
            MODEL_INPUT_SIZE as usize,
        ],
        nchw,
    ))
    .map_err(|e| VisualNsfwError::Inference(format!("failed to create input tensor: {e}")))?;

    let outputs = session
        .run(ort::inputs![input_name.as_str() => tensor])
        .map_err(|e| VisualNsfwError::Inference(format!("ONNX inference failed: {e}")))?;

    if outputs.len() == 0 {
        return Err(VisualNsfwError::Inference(
            "ONNX model returned zero outputs".to_string(),
        ));
    }
    let (_shape, logits) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| VisualNsfwError::Inference(format!("failed to extract output logits: {e}")))?;

    if logits.len() < 2 {
        return Err(VisualNsfwError::Inference(format!(
            "expected at least 2 output logits, got {}",
            logits.len()
        )));
    }

    Ok((logits[0], logits[1]))
}

/// Scans a completed raster image file locally if the ONNX Runtime and vision model are installed.
/// Never throws panics; returns structured [`VisualScanOutcome`] for caller enforcement.
pub fn scan_image_file_if_ready(path: &Path, tools_base_dir: &Path) -> VisualScanOutcome {
    if !is_scannable_image_path(path) {
        return VisualScanOutcome::SkippedNotImage;
    }

    let status = inspect_visual_nsfw_status(tools_base_dir);
    if !status.ready {
        return VisualScanOutcome::SkippedModelNotInstalled;
    }

    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(err) => return VisualScanOutcome::Error(format!("cannot stat image: {err}")),
    };
    if meta.len() > MAX_SCAN_IMAGE_BYTES {
        return VisualScanOutcome::Error(format!(
            "image exceeds scan limit ({} > {} bytes)",
            meta.len(),
            MAX_SCAN_IMAGE_BYTES
        ));
    }

    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(err) => return VisualScanOutcome::Error(format!("cannot read image: {err}")),
    };

    let nchw = match preprocess_image_to_nchw(&bytes) {
        Ok(v) => v,
        Err(err) => return VisualScanOutcome::Error(err.to_string()),
    };

    match run_inference_logits(
        Path::new(&status.runtime_path),
        Path::new(&status.model_path),
        nchw,
    ) {
        Ok((normal_logit, nsfw_logit)) => {
            let (nsfw_probability, blocked) =
                evaluate_nsfw_logits(normal_logit, nsfw_logit, DEFAULT_NSFW_THRESHOLD);
            if blocked {
                VisualScanOutcome::BlockedNsfw {
                    nsfw_probability,
                    message_ar: MSG_VISUAL_NSFW_AR.to_string(),
                    message_en: MSG_VISUAL_NSFW_EN.to_string(),
                }
            } else {
                VisualScanOutcome::Clean { nsfw_probability }
            }
        }
        Err(err) => VisualScanOutcome::Error(err.to_string()),
    }
}
