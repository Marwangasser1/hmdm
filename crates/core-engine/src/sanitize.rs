use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;
use unicode_normalization::UnicodeNormalization;

use crate::security::SecurityError;

pub const MAX_FILENAME_UTF16: usize = 150;
pub const MAX_FULL_PATH_UTF16: usize = 239;

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub fn is_bidi_or_control(c: char) -> bool {
    matches!(
        c,
        '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{061C}'
    ) || c.is_control()
}

pub fn strip_bidi_and_controls(input: &str) -> String {
    input.chars().filter(|&c| !is_bidi_or_control(c)).collect()
}

pub fn decode_rfc5987_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"');
    let mut parts = trimmed.splitn(3, '\'');
    let _charset = parts.next()?;
    let _lang = parts.next()?;
    let encoded = parts.next()?;
    let decoded = percent_decode_str(encoded).decode_utf8_lossy().into_owned();
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

pub fn parse_content_disposition_filename(header_value: &str) -> Option<String> {
    let mut ext_filename: Option<String> = None;
    let mut plain_filename: Option<String> = None;

    for segment in header_value.split(';') {
        let trimmed = segment.trim();
        let Some((key, val)) = trimmed.split_once('=') else {
            continue;
        };
        let key_lower = key.trim().to_ascii_lowercase();
        let val_trimmed = val.trim();

        if key_lower == "filename*" {
            if let Some(decoded) = decode_rfc5987_value(val_trimmed) {
                ext_filename = Some(decoded);
            }
        } else if key_lower == "filename" {
            let unquoted = val_trimmed
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(val_trimmed)
                .replace("\\\"", "\"")
                .replace("\\\\", "\\");
            if !unquoted.is_empty() {
                plain_filename = Some(unquoted);
            }
        }
    }

    ext_filename.or(plain_filename)
}

fn is_invalid_windows_char(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

fn is_reserved_windows_stem(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    let upper = stem.to_ascii_uppercase();
    RESERVED_WINDOWS_NAMES.contains(&upper.as_str())
}

fn truncate_to_utf16_budget(s: &str, max_utf16: usize) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    for ch in s.chars() {
        let w = ch.len_utf16();
        if used + w > max_utf16 {
            break;
        }
        out.push(ch);
        used += w;
    }
    out
}

fn cap_filename_utf16(name: &str, max_utf16: usize) -> Option<String> {
    if max_utf16 == 0 {
        return None;
    }
    if name.encode_utf16().count() <= max_utf16 {
        return Some(name.to_string());
    }

    if let Some(dot_idx) = name.rfind('.') {
        if dot_idx > 0 {
            let stem = &name[..dot_idx];
            let ext = &name[dot_idx..];
            let ext_utf16 = ext.encode_utf16().count();
            if ext_utf16 <= 16 && ext_utf16 < max_utf16 {
                let stem_budget = max_utf16 - ext_utf16;
                let mut truncated = truncate_to_utf16_budget(stem, stem_budget);
                let trimmed = truncated.trim_end_matches(['.', ' ']).to_string();
                truncated = if trimmed.is_empty() {
                    "_".to_string()
                } else {
                    trimmed
                };
                let candidate = format!("{truncated}{ext}");
                if is_reserved_windows_stem(&candidate) {
                    let prefixed = format!("_{candidate}");
                    if prefixed.encode_utf16().count() <= max_utf16 {
                        return Some(prefixed);
                    }
                    return None;
                }
                return Some(candidate);
            }
        }
    }

    let mut truncated = truncate_to_utf16_budget(name, max_utf16);
    let trimmed = truncated.trim_end_matches(['.', ' ']).to_string();
    truncated = if trimmed.is_empty() {
        "download".to_string()
    } else {
        trimmed
    };
    if truncated.encode_utf16().count() <= max_utf16 {
        Some(truncated)
    } else {
        None
    }
}

pub fn sanitize_filename(raw: &str) -> String {
    let stripped = strip_bidi_and_controls(raw);
    let normalized: String = stripped.nfc().collect();

    let mut replaced = String::with_capacity(normalized.len());
    let mut prev_space = false;
    for ch in normalized.chars() {
        if is_invalid_windows_char(ch) {
            replaced.push('_');
            prev_space = false;
        } else if ch.is_whitespace() {
            if !prev_space {
                replaced.push(' ');
                prev_space = true;
            }
        } else {
            replaced.push(ch);
            prev_space = false;
        }
    }

    let trimmed = replaced.trim().trim_end_matches(['.', ' ']);
    let base = if trimmed.is_empty() || trimmed.chars().all(|c| c == '.') {
        "download".to_string()
    } else if is_reserved_windows_stem(trimmed) {
        format!("_{trimmed}")
    } else {
        trimmed.to_string()
    };

    cap_filename_utf16(&base, MAX_FILENAME_UTF16).unwrap_or_else(|| "download".to_string())
}

pub fn build_safe_output_path(
    base_dir: &Path,
    raw_filename: &str,
) -> Result<PathBuf, SecurityError> {
    let sanitized = sanitize_filename(raw_filename);
    let base_str = base_dir.to_string_lossy();
    let base_utf16 = base_str.encode_utf16().count();
    let sep_utf16 = usize::from(!base_str.ends_with(['\\', '/']));
    let used = base_utf16 + sep_utf16;

    if used >= MAX_FULL_PATH_UTF16 {
        return Err(SecurityError::PathTooLong(base_dir.display().to_string()));
    }

    let budget = (MAX_FULL_PATH_UTF16 - used).min(MAX_FILENAME_UTF16);
    let final_name = cap_filename_utf16(&sanitized, budget)
        .ok_or_else(|| SecurityError::PathTooLong(base_dir.display().to_string()))?;

    let full_path = base_dir.join(final_name);
    if full_path.to_string_lossy().encode_utf16().count() > MAX_FULL_PATH_UTF16 {
        return Err(SecurityError::PathTooLong(full_path.display().to_string()));
    }
    Ok(full_path)
}
