use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::core::{w, HSTRING, PCWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Win32::Foundation::{HWND, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

pub const APP_USER_MODEL_ID: &str = "com.hmdm.app";

fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != ' ' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn path_to_file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::from("file:///");
    for byte in raw.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '/' | ':' | '-' | '_' | '.' | '~') {
            encoded.push(ch);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

pub fn build_completion_toast_xml(
    title: &str,
    body: &str,
    open_label: &str,
    file_path: &Path,
) -> String {
    let file_uri = escape_xml(&path_to_file_uri(file_path));
    let safe_title = escape_xml(title);
    let safe_body = escape_xml(body);
    let safe_open = escape_xml(open_label);
    format!(
        r#"<toast activationType="protocol" launch="{file_uri}"><visual><binding template="ToastGeneric"><text>{safe_title}</text><text>{safe_body}</text></binding></visual><actions><action content="{safe_open}" activationType="protocol" arguments="{file_uri}"/></actions></toast>"#
    )
}

pub fn show_completion_toast(
    title: &str,
    body: &str,
    open_label: &str,
    file_path: &Path,
) -> Result<(), String> {
    let xml_str = build_completion_toast_xml(title, body, open_label, file_path);
    let doc = XmlDocument::new().map_err(|e| format!("XmlDocument::new failed: {e}"))?;
    doc.LoadXml(&HSTRING::from(xml_str))
        .map_err(|e| format!("XmlDocument::LoadXml failed: {e}"))?;
    let toast = ToastNotification::CreateToastNotification(&doc)
        .map_err(|e| format!("CreateToastNotification failed: {e}"))?;
    let notifier =
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_USER_MODEL_ID))
            .map_err(|e| format!("CreateToastNotifierWithId failed: {e}"))?;
    notifier
        .Show(&toast)
        .map_err(|e| format!("ToastNotifier::Show failed: {e}"))?;
    Ok(())
}

pub fn show_alert_toast(title: &str, body: &str) -> Result<(), String> {
    let safe_title = escape_xml(title);
    let safe_body = escape_xml(body);
    let xml_str = format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>{safe_title}</text><text>{safe_body}</text></binding></visual></toast>"#
    );
    let doc = XmlDocument::new().map_err(|e| format!("XmlDocument::new failed: {e}"))?;
    doc.LoadXml(&HSTRING::from(xml_str))
        .map_err(|e| format!("XmlDocument::LoadXml failed: {e}"))?;
    let toast = ToastNotification::CreateToastNotification(&doc)
        .map_err(|e| format!("CreateToastNotification failed: {e}"))?;
    let notifier =
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_USER_MODEL_ID))
            .map_err(|e| format!("CreateToastNotifierWithId failed: {e}"))?;
    notifier
        .Show(&toast)
        .map_err(|e| format!("ToastNotifier::Show failed: {e}"))?;
    Ok(())
}

fn to_wide_null(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn is_potentially_executable_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "exe"
            | "msi"
            | "msix"
            | "appx"
            | "bat"
            | "cmd"
            | "ps1"
            | "vbs"
            | "js"
            | "jse"
            | "wsf"
            | "scr"
            | "pif"
            | "com"
            | "lnk"
            | "url"
            | "reg"
            | "hta"
    )
}

pub fn open_file_default_app(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err(format!("Downloaded file not found: {}", path.display()));
    }
    if is_potentially_executable_path(path) {
        return reveal_in_explorer(path);
    }
    let wide = to_wide_null(path);
    // SAFETY: `wide` is null-terminated UTF-16 pointing to an existing regular file on disk.
    let res = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        return Err(format!(
            "Windows failed to open file (code {}): {}",
            res.0 as isize,
            path.display()
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevealTarget {
    SelectFile(PathBuf),
    OpenDirectory(PathBuf),
}

pub fn resolve_reveal_target(path: &Path) -> Result<RevealTarget, String> {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // Strip Windows extended-length prefix (\\?\) because Shell APIs prefer classic Win32 paths.
    let cleaned = match canonical.to_str() {
        Some(s) if s.starts_with(r"\\?\") => PathBuf::from(&s[4..]),
        _ => canonical,
    };

    if cleaned.is_file() {
        return Ok(RevealTarget::SelectFile(cleaned));
    }
    if cleaned.is_dir() {
        return Ok(RevealTarget::OpenDirectory(cleaned));
    }

    let mut cur = cleaned.parent();
    while let Some(dir) = cur {
        if dir.is_dir() {
            return Ok(RevealTarget::OpenDirectory(dir.to_path_buf()));
        }
        cur = dir.parent();
    }

    Err(format!(
        "Neither file nor parent folder exists: {}",
        path.display()
    ))
}

pub fn open_folder_in_explorer(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err(format!("Folder does not exist: {}", dir.display()));
    }
    let wide = to_wide_null(dir);
    // SAFETY: `wide` is a valid null-terminated UTF-16 directory path.
    let res = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        return Err(format!(
            "Windows failed to open folder (code {}): {}",
            res.0 as isize,
            dir.display()
        ));
    }
    Ok(())
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    let parsed = core_engine::security::validate_download_url(url.trim())
        .map_err(|e| format!("Refused to open unsafe URL: {e}"))?;
    let wide: Vec<u16> = parsed
        .as_str()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` is null-terminated UTF-16 strictly validated as http:// or https://.
    let res = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        return Err(format!(
            "Windows failed to open URL (code {}): {}",
            res.0 as isize,
            parsed.as_str()
        ));
    }
    Ok(())
}

pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    match resolve_reveal_target(path)? {
        RevealTarget::OpenDirectory(dir) => open_folder_in_explorer(&dir),
        RevealTarget::SelectFile(file_path) => {
            let wide = to_wide_null(&file_path);
            // SAFETY: COM apartment initialized for Shell API; `pidl` is freed with `ILFree`.
            unsafe {
                let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let should_uninit = hr == S_OK || hr == S_FALSE;
                if hr.is_err() && hr != RPC_E_CHANGED_MODE {
                    return Err(format!("CoInitializeEx failed: {hr:?}"));
                }

                let pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
                if pidl.is_null() {
                    if should_uninit {
                        CoUninitialize();
                    }
                    if let Some(parent) = file_path.parent().filter(|p| p.is_dir()) {
                        return open_folder_in_explorer(parent);
                    }
                    return Err(format!(
                        "ILCreateFromPathW returned null for {}",
                        file_path.display()
                    ));
                }

                let res = SHOpenFolderAndSelectItems(pidl, None, 0);
                ILFree(Some(pidl));
                if should_uninit {
                    CoUninitialize();
                }

                if let Err(err) = res {
                    if let Some(parent) = file_path.parent().filter(|p| p.is_dir()) {
                        return open_folder_in_explorer(parent);
                    }
                    return Err(format!("SHOpenFolderAndSelectItems failed: {err}"));
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_reveal_target_selects_existing_file_and_falls_back_to_parent_when_missing() {
        let base = std::env::temp_dir().join(format!("hmdm_reveal_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("create temp dir");

        let arabic_file = base.join("فيلم هاني منسي (720p).mp4");
        std::fs::write(&arabic_file, b"demo").expect("write file");

        let file_target = resolve_reveal_target(&arabic_file).expect("must resolve existing file");
        assert!(
            matches!(file_target, RevealTarget::SelectFile(p) if p.ends_with("فيلم هاني منسي (720p).mp4"))
        );

        let missing_file = base.join("deleted_video.mp4");
        let dir_target =
            resolve_reveal_target(&missing_file).expect("must fall back to existing parent");
        assert!(
            matches!(dir_target, RevealTarget::OpenDirectory(p) if p.ends_with(base.file_name().unwrap()))
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn open_external_url_rejects_dangerous_schemes_and_executables() {
        for bad in [
            "",
            "javascript:alert(1)",
            "file:///C:/Windows/System32/cmd.exe",
            "cmd.exe",
            "cmd.exe /c calc",
            "ftp://example.com/archive.zip",
            "data:text/html,<script>alert(1)</script>",
            "ms-msdt:/id PCWDiagnostic",
            "--exec=calc.exe",
            "https://example.com/a b",
        ] {
            assert!(
                open_external_url(bad).is_err(),
                "expected open_external_url to reject {bad:?}"
            );
        }
    }

    #[test]
    fn executable_extensions_are_flagged_for_safe_reveal() {
        assert!(is_potentially_executable_path(Path::new(
            r"C:\Dl\setup.exe"
        )));
        assert!(is_potentially_executable_path(Path::new(r"C:\Dl\link.LNK")));
        assert!(is_potentially_executable_path(Path::new(
            r"C:\Dl\script.ps1"
        )));
        assert!(is_potentially_executable_path(Path::new(r"C:\Dl\site.url")));
        assert!(!is_potentially_executable_path(Path::new(
            r"C:\Dl\movie.mp4"
        )));
        assert!(!is_potentially_executable_path(Path::new(
            r"C:\Dl\notes.pdf"
        )));
    }
}
