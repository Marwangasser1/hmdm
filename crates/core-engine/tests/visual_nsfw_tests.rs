use std::io::Cursor;
use std::path::Path;

use core_engine::db::Database;
use core_engine::visual_nsfw::{
    evaluate_nsfw_logits, inspect_visual_nsfw_status, is_scannable_image_path,
    is_visual_nsfw_filter_enabled, preprocess_image_to_nchw, scan_image_file_if_ready,
    VisualScanOutcome, DEFAULT_NSFW_THRESHOLD, MAX_SCAN_IMAGE_BYTES, NSFW_MODEL_SHA256,
    NSFW_MODEL_URL, ONNX_RUNTIME_VERSION, ONNX_RUNTIME_ZIP_ENTRYPOINT, ONNX_RUNTIME_ZIP_SHA256,
    ONNX_RUNTIME_ZIP_URL, VISUAL_NSFW_SETTING_KEY,
};
use image::{ImageFormat, Rgb, RgbImage};
use tempfile::tempdir;

fn make_solid_png_bytes(width: u32, height: u32, r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut img = RgbImage::new(width, height);
    for px in img.pixels_mut() {
        *px = Rgb([r, g, b]);
    }
    let mut cursor = Cursor::new(Vec::new());
    img.write_to(&mut cursor, ImageFormat::Png)
        .expect("encode test PNG");
    cursor.into_inner()
}

#[test]
fn pinned_visual_nsfw_asset_metadata_constants_match_verified_hashes() {
    assert_eq!(ONNX_RUNTIME_VERSION, "1.32.0");
    assert_eq!(
        ONNX_RUNTIME_ZIP_URL,
        "https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/onnxruntime-win-x64-1.32.0.zip"
    );
    assert_eq!(
        ONNX_RUNTIME_ZIP_SHA256,
        "aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127"
    );
    assert_eq!(
        ONNX_RUNTIME_ZIP_ENTRYPOINT,
        "onnxruntime-win-x64-1.32.0/lib/onnxruntime.dll"
    );
    assert_eq!(
        NSFW_MODEL_URL,
        "https://huggingface.co/onnx-community/nsfw_image_detection-ONNX/resolve/main/onnx/model_quantized.onnx"
    );
    assert_eq!(
        NSFW_MODEL_SHA256,
        "d9afb1e057104e6cc8616d174f0f6a8b8b0389c839eea7d5efa4bdf1a77efd27"
    );
    assert_eq!(VISUAL_NSFW_SETTING_KEY, "visual_nsfw_filter_enabled");
    assert!((DEFAULT_NSFW_THRESHOLD - 0.92).abs() < 1e-6);
    assert_eq!(MAX_SCAN_IMAGE_BYTES, 25 * 1024 * 1024);
}

#[test]
fn visual_nsfw_setting_defaults_to_enabled_and_respects_explicit_false() {
    let dir = tempdir().expect("create tempdir");
    let db = Database::open(&dir.path().join("hmdm.db")).expect("open db");

    // Default when unset is ON (true)
    assert!(is_visual_nsfw_filter_enabled(&db));

    // Explicit false disables it
    db.set_setting_json(VISUAL_NSFW_SETTING_KEY, &serde_json::json!(false))
        .expect("set false");
    assert!(!is_visual_nsfw_filter_enabled(&db));

    // Explicit true re-enables it
    db.set_setting_json(VISUAL_NSFW_SETTING_KEY, &serde_json::json!(true))
        .expect("set true");
    assert!(is_visual_nsfw_filter_enabled(&db));
}

#[test]
fn is_scannable_image_path_matches_supported_raster_extensions_case_insensitively() {
    for ok in [
        "photo.jpg",
        "PHOTO.JPEG",
        "banner.png",
        "sticker.WebP",
        "anim.gif",
        "raw.BMP",
    ] {
        assert!(
            is_scannable_image_path(Path::new(ok)),
            "expected scannable image: {ok}"
        );
    }

    for skip in [
        "movie.mp4",
        "archive.zip",
        "vector.svg",
        "doc.pdf",
        "installer.exe",
        "no_extension",
    ] {
        assert!(
            !is_scannable_image_path(Path::new(skip)),
            "expected non-scannable path: {skip}"
        );
    }
}

#[test]
fn preprocess_image_to_nchw_outputs_normalized_1x3x224x224_tensor() {
    // Pure white (255, 255, 255) -> (1.0 - 0.5) / 0.5 = +1.0
    let white_png = make_solid_png_bytes(16, 16, 255, 255, 255);
    let white_tensor = preprocess_image_to_nchw(&white_png).expect("preprocess white PNG");
    assert_eq!(white_tensor.len(), 3 * 224 * 224);
    assert!(white_tensor.iter().all(|&v| (v - 1.0).abs() < 1e-4));

    // Pure black (0, 0, 0) -> (0.0 - 0.5) / 0.5 = -1.0
    let black_png = make_solid_png_bytes(8, 12, 0, 0, 0);
    let black_tensor = preprocess_image_to_nchw(&black_png).expect("preprocess black PNG");
    assert_eq!(black_tensor.len(), 3 * 224 * 224);
    assert!(black_tensor.iter().all(|&v| (v + 1.0).abs() < 1e-4));

    // Pure red (255, 0, 0) -> R=+1.0, G=-1.0, B=-1.0 in NCHW channel order
    let red_png = make_solid_png_bytes(32, 32, 255, 0, 0);
    let red_tensor = preprocess_image_to_nchw(&red_png).expect("preprocess red PNG");
    let plane = 224 * 224;
    assert!((red_tensor[0] - 1.0).abs() < 1e-4);
    assert!((red_tensor[plane - 1] - 1.0).abs() < 1e-4);
    assert!((red_tensor[plane] + 1.0).abs() < 1e-4);
    assert!((red_tensor[2 * plane] + 1.0).abs() < 1e-4);

    // Invalid image bytes return an error
    assert!(preprocess_image_to_nchw(b"not an image").is_err());
}

#[test]
fn evaluate_nsfw_logits_computes_stable_softmax_and_threshold() {
    // Strongly normal
    let (p_norm, blocked_norm) = evaluate_nsfw_logits(5.0, -5.0, DEFAULT_NSFW_THRESHOLD);
    assert!(p_norm < 0.001);
    assert!(!blocked_norm);

    // Strongly NSFW
    let (p_nsfw, blocked_nsfw) = evaluate_nsfw_logits(-4.0, 4.0, DEFAULT_NSFW_THRESHOLD);
    assert!(p_nsfw > 0.999);
    assert!(blocked_nsfw);

    // Numerically extreme logits must not overflow to NaN
    let (p_huge, blocked_huge) = evaluate_nsfw_logits(1000.0, 1005.0, DEFAULT_NSFW_THRESHOLD);
    assert!(p_huge.is_finite());
    assert!(p_huge > 0.99);
    assert!(blocked_huge);

    // Equal logits -> 0.5 < 0.92 -> not blocked
    let (p_eq, blocked_eq) = evaluate_nsfw_logits(1.5, 1.5, DEFAULT_NSFW_THRESHOLD);
    assert!((p_eq - 0.5).abs() < 1e-5);
    assert!(!blocked_eq);

    // Non-finite logits never falsely block
    let (p_nan, blocked_nan) = evaluate_nsfw_logits(f32::NAN, 10.0, DEFAULT_NSFW_THRESHOLD);
    assert_eq!(p_nan, 0.0);
    assert!(!blocked_nan);
}

#[test]
fn inspect_status_and_scan_gracefully_skip_when_assets_missing_or_not_image() {
    let dir = tempdir().expect("create tempdir");
    let tools_dir = dir.path().join("tools");

    let status_empty = inspect_visual_nsfw_status(&tools_dir);
    assert!(!status_empty.runtime_installed);
    assert!(!status_empty.model_installed);
    assert!(!status_empty.ready);
    assert!(status_empty.total_size_mb_hint >= 100);

    // Non-image skips immediately
    let txt_path = dir.path().join("notes.txt");
    std::fs::write(&txt_path, b"hello").expect("write txt");
    assert_eq!(
        scan_image_file_if_ready(&txt_path, &tools_dir),
        VisualScanOutcome::SkippedNotImage
    );

    // Image skips cleanly when model/runtime not installed
    let img_path = dir.path().join("sample.png");
    std::fs::write(&img_path, make_solid_png_bytes(16, 16, 128, 128, 128)).expect("write png");
    assert_eq!(
        scan_image_file_if_ready(&img_path, &tools_dir),
        VisualScanOutcome::SkippedModelNotInstalled
    );

    // Partial install (only runtime) is still not ready
    let vision_dir = tools_dir.join("nsfw_vision");
    std::fs::create_dir_all(&vision_dir).expect("mkdir nsfw_vision");
    std::fs::write(vision_dir.join("onnxruntime.dll"), b"stub").expect("write dll stub");
    let status_partial = inspect_visual_nsfw_status(&tools_dir);
    assert!(status_partial.runtime_installed);
    assert!(!status_partial.model_installed);
    assert!(!status_partial.ready);
}
