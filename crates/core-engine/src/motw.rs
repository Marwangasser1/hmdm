use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::Path;

use crate::security::{validate_download_url, SecurityError};

pub fn strip_url_userinfo_and_crlf(url: &reqwest::Url) -> String {
    let mut clean = url.clone();
    let _ = clean.set_username("");
    let _ = clean.set_password(None);
    clean
        .as_str()
        .chars()
        .filter(|&c| c != '\r' && c != '\n' && c != '\0')
        .collect()
}

pub fn zone_identifier_ads_path(file_path: &Path) -> OsString {
    let mut path_os = file_path.as_os_str().to_os_string();
    path_os.push(":Zone.Identifier");
    path_os
}

pub fn apply_mark_of_the_web(
    file_path: &Path,
    source_url: &str,
    referrer_url: Option<&str>,
) -> Result<(), SecurityError> {
    if !file_path.is_file() {
        return Err(SecurityError::Motw(format!(
            "target file does not exist: {}",
            file_path.display()
        )));
    }

    let parsed_source = validate_download_url(source_url)?;
    let host_url = strip_url_userinfo_and_crlf(&parsed_source);

    let mut content = String::from("[ZoneTransfer]\r\nZoneId=3\r\n");
    if let Some(raw_ref) = referrer_url {
        if let Ok(parsed_ref) = validate_download_url(raw_ref) {
            let safe_ref = strip_url_userinfo_and_crlf(&parsed_ref);
            content.push_str(&format!("ReferrerUrl={safe_ref}\r\n"));
        }
    }
    content.push_str(&format!("HostUrl={host_url}\r\n"));

    let ads_path = zone_identifier_ads_path(file_path);
    let mut ads_file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&ads_path)?;
    ads_file.write_all(content.as_bytes())?;
    ads_file.flush()?;
    Ok(())
}

pub fn read_mark_of_the_web(file_path: &Path) -> Result<Option<String>, SecurityError> {
    let ads_path = zone_identifier_ads_path(file_path);
    match std::fs::read_to_string(&ads_path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
