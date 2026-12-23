use std::path::Path;
use std::time::Duration;

use core_engine::defender::{
    build_mpcmdrun_scan_args, classify_mpcmdrun_exit, find_mpcmdrun_in_roots,
    scan_file_with_defender, scan_file_with_executable, AvScanOutcome,
};
use serde_json::json;
use tempfile::tempdir;

#[test]
fn av_scan_outcome_serializes_with_snake_case_status_tag() {
    assert_eq!(
        serde_json::to_value(&AvScanOutcome::Clean).unwrap(),
        json!({ "status": "clean" })
    );
    assert_eq!(
        serde_json::to_value(&AvScanOutcome::ThreatDetected {
            detail: "Trojan:Win32/Eicar".to_string()
        })
        .unwrap(),
        json!({ "status": "threat_detected", "detail": "Trojan:Win32/Eicar" })
    );
    assert_eq!(
        serde_json::to_value(&AvScanOutcome::Skipped {
            reason: "missing".to_string()
        })
        .unwrap(),
        json!({ "status": "skipped", "reason": "missing" })
    );
    assert_eq!(
        serde_json::to_value(&AvScanOutcome::Error {
            detail: "timeout".to_string()
        })
        .unwrap(),
        json!({ "status": "error", "detail": "timeout" })
    );
}

#[test]
fn find_mpcmdrun_in_roots_prefers_latest_platform_version_and_falls_back_to_program_files() {
    let dir = tempdir().expect("tempdir");
    let pf = dir.path().join("ProgramFiles");
    let pd = dir.path().join("ProgramData");
    std::fs::create_dir_all(&pf).unwrap();
    std::fs::create_dir_all(&pd).unwrap();

    // Neither location present -> None
    assert_eq!(find_mpcmdrun_in_roots(Some(&pf), Some(&pd)), None);

    // Only inbox ProgramFiles present -> returns ProgramFiles\Windows Defender\MpCmdRun.exe
    let inbox = pf.join("Windows Defender").join("MpCmdRun.exe");
    std::fs::create_dir_all(inbox.parent().unwrap()).unwrap();
    std::fs::write(&inbox, b"stub").unwrap();
    assert_eq!(
        find_mpcmdrun_in_roots(Some(&pf), Some(&pd)),
        Some(inbox.clone())
    );

    // Add multiple Platform versions; numerically latest (4.18.24090.11-0) must win over 4.18.9000.1-0
    let plat_base = pd
        .join("Microsoft")
        .join("Windows Defender")
        .join("Platform");
    let old_exe = plat_base.join("4.18.9000.1-0").join("MpCmdRun.exe");
    let mid_exe = plat_base.join("4.18.24080.5-0").join("MpCmdRun.exe");
    let new_exe = plat_base.join("4.18.24090.11-0").join("MpCmdRun.exe");
    for exe in [&old_exe, &mid_exe, &new_exe] {
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(exe, b"stub").unwrap();
    }
    // Also a higher-named folder WITHOUT MpCmdRun.exe must be ignored.
    std::fs::create_dir_all(plat_base.join("9.99.99999.0-0")).unwrap();

    assert_eq!(find_mpcmdrun_in_roots(Some(&pf), Some(&pd)), Some(new_exe));
}

#[test]
fn classify_mpcmdrun_exit_maps_clean_threat_and_error() {
    assert_eq!(
        classify_mpcmdrun_exit(Some(0), "Scan finished.\nfound no threats.", ""),
        AvScanOutcome::Clean
    );

    let threat = classify_mpcmdrun_exit(
        Some(2),
        "Scanning file...\nThreat : Virus:DOS/EICAR_Test_File\n",
        "",
    );
    assert_eq!(
        threat,
        AvScanOutcome::ThreatDetected {
            detail: "Threat : Virus:DOS/EICAR_Test_File".to_string()
        }
    );

    let empty_threat = classify_mpcmdrun_exit(Some(2), "", "");
    assert!(matches!(
        empty_threat,
        AvScanOutcome::ThreatDetected { detail } if !detail.is_empty()
    ));

    let err_code = classify_mpcmdrun_exit(Some(1), "", "Access denied");
    assert!(matches!(
        err_code,
        AvScanOutcome::Error { detail } if detail.contains("exit code 1") && detail.contains("Access denied")
    ));

    let no_code = classify_mpcmdrun_exit(None, "", "");
    assert!(matches!(no_code, AvScanOutcome::Error { .. }));
}

#[test]
fn build_mpcmdrun_scan_args_uses_safe_array_without_unc_prefix() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("clean_file.bin");
    std::fs::write(&target, b"hello").unwrap();

    let args = build_mpcmdrun_scan_args(&target);
    assert_eq!(args.len(), 5);
    assert_eq!(&args[..4], &["-Scan", "-ScanType", "3", "-File"]);
    assert!(
        !args[4].starts_with(r"\\?\"),
        "extended length prefix should be stripped for MpCmdRun compatibility: {}",
        args[4]
    );
    assert!(args[4].ends_with("clean_file.bin"));
}

#[tokio::test]
async fn scan_file_skips_gracefully_when_file_or_executable_missing_and_handles_exit_codes() {
    let dir = tempdir().expect("tempdir");
    let missing_file = dir.path().join("does_not_exist.exe");

    let skipped_missing_file = scan_file_with_defender(&missing_file).await;
    assert!(matches!(
        skipped_missing_file,
        AvScanOutcome::Skipped { .. }
    ));

    let sample = dir.path().join("sample.txt");
    std::fs::write(&sample, b"benign text file").unwrap();

    let skipped_missing_exe = scan_file_with_executable(
        Path::new(r"C:\nonexistent\MpCmdRun.exe"),
        &sample,
        Duration::from_secs(5),
    )
    .await;
    assert!(matches!(skipped_missing_exe, AvScanOutcome::Skipped { .. }));

    // Verify real isolated execution error classification with an existing Win32 binary
    // that rejects Defender flags (exits non-zero).
    let ping_exe = Path::new(r"C:\Windows\System32\PING.EXE");
    let non_zero = scan_file_with_executable(ping_exe, &sample, Duration::from_secs(5)).await;
    assert!(
        matches!(non_zero, AvScanOutcome::Error { .. }),
        "expected Error for non-zero exit code, got: {non_zero:?}"
    );
}
