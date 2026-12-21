use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_CREATE_KEY_DISPOSITION, REG_OPTION_NON_VOLATILE,
    REG_SZ, REG_VALUE_TYPE,
};

use crate::toast;

pub const NMH_HOST_NAME: &str = "com.hmdm.host";
pub const DEFAULT_CHROMIUM_EXT_ID: &str = "npooggihicekechajagjpdaednkngmdb";
pub const DEFAULT_FIREFOX_EXT_ID: &str = "hmdm@hanymansi.dev";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BrowserDiagnostic {
    pub id: String,
    pub name: String,
    pub family: String,
    pub installed: bool,
    pub nmh_registered: bool,
    pub manifest_exists: bool,
    pub nmh_binary_valid: bool,
    pub extension_folder_path: Option<String>,
    pub extension_page_url: String,
    pub store_tier: String,
    pub status: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChromiumNmhManifest {
    name: String,
    description: String,
    path: String,
    #[serde(rename = "type")]
    host_type: String,
    allowed_origins: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FirefoxNmhManifest {
    name: String,
    description: String,
    path: String,
    #[serde(rename = "type")]
    host_type: String,
    allowed_extensions: Vec<String>,
}

struct BrowserSpec {
    id: &'static str,
    name: &'static str,
    family: &'static str,
    reg_key: &'static str,
    ext_page: &'static str,
    store_tier: &'static str,
}

const BROWSER_SPECS: &[BrowserSpec] = &[
    BrowserSpec {
        id: "edge",
        name: "Microsoft Edge",
        family: "chromium",
        reg_key: r"Software\Microsoft\Edge\NativeMessagingHosts\com.hmdm.host",
        ext_page: "edge://extensions",
        store_tier: "free_store",
    },
    BrowserSpec {
        id: "chrome",
        name: "Google Chrome",
        family: "chromium",
        reg_key: r"Software\Google\Chrome\NativeMessagingHosts\com.hmdm.host",
        ext_page: "chrome://extensions",
        store_tier: "unpacked_free",
    },
    BrowserSpec {
        id: "brave",
        name: "Brave",
        family: "chromium",
        reg_key: r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.hmdm.host",
        ext_page: "brave://extensions",
        store_tier: "unpacked_free",
    },
    BrowserSpec {
        id: "vivaldi",
        name: "Vivaldi",
        family: "chromium",
        reg_key: r"Software\Vivaldi\NativeMessagingHosts\com.hmdm.host",
        ext_page: "vivaldi://extensions",
        store_tier: "unpacked_free",
    },
    BrowserSpec {
        id: "opera",
        name: "Opera",
        family: "chromium",
        reg_key: r"Software\Opera Software\Opera Stable\NativeMessagingHosts\com.hmdm.host",
        ext_page: "opera://extensions",
        store_tier: "free_store",
    },
    BrowserSpec {
        id: "firefox",
        name: "Mozilla Firefox",
        family: "firefox",
        reg_key: r"Software\Mozilla\NativeMessagingHosts\com.hmdm.host",
        ext_page: "about:addons",
        store_tier: "free_store",
    },
];

fn wide_null(value: &str) -> Vec<u16> {
    OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn read_hkcu_default_value(subkey: &str) -> Option<String> {
    let wide_key = wide_null(subkey);
    let mut hkey = HKEY::default();
    // SAFETY: Win32 registry handle opened read-only and closed before returning.
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide_key.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return None;
        }
        let mut buf_bytes = 0u32;
        let query_sz =
            RegQueryValueExW(hkey, PCWSTR::null(), None, None, None, Some(&mut buf_bytes));
        if query_sz.is_err() || buf_bytes == 0 {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; buf_bytes as usize];
        let mut reg_type = REG_VALUE_TYPE::default();
        let res = RegQueryValueExW(
            hkey,
            PCWSTR::null(),
            None,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr()),
            Some(&mut buf_bytes),
        );
        let _ = RegCloseKey(hkey);
        if res.is_err() || reg_type != REG_SZ {
            return None;
        }
        let u16_slice =
            std::slice::from_raw_parts(buf.as_ptr().cast::<u16>(), (buf_bytes as usize) / 2);
        let end = u16_slice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(u16_slice.len());
        Some(String::from_utf16_lossy(&u16_slice[..end]))
    }
}

fn write_hkcu_default_value(subkey: &str, value: &str) -> Result<(), String> {
    let wide_key = wide_null(subkey);
    let wide_val = wide_null(value);
    let mut hkey = HKEY::default();
    let mut disp = REG_CREATE_KEY_DISPOSITION::default();
    // SAFETY: Win32 registry create/set writes a valid null-terminated UTF-16 string and closes handle.
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide_key.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            Some(&mut disp),
        )
        .ok()
        .map_err(|e| format!("RegCreateKeyExW failed for {subkey}: {e}"))?;

        let bytes = std::slice::from_raw_parts(wide_val.as_ptr().cast::<u8>(), wide_val.len() * 2);
        let res = RegSetValueExW(hkey, PCWSTR::null(), 0, REG_SZ, Some(bytes));
        let _ = RegCloseKey(hkey);
        res.ok()
            .map_err(|e| format!("RegSetValueExW failed for {subkey}: {e}"))?;
    }
    Ok(())
}

fn local_appdata_hmdm_dir() -> Option<PathBuf> {
    core_engine::db::Database::default_db_path().and_then(|p| p.parent().map(Path::to_path_buf))
}

fn resolve_nmh_binary_path() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("hmdm-nmh.exe");
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let installed = PathBuf::from(local)
            .join("Programs")
            .join("HMDM")
            .join("hmdm-nmh.exe");
        if installed.is_file() {
            return Some(installed);
        }
    }
    None
}

pub fn resolve_bundled_extension_dir() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = dir.join("extension");
            if bundled.join("manifest.json").is_file() {
                return Some(bundled);
            }
            // Dev repo layout: target/{debug,release}/hmdm.exe -> ../../extensions/browser-mv3
            if let Some(repo_root) = dir.parent().and_then(Path::parent) {
                let dev_ext = repo_root.join("extensions").join("browser-mv3");
                if dev_ext.join("manifest.json").is_file() {
                    return Some(dev_ext);
                }
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let installed_ext = PathBuf::from(local)
            .join("Programs")
            .join("HMDM")
            .join("extension");
        if installed_ext.join("manifest.json").is_file() {
            return Some(installed_ext);
        }
    }
    None
}

fn detect_browser_installed(browser_id: &str) -> bool {
    let pf = std::env::var_os("PROGRAMFILES").map(PathBuf::from);
    let pf86 = std::env::var_os("PROGRAMFILES(X86)").map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);

    let candidates: Vec<PathBuf> = match browser_id {
        "edge" => [pf.as_ref(), pf86.as_ref()]
            .into_iter()
            .flatten()
            .map(|r| r.join(r"Microsoft\Edge\Application\msedge.exe"))
            .collect(),
        "chrome" => [pf.as_ref(), pf86.as_ref(), local.as_ref()]
            .into_iter()
            .flatten()
            .map(|r| r.join(r"Google\Chrome\Application\chrome.exe"))
            .collect(),
        "brave" => [pf.as_ref(), pf86.as_ref(), local.as_ref()]
            .into_iter()
            .flatten()
            .map(|r| r.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"))
            .collect(),
        "vivaldi" => [local.as_ref(), pf.as_ref(), pf86.as_ref()]
            .into_iter()
            .flatten()
            .map(|r| r.join(r"Vivaldi\Application\vivaldi.exe"))
            .collect(),
        "opera" => {
            let mut list = Vec::new();
            if let Some(l) = local.as_ref() {
                list.push(l.join(r"Programs\Opera\opera.exe"));
                list.push(l.join(r"Programs\Opera GX\opera.exe"));
            }
            if let Some(p) = pf.as_ref() {
                list.push(p.join(r"Opera\opera.exe"));
            }
            list
        }
        "firefox" => {
            let mut list: Vec<PathBuf> = [pf.as_ref(), pf86.as_ref()]
                .into_iter()
                .flatten()
                .map(|r| r.join(r"Mozilla Firefox\firefox.exe"))
                .collect();
            if let Some(l) = local.as_ref() {
                list.push(l.join(r"Mozilla Firefox\firefox.exe"));
                list.push(l.join(r"Programs\Mozilla Firefox\firefox.exe"));
            }
            list
        }
        _ => Vec::new(),
    };

    candidates.into_iter().any(|p| p.is_file())
}

pub fn derive_chromium_unpacked_extension_id(ext_dir: &Path) -> String {
    let canonical = std::fs::canonicalize(ext_dir).unwrap_or_else(|_| ext_dir.to_path_buf());
    let raw = canonical.to_string_lossy();
    let no_verbatim = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let clean = no_verbatim.trim_end_matches(['\\', '/']);
    let utf16_bytes: Vec<u8> = OsStr::new(clean)
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect();
    let hex = core_engine::tools::sha256_hex(&utf16_bytes);
    hex.bytes()
        .take(32)
        .map(|b| match b {
            b'0'..=b'9' => (b'a' + (b - b'0')) as char,
            b'a'..=b'f' => (b'k' + (b - b'a')) as char,
            _ => 'a',
        })
        .collect()
}

fn is_valid_chromium_origin(origin: &str) -> bool {
    let Some(rest) = origin.strip_prefix("chrome-extension://") else {
        return false;
    };
    let Some(id) = rest.strip_suffix('/') else {
        return false;
    };
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

pub fn build_chromium_manifest_json(
    nmh_exe: &Path,
    existing_origins: &[String],
) -> Result<String, String> {
    let mut origins = BTreeSet::new();
    origins.insert(format!("chrome-extension://{DEFAULT_CHROMIUM_EXT_ID}/"));
    if let Some(ext_dir) = resolve_bundled_extension_dir() {
        let unpacked_id = derive_chromium_unpacked_extension_id(&ext_dir);
        origins.insert(format!("chrome-extension://{unpacked_id}/"));
    }
    for origin in existing_origins {
        let trimmed = origin.trim();
        if is_valid_chromium_origin(trimmed) {
            origins.insert(trimmed.to_string());
        }
    }
    let manifest = ChromiumNmhManifest {
        name: NMH_HOST_NAME.to_string(),
        description: "HMDM Native Messaging Bridge".to_string(),
        path: nmh_exe.display().to_string(),
        host_type: "stdio".to_string(),
        allowed_origins: origins.into_iter().collect(),
    };
    serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())
}

pub fn build_firefox_manifest_json(nmh_exe: &Path, firefox_ext_id: &str) -> Result<String, String> {
    let manifest = FirefoxNmhManifest {
        name: NMH_HOST_NAME.to_string(),
        description: "HMDM Native Messaging Bridge (Firefox)".to_string(),
        path: nmh_exe.display().to_string(),
        host_type: "stdio".to_string(),
        allowed_extensions: vec![firefox_ext_id.trim().to_string()],
    };
    serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())
}

fn load_existing_chromium_origins(manifest_path: &Path) -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string(manifest_path) else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<ChromiumNmhManifest>(&raw) else {
        return Vec::new();
    };
    parsed.allowed_origins
}

fn check_manifest_binary(manifest_path: &Path, is_firefox: bool) -> (bool, bool) {
    if !manifest_path.is_file() {
        return (false, false);
    }
    let Ok(raw) = std::fs::read_to_string(manifest_path) else {
        return (true, false);
    };
    let bin_path = if is_firefox {
        serde_json::from_str::<FirefoxNmhManifest>(&raw)
            .ok()
            .map(|m| PathBuf::from(m.path))
    } else {
        serde_json::from_str::<ChromiumNmhManifest>(&raw)
            .ok()
            .map(|m| PathBuf::from(m.path))
    };
    (true, bin_path.is_some_and(|p| p.is_file()))
}

pub fn diagnose_browsers() -> Vec<BrowserDiagnostic> {
    let ext_folder = resolve_bundled_extension_dir().map(|p| p.display().to_string());
    BROWSER_SPECS
        .iter()
        .map(|spec| {
            let installed = detect_browser_installed(spec.id);
            let reg_val = read_hkcu_default_value(spec.reg_key);
            let nmh_registered = reg_val.is_some();
            let (manifest_exists, nmh_binary_valid) = match reg_val.as_deref() {
                Some(path) => check_manifest_binary(Path::new(path), spec.family == "firefox"),
                None => (false, false),
            };
            let (status, message) = if !installed {
                ("not_installed".to_string(), "Not installed".to_string())
            } else if nmh_registered && manifest_exists && nmh_binary_valid {
                ("healthy".to_string(), "Connected & ready".to_string())
            } else if !nmh_registered {
                (
                    "needs_repair".to_string(),
                    "Native Messaging Host not registered".to_string(),
                )
            } else if !manifest_exists {
                (
                    "needs_repair".to_string(),
                    "Host manifest file is missing".to_string(),
                )
            } else {
                (
                    "needs_repair".to_string(),
                    "Host points to a missing hmdm-nmh.exe".to_string(),
                )
            };

            BrowserDiagnostic {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                family: spec.family.to_string(),
                installed,
                nmh_registered,
                manifest_exists,
                nmh_binary_valid,
                extension_folder_path: ext_folder.clone(),
                extension_page_url: spec.ext_page.to_string(),
                store_tier: spec.store_tier.to_string(),
                status,
                message,
            }
        })
        .collect()
}

pub fn repair_browser_integration(
    browser_id: Option<String>,
) -> Result<Vec<BrowserDiagnostic>, String> {
    let data_dir = local_appdata_hmdm_dir()
        .ok_or_else(|| "Unable to resolve HMDM data directory".to_string())?;
    std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;

    let nmh_exe = resolve_nmh_binary_path().ok_or_else(|| {
        "hmdm-nmh.exe could not be found beside hmdm.exe or in Programs\\HMDM".to_string()
    })?;

    let chromium_manifest = data_dir.join("com.hmdm.host.json");
    let firefox_manifest = data_dir.join("com.hmdm.host.firefox.json");

    let target = browser_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let needs_chromium = target.is_none()
        || BROWSER_SPECS
            .iter()
            .any(|s| s.family == "chromium" && Some(s.id) == target);
    let needs_firefox = target.is_none() || target == Some("firefox");

    if needs_chromium {
        let existing_origins = load_existing_chromium_origins(&chromium_manifest);
        let json = build_chromium_manifest_json(&nmh_exe, &existing_origins)?;
        std::fs::write(&chromium_manifest, json).map_err(|e| e.to_string())?;
    }
    if needs_firefox {
        let json = build_firefox_manifest_json(&nmh_exe, DEFAULT_FIREFOX_EXT_ID)?;
        std::fs::write(&firefox_manifest, json).map_err(|e| e.to_string())?;
    }

    for spec in BROWSER_SPECS {
        if let Some(tid) = target {
            if spec.id != tid {
                continue;
            }
        }
        let manifest_path = if spec.family == "firefox" {
            &firefox_manifest
        } else {
            &chromium_manifest
        };
        write_hkcu_default_value(spec.reg_key, &manifest_path.display().to_string())?;
    }

    Ok(diagnose_browsers())
}

pub fn open_extension_folder() -> Result<String, String> {
    let dir = resolve_bundled_extension_dir().ok_or_else(|| {
        "Extension folder not found. Reinstall HMDM or run scripts/install-local.ps1.".to_string()
    })?;
    toast::open_folder_in_explorer(&dir)?;
    Ok(dir.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derive_chromium_unpacked_extension_id_matches_windows_chromium_formula() {
        let p = Path::new(r"C:\Users\Gasser\AppData\Local\Programs\HMDM\extension");
        let id = derive_chromium_unpacked_extension_id(p);
        assert_eq!(id, "dhlfmhbfhlmpgpnmnjagcboohmjbbhch");

        let with_slash = Path::new(r"C:\Users\Gasser\AppData\Local\Programs\HMDM\extension\");
        assert_eq!(derive_chromium_unpacked_extension_id(with_slash), id);
    }

    #[test]
    fn chromium_manifest_preserves_custom_origins_and_default_id() {
        let exe = Path::new(r"C:\Program Files\HMDM\hmdm-nmh.exe");
        let existing = vec![
            "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/".to_string(),
            "chrome-extension://*/".to_string(),
            "https://evil.example.com/".to_string(),
        ];
        let json = build_chromium_manifest_json(exe, &existing).expect("chromium manifest");
        let parsed: ChromiumNmhManifest = serde_json::from_str(&json).expect("valid json");
        assert_eq!(parsed.name, NMH_HOST_NAME);
        assert_eq!(parsed.host_type, "stdio");
        assert!(parsed
            .allowed_origins
            .contains(&format!("chrome-extension://{DEFAULT_CHROMIUM_EXT_ID}/")));
        assert!(parsed
            .allowed_origins
            .contains(&"chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/".to_string()));
        assert!(!parsed
            .allowed_origins
            .iter()
            .any(|o| o.contains('*') || o.contains("evil.example.com")));
    }

    #[test]
    fn firefox_manifest_uses_gecko_allowed_extensions() {
        let exe = Path::new(r"D:\HMDM\hmdm-nmh.exe");
        let json = build_firefox_manifest_json(exe, DEFAULT_FIREFOX_EXT_ID).expect("ff manifest");
        let parsed: FirefoxNmhManifest = serde_json::from_str(&json).expect("valid json");
        assert_eq!(parsed.name, NMH_HOST_NAME);
        assert_eq!(parsed.allowed_extensions, vec![DEFAULT_FIREFOX_EXT_ID]);
        assert!(parsed.path.contains("hmdm-nmh.exe"));
    }

    #[test]
    fn diagnose_browsers_lists_all_supported_browsers_with_consistent_status() {
        let diags = diagnose_browsers();
        assert_eq!(diags.len(), 6);
        let ids: Vec<&str> = diags.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["edge", "chrome", "brave", "vivaldi", "opera", "firefox"]
        );
        for d in &diags {
            assert!(!d.name.is_empty());
            assert!(!d.extension_page_url.is_empty());
            assert!(matches!(
                d.status.as_str(),
                "healthy" | "needs_repair" | "not_installed"
            ));
            if !d.installed {
                assert_eq!(d.status, "not_installed");
            }
        }
    }

    #[test]
    fn check_manifest_binary_validates_target_executable_existence() {
        let base = std::env::temp_dir().join(format!("hmdm_nmh_check_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("temp dir");

        let fake_exe = base.join("hmdm-nmh.exe");
        std::fs::write(&fake_exe, b"MZ").expect("fake exe");
        let manifest_path = base.join("com.hmdm.host.json");
        let json = build_chromium_manifest_json(&fake_exe, &[]).expect("manifest");
        std::fs::write(&manifest_path, json).expect("write manifest");

        assert_eq!(check_manifest_binary(&manifest_path, false), (true, true));
        let _ = std::fs::remove_file(&fake_exe);
        assert_eq!(check_manifest_binary(&manifest_path, false), (true, false));
        assert_eq!(
            check_manifest_binary(&base.join("missing.json"), false),
            (false, false)
        );

        let _ = std::fs::remove_dir_all(&base);
    }
}
