use std::collections::BTreeMap;

use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

use crate::security::SecurityError;

const SENSITIVE_HEADERS: &[&str] = &[
    "cookie",
    "set-cookie",
    "authorization",
    "proxy-authorization",
    "x-api-key",
    "x-auth-token",
];

pub fn protect_secret(plaintext: &[u8]) -> Result<Vec<u8>, SecurityError> {
    let len = u32::try_from(plaintext.len())
        .map_err(|_| SecurityError::Dpapi("plaintext exceeds u32 length".to_string()))?;
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: if plaintext.is_empty() {
            std::ptr::null_mut()
        } else {
            plaintext.as_ptr().cast_mut()
        },
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();

    // SAFETY: in_blob points to valid slice memory for the call duration, and out_blob is freed via LocalFree.
    unsafe {
        CryptProtectData(
            &in_blob,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| SecurityError::Dpapi(format!("CryptProtectData failed: {e}")))?;

        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let out = slice.to_vec();
        let _ = LocalFree(HLOCAL(out_blob.pbData.cast()));
        Ok(out)
    }
}

pub fn unprotect_secret(ciphertext: &[u8]) -> Result<Vec<u8>, SecurityError> {
    if ciphertext.is_empty() {
        return Err(SecurityError::Dpapi("empty DPAPI ciphertext".to_string()));
    }
    let len = u32::try_from(ciphertext.len())
        .map_err(|_| SecurityError::Dpapi("ciphertext exceeds u32 length".to_string()))?;
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: ciphertext.as_ptr().cast_mut(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();

    // SAFETY: in_blob points to valid slice memory, and out_blob is wiped and freed via LocalFree.
    unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| SecurityError::Dpapi(format!("CryptUnprotectData failed: {e}")))?;

        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let out = slice.to_vec();
        std::ptr::write_bytes(out_blob.pbData, 0, out_blob.cbData as usize);
        let _ = LocalFree(HLOCAL(out_blob.pbData.cast()));
        Ok(out)
    }
}

pub fn is_sensitive_header(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    SENSITIVE_HEADERS.contains(&lower.as_str())
}

pub fn redact_headers_for_log(headers: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    headers
        .iter()
        .map(|(k, v)| {
            let masked = if is_sensitive_header(k) {
                "[REDACTED]".to_string()
            } else {
                v.clone()
            };
            (k.clone(), masked)
        })
        .collect()
}

fn find_next_header_boundary(rest: &str) -> usize {
    let mut best = rest.find(['\r', '\n']).unwrap_or(rest.len());
    let lower = rest.to_ascii_lowercase();
    for header in SENSITIVE_HEADERS {
        let pattern = format!("{header}:");
        let mut search_from = 0usize;
        while let Some(rel_idx) = lower[search_from..].find(&pattern) {
            let idx = search_from + rel_idx;
            let preceded_by_boundary = idx == 0
                || rest[..idx]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_whitespace() || c == ';');
            if preceded_by_boundary && idx < best {
                best = idx;
                break;
            }
            search_from = idx + pattern.len();
        }
    }
    best
}

pub fn redact_log_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut pos = 0usize;

    while pos < line.len() {
        let lower_tail = line[pos..].to_ascii_lowercase();
        let mut next_hit: Option<(usize, usize)> = None;

        for header in SENSITIVE_HEADERS {
            let pattern = format!("{header}:");
            if let Some(idx) = lower_tail.find(&pattern) {
                let abs = pos + idx;
                let preceded_by_boundary = abs == 0
                    || line[..abs]
                        .chars()
                        .next_back()
                        .is_some_and(|c| !c.is_ascii_alphanumeric() && c != '-');
                if preceded_by_boundary && next_hit.is_none_or(|(best_abs, _)| abs < best_abs) {
                    next_hit = Some((abs, pattern.len()));
                }
            }
        }

        let Some((hit_start, pat_len)) = next_hit else {
            out.push_str(&line[pos..]);
            break;
        };

        let header_end = hit_start + pat_len;
        out.push_str(&line[pos..header_end]);
        out.push_str(" [REDACTED]");

        let mut val_start = header_end;
        while let Some(ch) = line[val_start..].chars().next() {
            if ch == ' ' || ch == '\t' {
                val_start += ch.len_utf8();
            } else {
                break;
            }
        }

        let boundary_rel = find_next_header_boundary(&line[val_start..]);
        let val_end = val_start + boundary_rel;
        if val_end < line.len() && !line[val_end..].starts_with(['\r', '\n']) {
            out.push(' ');
        }
        pos = val_end;
    }

    out
}
