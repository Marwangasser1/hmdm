use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::security::validate_download_url;
use crate::tools::build_platform_http_client;

pub const DEFAULT_UPDATER_ENDPOINT: &str =
    "https://github.com/Marwangasser1/hmdm/releases/latest/download/latest.json";
pub const GITHUB_RELEASES_LATEST_URL: &str =
    "https://github.com/Marwangasser1/hmdm/releases/latest";
pub const GITHUB_RELEASES_TAG_PREFIX: &str = "https://github.com/Marwangasser1/hmdm/releases/tag/v";
pub const WINDOWS_X64_PLATFORM_KEY: &str = "windows-x86_64";
pub const AUTO_CHECK_APP_UPDATES_KEY: &str = "auto_check_app_updates";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlatformAsset {
    pub url: String,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LatestReleaseManifest {
    pub version: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub pub_date: Option<String>,
    #[serde(default)]
    pub platforms: BTreeMap<String, PlatformAsset>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UpdateActionKind {
    InAppInstall,
    OpenReleasePage,
    None,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppUpdateStatus {
    UpToDate,
    Available,
    NoReleaseYet,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppUpdateCheckResult {
    pub status: AppUpdateStatus,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
    pub is_portable: bool,
    pub action: UpdateActionKind,
    pub release_url: String,
    pub message: Option<String>,
}

/// Parses `v1.2.3`, `1.2.3-rc.1`, or `1.2.3+build.4` into `(major, minor, patch, prerelease)`.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64, Option<String>)> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let no_build = stripped.split('+').next()?.trim();
    if no_build.is_empty() {
        return None;
    }
    let (core, pre) = match no_build.split_once('-') {
        Some((c, p)) => {
            let clean_p = p.trim();
            if clean_p.is_empty() {
                return None;
            }
            (c, Some(clean_p.to_string()))
        }
        None => (no_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, pre))
}

fn compare_prerelease(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(pa), Some(pb)) => {
            let mut ia = pa.split('.');
            let mut ib = pb.split('.');
            loop {
                match (ia.next(), ib.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(sa), Some(sb)) => {
                        let na = sa.parse::<u64>().ok();
                        let nb = sb.parse::<u64>().ok();
                        let ord = match (na, nb) {
                            (Some(x), Some(y)) => x.cmp(&y),
                            (Some(_), None) => Ordering::Less,
                            (None, Some(_)) => Ordering::Greater,
                            (None, None) => sa.cmp(sb),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

/// Returns `true` strictly when `candidate` is a newer semantic version than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let (Some(cur), Some(cand)) = (parse_semver(current), parse_semver(candidate)) else {
        return false;
    };
    match (cand.0, cand.1, cand.2).cmp(&(cur.0, cur.1, cur.2)) {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => {
            compare_prerelease(cand.3.as_deref(), cur.3.as_deref()) == Ordering::Greater
        }
    }
}

/// Validates and parses a Tauri v2 `latest.json` updater manifest.
pub fn parse_latest_manifest(raw_json: &str) -> Result<LatestReleaseManifest, String> {
    let parsed: LatestReleaseManifest = serde_json::from_str(raw_json)
        .map_err(|e| format!("Invalid updater manifest JSON: {e}"))?;
    let trimmed = parsed.version.trim();
    if trimmed.is_empty() || parse_semver(trimmed).is_none() {
        return Err(format!(
            "Invalid version in updater manifest: {:?}",
            parsed.version
        ));
    }
    Ok(parsed)
}

/// Builds the GitHub Release page URL for a validated semantic version string.
pub fn release_page_url_for_version(version: &str) -> String {
    if parse_semver(version).is_none() {
        return GITHUB_RELEASES_LATEST_URL.to_string();
    }
    let clean = version
        .trim()
        .strip_prefix('v')
        .or_else(|| version.trim().strip_prefix('V'))
        .unwrap_or(version.trim());
    format!("{GITHUB_RELEASES_TAG_PREFIX}{clean}")
}

/// Evaluates whether `manifest` offers a newer version and picks the right action for installed vs portable builds.
pub fn evaluate_manifest_update(
    current_version: &str,
    manifest: &LatestReleaseManifest,
    is_portable: bool,
) -> AppUpdateCheckResult {
    let clean_current = current_version
        .trim()
        .strip_prefix('v')
        .or_else(|| current_version.trim().strip_prefix('V'))
        .unwrap_or(current_version.trim())
        .to_string();
    let clean_latest = manifest
        .version
        .trim()
        .strip_prefix('v')
        .or_else(|| manifest.version.trim().strip_prefix('V'))
        .unwrap_or(manifest.version.trim())
        .to_string();
    let release_url = release_page_url_for_version(&clean_latest);

    if is_newer_version(&clean_current, &clean_latest) {
        let has_win_asset = manifest
            .platforms
            .get(WINDOWS_X64_PLATFORM_KEY)
            .is_some_and(|a| !a.url.trim().is_empty() && !a.signature.trim().is_empty());
        let action = if is_portable || !has_win_asset {
            UpdateActionKind::OpenReleasePage
        } else {
            UpdateActionKind::InAppInstall
        };
        AppUpdateCheckResult {
            status: AppUpdateStatus::Available,
            current_version: clean_current,
            latest_version: Some(clean_latest),
            notes: manifest.notes.clone(),
            pub_date: manifest.pub_date.clone(),
            is_portable,
            action,
            release_url,
            message: None,
        }
    } else {
        AppUpdateCheckResult {
            status: AppUpdateStatus::UpToDate,
            current_version: clean_current,
            latest_version: Some(clean_latest),
            notes: None,
            pub_date: manifest.pub_date.clone(),
            is_portable,
            action: UpdateActionKind::None,
            release_url,
            message: None,
        }
    }
}

/// Fetches static `latest.json` without telemetry. Returns `Ok(None)` when no release exists yet (HTTP 404).
pub async fn fetch_latest_manifest(
    endpoint: &str,
) -> Result<Option<LatestReleaseManifest>, String> {
    let parsed_url =
        validate_download_url(endpoint).map_err(|e| format!("Invalid updater endpoint: {e}"))?;
    if !cfg!(test) && parsed_url.scheme() != "https" {
        return Err("Updater endpoint must use HTTPS.".to_string());
    }
    let client = build_platform_http_client().map_err(|e| e.to_string())?;
    let resp = client
        .get(parsed_url)
        .timeout(Duration::from_secs(15))
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .await
        .map_err(|e| format!("Failed to reach release server: {e}"))?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("Updater endpoint returned HTTP {}", resp.status()));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Failed to read updater manifest: {e}"))?;
    parse_latest_manifest(&body).map(Some)
}

/// Reads the `auto_check_app_updates` setting (defaults to `true` for zero-telemetry static checks).
pub fn is_auto_check_app_updates_enabled(db: &Database) -> bool {
    !matches!(
        db.get_setting_json(AUTO_CHECK_APP_UPDATES_KEY),
        Ok(Some(serde_json::Value::Bool(false)))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{is_portable_mode, PORTABLE_FLAG_FILE};

    fn sample_manifest(version: &str, with_windows_asset: bool) -> String {
        if with_windows_asset {
            format!(
                r#"{{
                  "version": "{version}",
                  "notes": "Bug fixes and faster downloads",
                  "pub_date": "2026-12-23T08:00:00Z",
                  "platforms": {{
                    "windows-x86_64": {{
                      "signature": "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZw==",
                      "url": "https://github.com/Marwangasser1/hmdm/releases/download/v{version}/HMDM_{version}_x64-setup.exe"
                    }}
                  }}
                }}"#
            )
        } else {
            format!(
                r#"{{
                  "version": "{version}",
                  "notes": "Release without win64 asset",
                  "platforms": {{}}
                }}"#
            )
        }
    }

    #[test]
    fn semver_comparison_handles_v_prefix_multidigit_and_prerelease() {
        assert!(is_newer_version("0.3.0", "0.3.1"));
        assert!(is_newer_version("0.3.0", "v0.10.0"));
        assert!(is_newer_version("0.3.0-rc.1", "0.3.0"));
        assert!(is_newer_version("0.3.0-rc.2", "0.3.0-rc.10"));
        assert!(!is_newer_version("0.3.0", "0.3.0"));
        assert!(!is_newer_version("0.3.1", "0.3.0"));
        assert!(!is_newer_version("0.3.0", "0.3.0-beta.1"));
        assert!(!is_newer_version("0.3.0", "not-a-version"));
        assert_eq!(parse_semver("v1.2.3+build.9"), Some((1, 2, 3, None)));
    }

    #[test]
    fn parse_latest_manifest_validates_windows_target_and_rejects_malformed() {
        let m = parse_latest_manifest(&sample_manifest("0.4.0", true)).expect("valid manifest");
        assert_eq!(m.version, "0.4.0");
        assert!(m.platforms.contains_key(WINDOWS_X64_PLATFORM_KEY));

        assert!(parse_latest_manifest("{bad json").is_err());
        assert!(parse_latest_manifest(r#"{"version":""}"#).is_err());
        assert!(parse_latest_manifest(r#"{"version":"latest"}"#).is_err());
    }

    #[test]
    fn evaluate_manifest_update_switches_action_for_portable_vs_installed() {
        let m = parse_latest_manifest(&sample_manifest("0.4.0", true)).unwrap();

        let installed = evaluate_manifest_update("0.3.0", &m, false);
        assert_eq!(installed.status, AppUpdateStatus::Available);
        assert_eq!(installed.action, UpdateActionKind::InAppInstall);
        assert!(!installed.is_portable);
        assert_eq!(
            installed.release_url,
            "https://github.com/Marwangasser1/hmdm/releases/tag/v0.4.0"
        );

        let portable = evaluate_manifest_update("0.3.0", &m, true);
        assert_eq!(portable.status, AppUpdateStatus::Available);
        assert_eq!(portable.action, UpdateActionKind::OpenReleasePage);
        assert!(portable.is_portable);

        let no_asset = parse_latest_manifest(&sample_manifest("0.4.0", false)).unwrap();
        let fallback = evaluate_manifest_update("0.3.0", &no_asset, false);
        assert_eq!(fallback.status, AppUpdateStatus::Available);
        assert_eq!(fallback.action, UpdateActionKind::OpenReleasePage);

        let same = evaluate_manifest_update("0.4.0", &m, false);
        assert_eq!(same.status, AppUpdateStatus::UpToDate);
        assert_eq!(same.action, UpdateActionKind::None);
    }

    #[test]
    fn auto_check_app_updates_setting_defaults_true_and_toggles() {
        let db = Database::open_in_memory().expect("db");
        assert!(is_auto_check_app_updates_enabled(&db));

        db.set_setting_json(AUTO_CHECK_APP_UPDATES_KEY, &serde_json::json!(false))
            .unwrap();
        assert!(!is_auto_check_app_updates_enabled(&db));

        db.set_setting_json(AUTO_CHECK_APP_UPDATES_KEY, &serde_json::json!(true))
            .unwrap();
        assert!(is_auto_check_app_updates_enabled(&db));
    }

    #[test]
    fn is_portable_mode_detects_portable_flag_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(!is_portable_mode(Some(dir.path())));
        std::fs::write(dir.path().join(PORTABLE_FLAG_FILE), b"").expect("flag");
        assert!(is_portable_mode(Some(dir.path())));
    }
}
