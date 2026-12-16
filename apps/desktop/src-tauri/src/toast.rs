use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::ShellExecuteW;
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

pub fn open_file_default_app(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err(format!("Downloaded file not found: {}", path.display()));
    }
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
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

pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }
    Command::new(r"C:\Windows\explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .spawn()
        .map_err(|e| format!("Failed to open Explorer: {e}"))?;
    Ok(())
}
