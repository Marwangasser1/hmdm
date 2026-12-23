use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;

use crate::job_object::spawn_isolated_tokio;

pub const DEFENDER_SCAN_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AvScanOutcome {
    Clean,
    ThreatDetected { detail: String },
    Skipped { reason: String },
    Error { detail: String },
}

fn parse_version_key(name: &str) -> Vec<u64> {
    name.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u64>().ok())
        .collect()
}

fn compare_platform_versions(a: &str, b: &str) -> Ordering {
    let ka = parse_version_key(a);
    let kb = parse_version_key(b);
    ka.cmp(&kb).then_with(|| a.cmp(b))
}

fn find_latest_platform_mpcmdrun(program_data: &Path) -> Option<PathBuf> {
    let platform_dir = program_data
        .join("Microsoft")
        .join("Windows Defender")
        .join("Platform");
    let entries = std::fs::read_dir(&platform_dir).ok()?;
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let exe = path.join("MpCmdRun.exe");
        if exe.is_file() {
            let dir_name = entry.file_name().to_string_lossy().into_owned();
            candidates.push((dir_name, exe));
        }
    }
    candidates.sort_by(|(a, _), (b, _)| compare_platform_versions(a, b));
    candidates.pop().map(|(_, exe)| exe)
}

/// Searches standard Windows Defender locations under the provided root directories:
/// 1. Latest `%ProgramData%\Microsoft\Windows Defender\Platform\*\MpCmdRun.exe`
/// 2. `%ProgramFiles%\Windows Defender\MpCmdRun.exe`
pub fn find_mpcmdrun_in_roots(
    program_files: Option<&Path>,
    program_data: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(pd) = program_data {
        if let Some(latest) = find_latest_platform_mpcmdrun(pd) {
            return Some(latest);
        }
    }
    if let Some(pf) = program_files {
        let inbox = pf.join("Windows Defender").join("MpCmdRun.exe");
        if inbox.is_file() {
            return Some(inbox);
        }
    }
    None
}

pub fn find_mpcmdrun_path() -> Option<PathBuf> {
    let program_files = std::env::var_os("ProgramFiles").map(PathBuf::from);
    let program_data = std::env::var_os("ProgramData").map(PathBuf::from);
    find_mpcmdrun_in_roots(program_files.as_deref(), program_data.as_deref())
}

fn strip_extended_length_prefix(path: &Path) -> String {
    let raw = path.display().to_string();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw
    }
}

pub fn build_mpcmdrun_scan_args(path: &Path) -> Vec<String> {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let clean = strip_extended_length_prefix(&canonical);
    vec![
        "-Scan".to_string(),
        "-ScanType".to_string(),
        "3".to_string(),
        "-File".to_string(),
        clean,
    ]
}

fn summarize_output(stdout: &str, stderr: &str) -> String {
    let combined = match (stdout.trim(), stderr.trim()) {
        ("", "") => String::new(),
        (o, "") => o.to_string(),
        ("", e) => e.to_string(),
        (o, e) => format!("{o}\n{e}"),
    };
    combined.chars().take(500).collect()
}

pub fn classify_mpcmdrun_exit(exit_code: Option<i32>, stdout: &str, stderr: &str) -> AvScanOutcome {
    match exit_code {
        Some(0) => AvScanOutcome::Clean,
        Some(2) => {
            let detail = stdout
                .lines()
                .chain(stderr.lines())
                .map(str::trim)
                .find(|l| {
                    let lower = l.to_ascii_lowercase();
                    lower.contains("threat")
                        || lower.contains("found")
                        || lower.contains("trojan")
                        || lower.contains("malware")
                        || lower.contains("eicar")
                })
                .map(ToString::to_string)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    let s = summarize_output(stdout, stderr);
                    if s.is_empty() {
                        "Threat detected by Windows Defender".to_string()
                    } else {
                        s
                    }
                });
            AvScanOutcome::ThreatDetected { detail }
        }
        other => {
            let summary = summarize_output(stdout, stderr);
            let code_label = match other {
                Some(code) => format!("exit code {code}"),
                None => "terminated without exit code".to_string(),
            };
            let detail = if summary.is_empty() {
                format!("MpCmdRun.exe failed ({code_label})")
            } else {
                format!("MpCmdRun.exe failed ({code_label}): {summary}")
            };
            AvScanOutcome::Error { detail }
        }
    }
}

pub async fn scan_file_with_executable(
    mpcmdrun_exe: &Path,
    path: &Path,
    timeout: Duration,
) -> AvScanOutcome {
    if !path.is_file() {
        return AvScanOutcome::Skipped {
            reason: format!("Target file does not exist: {}", path.display()),
        };
    }
    if !mpcmdrun_exe.is_file() {
        return AvScanOutcome::Skipped {
            reason: format!(
                "Windows Defender executable not found: {}",
                mpcmdrun_exe.display()
            ),
        };
    }

    let args = build_mpcmdrun_scan_args(path);
    let (guard, mut child) = match spawn_isolated_tokio(mpcmdrun_exe, &args, &[], None) {
        Ok(pair) => pair,
        Err(err) => {
            return AvScanOutcome::Error {
                detail: format!("Failed to spawn MpCmdRun.exe: {err}"),
            };
        }
    };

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

    let status = match tokio::time::timeout(timeout, child.wait()).await {
        Ok(Ok(status)) => status,
        Ok(Err(err)) => {
            drop(guard);
            return AvScanOutcome::Error {
                detail: format!("Failed waiting for MpCmdRun.exe: {err}"),
            };
        }
        Err(_) => {
            drop(guard);
            let _ = child.wait().await;
            return AvScanOutcome::Error {
                detail: format!(
                    "Windows Defender scan timed out after {}s",
                    timeout.as_secs()
                ),
            };
        }
    };
    drop(guard);

    let stdout_bytes = out_task.await.unwrap_or_default();
    let stderr_bytes = err_task.await.unwrap_or_default();
    let stdout_str = String::from_utf8_lossy(&stdout_bytes);
    let stderr_str = String::from_utf8_lossy(&stderr_bytes);

    classify_mpcmdrun_exit(status.code(), &stdout_str, &stderr_str)
}

pub async fn scan_file_with_defender(path: &Path) -> AvScanOutcome {
    if !path.is_file() {
        return AvScanOutcome::Skipped {
            reason: format!("Target file does not exist: {}", path.display()),
        };
    }
    let Some(exe) = find_mpcmdrun_path() else {
        return AvScanOutcome::Skipped {
            reason: "Windows Defender MpCmdRun.exe not found".to_string(),
        };
    };
    scan_file_with_executable(&exe, path, DEFENDER_SCAN_TIMEOUT).await
}
