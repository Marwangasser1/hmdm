use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT_ENCODING, RANGE};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zip::ZipArchive;

use crate::content_safety::{check_masquerading_filename, check_url_safety, ContentSafetyDecision};
use crate::http_engine::{parse_content_range, part_path_for};
use crate::motw::apply_mark_of_the_web;
use crate::proxy::{redact_proxy_secrets, ProxyConfig};
use crate::sanitize::{sanitize_filename, strip_bidi_and_controls, MAX_FULL_PATH_UTF16};
use crate::security::validate_download_url;
use crate::tools::{build_platform_http_client_with_options, HttpClientOptions};

pub const MAX_CENTRAL_DIR_BYTES: u64 = 16 * 1024 * 1024;
const INITIAL_TAIL_WINDOW_BYTES: u64 = 4_096;
const MAX_EOCD_TAIL_WINDOW_BYTES: u64 = 65_557;
const INITIAL_LFH_PREFETCH_BYTES: u64 = 30 + 512;
const IN_MEMORY_DEFLATE_LIMIT: u64 = 8 * 1024 * 1024;
const MAX_UNCOMPRESSED_ENTRY_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const ZIP_BOMB_MIN_UNCOMPRESSED_FOR_RATIO: u64 = 100 * 1024 * 1024;
const ZIP_BOMB_MAX_RATIO: u64 = 1_000;

const SIG_EOCD: u32 = 0x0605_4b50;
const SIG_ZIP64_EOCD_LOCATOR: u32 = 0x0706_4b50;
const SIG_ZIP64_EOCD: u32 = 0x0606_4b50;
const SIG_CENTRAL_DIR: u32 = 0x0201_4b50;
const SIG_LOCAL_FILE_HEADER: u32 = 0x0403_4b50;

const COMPRESSION_STORE: u16 = 0;
const COMPRESSION_DEFLATE: u16 = 8;

const GP_FLAG_ENCRYPTED: u16 = 0x0001;
const GP_FLAG_UTF8: u16 = 0x0800;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ZipPreviewEntry {
    pub index: usize,
    pub raw_name: String,
    pub safe_relative_path: String,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub compression_method: u16,
    pub crc32: u32,
    pub local_header_offset: u64,
    pub is_dir: bool,
    pub is_encrypted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ZipPreviewResult {
    pub url: String,
    pub total_archive_bytes: u64,
    pub entry_count: usize,
    pub bytes_fetched_for_preview: u64,
    pub entries: Vec<ZipPreviewEntry>,
}

#[derive(Debug, Error)]
pub enum ZipPreviewError {
    #[error("Invalid or disallowed ZIP URL: {0}")]
    InvalidUrl(String),
    #[error("Remote server does not support HTTP Range requests")]
    RangeNotSupported,
    #[error("Remote resource is not a valid ZIP archive: {0}")]
    NotAZipArchive(String),
    #[error("ZIP64 structure is unsupported or corrupt: {0}")]
    Zip64UnsupportedOrCorrupt(String),
    #[error("ZIP entry not found: {0}")]
    EntryNotFound(String),
    #[error("Encrypted ZIP entries are not supported: {0}")]
    EncryptedEntryUnsupported(String),
    #[error("Unsupported ZIP compression method: {0}")]
    UnsupportedCompressionMethod(u16),
    #[error("CRC32 mismatch for '{entry}': expected {expected:#010x}, got {actual:#010x}")]
    CrcMismatch {
        entry: String,
        expected: u32,
        actual: u32,
    },
    #[error("Unsafe ZIP entry path rejected: {0}")]
    UnsafeEntryPath(String),
    #[error("ZIP archive or Central Directory exceeds safety limit: {0}")]
    ArchiveTooLarge(String),
    #[error("Blocked by Content Safety Shield: {0}")]
    ContentSafetyBlocked(String),
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

fn format_content_safety_error(decision: &ContentSafetyDecision) -> String {
    let en = decision
        .user_message_en
        .as_deref()
        .unwrap_or("Blocked by HMDM Content Safety Shield.");
    let ar = decision
        .user_message_ar
        .as_deref()
        .unwrap_or("تم الحظر بواسطة درع الأمان المدمج في HMDM.");
    format!("{en} | {ar}")
}

fn header_referer(headers: &BTreeMap<String, String>) -> Option<&str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
        .map(|(_, v)| v.as_str())
}

fn enforce_zip_url_safety(
    url: &str,
    referrer_url: Option<&str>,
    headers: &BTreeMap<String, String>,
) -> Result<(), ZipPreviewError> {
    let hdr_ref = header_referer(headers);
    let decision = check_url_safety(url, None, referrer_url.or(hdr_ref));
    if decision.blocked {
        return Err(ZipPreviewError::ContentSafetyBlocked(
            format_content_safety_error(&decision),
        ));
    }
    if let (Some(explicit_ref), Some(header_ref)) = (referrer_url, hdr_ref) {
        if explicit_ref != header_ref {
            let second = check_url_safety(url, None, Some(header_ref));
            if second.blocked {
                return Err(ZipPreviewError::ContentSafetyBlocked(
                    format_content_safety_error(&second),
                ));
            }
        }
    }
    Ok(())
}

fn enforce_zip_entry_filename_safety(
    entry: &ZipPreviewEntry,
    output_path: &Path,
) -> Result<(), ZipPreviewError> {
    for candidate in [
        Some(entry.raw_name.as_str()),
        entry.safe_relative_path.rsplit('/').next(),
        output_path.file_name().and_then(|n| n.to_str()),
    ]
    .into_iter()
    .flatten()
    {
        let decision = check_masquerading_filename(candidate);
        if decision.blocked {
            return Err(ZipPreviewError::ContentSafetyBlocked(
                format_content_safety_error(&decision),
            ));
        }
    }
    Ok(())
}

fn is_loopback_host(host: &str) -> bool {
    let trimmed = host.trim().trim_matches(['[', ']']).to_ascii_lowercase();
    if trimmed == "localhost" || trimmed.ends_with(".localhost") {
        return true;
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return ip.is_loopback() || ip.is_unspecified();
    }
    false
}

fn validate_zip_url(
    raw: &str,
    allow_insecure_loopback: bool,
) -> Result<reqwest::Url, ZipPreviewError> {
    let parsed =
        validate_download_url(raw).map_err(|e| ZipPreviewError::InvalidUrl(e.to_string()))?;
    let is_disallowed_loopback = parsed.scheme().eq_ignore_ascii_case("http")
        && !allow_insecure_loopback
        && parsed.host_str().is_some_and(is_loopback_host);
    if is_disallowed_loopback {
        return Err(ZipPreviewError::InvalidUrl(format!(
            "loopback HTTP URL rejected when allow_insecure_loopback is false: {raw}"
        )));
    }
    Ok(parsed)
}

fn has_windows_drive_prefix(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Validates a ZIP entry path against Zip Slip traversal, absolute paths, and Windows drive
/// prefixes, then sanitizes every path component with `crate::sanitize::sanitize_filename`.
pub fn sanitize_zip_entry_path(raw: &str) -> Result<String, ZipPreviewError> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(ZipPreviewError::UnsafeEntryPath(raw.to_string()));
    }

    let stripped_full = strip_bidi_and_controls(raw);
    if raw.starts_with(['/', '\\'])
        || stripped_full.starts_with(['/', '\\'])
        || has_windows_drive_prefix(raw)
        || has_windows_drive_prefix(&stripped_full)
    {
        return Err(ZipPreviewError::UnsafeEntryPath(raw.to_string()));
    }

    let trimmed = raw.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return Err(ZipPreviewError::UnsafeEntryPath(raw.to_string()));
    }

    let mut clean_segments = Vec::new();
    for seg in trimmed.split(['/', '\\']) {
        let seg_stripped = strip_bidi_and_controls(seg);
        if seg == ".."
            || seg_stripped == ".."
            || has_windows_drive_prefix(seg)
            || has_windows_drive_prefix(&seg_stripped)
        {
            return Err(ZipPreviewError::UnsafeEntryPath(raw.to_string()));
        }
        if seg.is_empty() || seg == "." || seg_stripped.is_empty() || seg_stripped == "." {
            continue;
        }
        let sanitized = sanitize_filename(seg);
        if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
            return Err(ZipPreviewError::UnsafeEntryPath(raw.to_string()));
        }
        clean_segments.push(sanitized);
    }

    if clean_segments.is_empty() {
        return Err(ZipPreviewError::UnsafeEntryPath(raw.to_string()));
    }

    let joined = clean_segments.join("/");
    if joined.encode_utf16().count() > MAX_FULL_PATH_UTF16 {
        return Err(ZipPreviewError::UnsafeEntryPath(raw.to_string()));
    }
    Ok(joined)
}

fn build_range_headers(headers: &BTreeMap<String, String>, range_value: &str) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (k, v) in headers {
        let lower = k.trim().to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "range" | "host" | "content-length" | "accept-encoding"
        ) {
            continue;
        }
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.trim().as_bytes()),
            HeaderValue::from_str(v.trim()),
        ) {
            map.insert(name, val);
        }
    }
    map.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    if let Ok(val) = HeaderValue::from_str(range_value) {
        map.insert(RANGE, val);
    }
    map
}

fn header_str<'a>(headers: &'a HeaderMap, key: &str) -> Option<&'a str> {
    headers.get(key).and_then(|v| v.to_str().ok())
}

struct RangeResponseMeta {
    final_url: String,
    start: u64,
    end: u64,
    total: u64,
}

#[allow(clippy::too_many_arguments)]
async fn send_range_request(
    client: &reqwest::Client,
    url: &str,
    headers: &BTreeMap<String, String>,
    start: u64,
    end: u64,
    referrer_url: Option<&str>,
    allow_insecure_loopback: bool,
    proxy_cfg: Option<&ProxyConfig>,
) -> Result<(reqwest::Response, RangeResponseMeta), ZipPreviewError> {
    let range_hdr = format!("bytes={start}-{end}");
    let header_map = build_range_headers(headers, &range_hdr);
    let resp = client
        .get(url)
        .headers(header_map)
        .send()
        .await
        .map_err(|e| {
            ZipPreviewError::Http(redact_proxy_secrets(
                &format!("request failed for {url}: {e}"),
                proxy_cfg,
            ))
        })?;

    let final_url = resp.url().as_str().to_string();
    validate_zip_url(&final_url, allow_insecure_loopback)?;
    enforce_zip_url_safety(&final_url, referrer_url, headers)?;

    let status = resp.status();
    if status != StatusCode::PARTIAL_CONTENT {
        if status.is_success() {
            return Err(ZipPreviewError::RangeNotSupported);
        }
        return Err(ZipPreviewError::Http(redact_proxy_secrets(
            &format!("HTTP {status} for Range {range_hdr}"),
            proxy_cfg,
        )));
    }

    if let Some(enc) = header_str(resp.headers(), "content-encoding") {
        let trimmed = enc.trim();
        if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("identity") {
            return Err(ZipPreviewError::RangeNotSupported);
        }
    }

    let cr =
        header_str(resp.headers(), "content-range").ok_or(ZipPreviewError::RangeNotSupported)?;
    let (actual_start, actual_end, total_opt) =
        parse_content_range(cr).ok_or(ZipPreviewError::RangeNotSupported)?;
    let total = total_opt.ok_or(ZipPreviewError::RangeNotSupported)?;
    if actual_start != start {
        return Err(ZipPreviewError::Http(redact_proxy_secrets(
            &format!("server returned Content-Range start {actual_start}, expected {start}"),
            proxy_cfg,
        )));
    }

    Ok((
        resp,
        RangeResponseMeta {
            final_url,
            start: actual_start,
            end: actual_end,
            total,
        },
    ))
}

#[allow(clippy::too_many_arguments)]
async fn fetch_range_bytes(
    client: &reqwest::Client,
    url: &str,
    headers: &BTreeMap<String, String>,
    start: u64,
    end: u64,
    max_allowed_bytes: u64,
    referrer_url: Option<&str>,
    allow_insecure_loopback: bool,
    proxy_cfg: Option<&ProxyConfig>,
) -> Result<(Vec<u8>, RangeResponseMeta), ZipPreviewError> {
    let (mut resp, meta) = send_range_request(
        client,
        url,
        headers,
        start,
        end,
        referrer_url,
        allow_insecure_loopback,
        proxy_cfg,
    )
    .await?;
    let expected_len = meta.end.saturating_sub(meta.start).saturating_add(1);
    if expected_len > max_allowed_bytes {
        return Err(ZipPreviewError::ArchiveTooLarge(format!(
            "range response {expected_len} bytes exceeds limit {max_allowed_bytes}"
        )));
    }

    let mut buf = Vec::with_capacity(usize::try_from(expected_len).unwrap_or(0));
    while let Some(chunk) = resp.chunk().await.map_err(|e| {
        ZipPreviewError::Http(redact_proxy_secrets(
            &format!("stream read error: {e}"),
            proxy_cfg,
        ))
    })? {
        if (buf.len() as u64).saturating_add(chunk.len() as u64) > max_allowed_bytes {
            return Err(ZipPreviewError::ArchiveTooLarge(format!(
                "range body exceeded safety limit {max_allowed_bytes} bytes"
            )));
        }
        buf.extend_from_slice(&chunk);
    }

    Ok((buf, meta))
}

fn read_u16_le(buf: &[u8], offset: usize) -> Option<u16> {
    let slice = buf.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(buf: &[u8], offset: usize) -> Option<u32> {
    let slice = buf.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64_le(buf: &[u8], offset: usize) -> Option<u64> {
    let slice = buf.get(offset..offset + 8)?;
    Some(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

#[derive(Debug, Clone, Copy)]
struct ParsedEocd {
    eocd_pos_in_tail: usize,
    disk_num: u16,
    cd_start_disk: u16,
    entries_on_disk: u16,
    total_entries: u16,
    cd_size: u32,
    cd_offset: u32,
}

impl ParsedEocd {
    fn has_zip64_sentinels(&self) -> bool {
        self.disk_num == 0xFFFF
            || self.cd_start_disk == 0xFFFF
            || self.entries_on_disk == 0xFFFF
            || self.total_entries == 0xFFFF
            || self.cd_size == 0xFFFF_FFFF
            || self.cd_offset == 0xFFFF_FFFF
    }
}

fn find_eocd_in_tail(tail: &[u8]) -> Option<ParsedEocd> {
    if tail.len() < 22 {
        return None;
    }
    let max_start = tail.len() - 22;
    for pos in (0..=max_start).rev() {
        if read_u32_le(tail, pos) == Some(SIG_EOCD) {
            let comment_len = read_u16_le(tail, pos + 20)? as usize;
            if pos + 22 + comment_len == tail.len() {
                return Some(ParsedEocd {
                    eocd_pos_in_tail: pos,
                    disk_num: read_u16_le(tail, pos + 4)?,
                    cd_start_disk: read_u16_le(tail, pos + 6)?,
                    entries_on_disk: read_u16_le(tail, pos + 8)?,
                    total_entries: read_u16_le(tail, pos + 10)?,
                    cd_size: read_u32_le(tail, pos + 12)?,
                    cd_offset: read_u32_le(tail, pos + 16)?,
                });
            }
        }
    }
    None
}

struct RemoteArchiveTail<'a> {
    client: &'a reqwest::Client,
    url: &'a str,
    headers: &'a BTreeMap<String, String>,
    allow_insecure_loopback: bool,
    proxy_cfg: Option<&'a ProxyConfig>,
    tail_start: u64,
    tail_buf: Vec<u8>,
    bytes_fetched: u64,
}

impl<'a> RemoteArchiveTail<'a> {
    async fn read_slice(
        &mut self,
        offset: u64,
        len: u64,
        max_allowed_bytes: u64,
    ) -> Result<Vec<u8>, ZipPreviewError> {
        if len == 0 {
            return Ok(Vec::new());
        }
        if len > max_allowed_bytes {
            return Err(ZipPreviewError::ArchiveTooLarge(format!(
                "requested slice {len} bytes exceeds limit {max_allowed_bytes}"
            )));
        }
        let end_exclusive = offset
            .checked_add(len)
            .ok_or_else(|| ZipPreviewError::NotAZipArchive("offset overflow".to_string()))?;
        let tail_end = self.tail_start.saturating_add(self.tail_buf.len() as u64);

        if offset >= self.tail_start && end_exclusive <= tail_end {
            let local_start = usize::try_from(offset - self.tail_start).map_err(|_| {
                ZipPreviewError::NotAZipArchive("slice offset overflow".to_string())
            })?;
            let local_len = usize::try_from(len).map_err(|_| {
                ZipPreviewError::ArchiveTooLarge("slice length overflow".to_string())
            })?;
            return Ok(self.tail_buf[local_start..local_start + local_len].to_vec());
        }

        if offset < self.tail_start && end_exclusive > self.tail_start && end_exclusive <= tail_end
        {
            let missing_len = self.tail_start - offset;
            let (mut prefix, _) = fetch_range_bytes(
                self.client,
                self.url,
                self.headers,
                offset,
                self.tail_start - 1,
                max_allowed_bytes,
                None,
                self.allow_insecure_loopback,
                self.proxy_cfg,
            )
            .await?;
            self.bytes_fetched = self.bytes_fetched.saturating_add(prefix.len() as u64);
            if prefix.len() as u64 != missing_len {
                return Err(ZipPreviewError::NotAZipArchive(format!(
                    "short range read: expected {missing_len} bytes, got {}",
                    prefix.len()
                )));
            }
            let overlap_len = usize::try_from(end_exclusive - self.tail_start)
                .map_err(|_| ZipPreviewError::ArchiveTooLarge("overlap overflow".to_string()))?;
            prefix.extend_from_slice(&self.tail_buf[..overlap_len]);
            return Ok(prefix);
        }

        let (buf, _) = fetch_range_bytes(
            self.client,
            self.url,
            self.headers,
            offset,
            end_exclusive - 1,
            max_allowed_bytes,
            None,
            self.allow_insecure_loopback,
            self.proxy_cfg,
        )
        .await?;
        self.bytes_fetched = self.bytes_fetched.saturating_add(buf.len() as u64);
        if buf.len() as u64 != len {
            return Err(ZipPreviewError::NotAZipArchive(format!(
                "short range read: expected {len} bytes, got {}",
                buf.len()
            )));
        }
        Ok(buf)
    }
}

fn decode_cp437_fallback(bytes: &[u8]) -> String {
    // Minimal CP437 table for high bytes (0x80..=0xFF) when GP bit 11 (UTF-8) is unset
    // and the raw entry name is not valid UTF-8.
    const HIGH: [char; 128] = [
        'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ',
        'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú',
        'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡',
        '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟',
        '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘',
        '┌', '█', '▄', '▌', '▐', '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ',
        '∞', 'φ', 'ε', '∩', '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²',
        '■', '\u{00A0}',
    ];
    bytes
        .iter()
        .map(|&b| {
            if b < 0x80 {
                b as char
            } else {
                HIGH[(b - 0x80) as usize]
            }
        })
        .collect()
}

fn decode_entry_name(bytes: &[u8], is_utf8: bool) -> String {
    if is_utf8 {
        String::from_utf8_lossy(bytes).into_owned()
    } else if let Ok(valid) = std::str::from_utf8(bytes) {
        valid.to_string()
    } else {
        decode_cp437_fallback(bytes)
    }
}

fn parse_central_directory_entries(
    cd_bytes: &[u8],
    expected_entries: u64,
) -> Result<Vec<ZipPreviewEntry>, ZipPreviewError> {
    let mut cursor = 0usize;
    let mut entries = Vec::with_capacity(usize::try_from(expected_entries).unwrap_or(0).min(4096));
    let mut idx = 0usize;

    while cursor < cd_bytes.len() {
        if cd_bytes.len() - cursor < 46 {
            return Err(ZipPreviewError::NotAZipArchive(
                "truncated Central Directory header".to_string(),
            ));
        }
        let sig = read_u32_le(cd_bytes, cursor).unwrap_or(0);
        if sig != SIG_CENTRAL_DIR {
            return Err(ZipPreviewError::NotAZipArchive(format!(
                "invalid Central Directory signature {sig:#010x} at offset {cursor}"
            )));
        }

        let gp_flags = read_u16_le(cd_bytes, cursor + 8).unwrap_or(0);
        let compression_method = read_u16_le(cd_bytes, cursor + 10).unwrap_or(0);
        let crc32 = read_u32_le(cd_bytes, cursor + 16).unwrap_or(0);
        let comp_32 = read_u32_le(cd_bytes, cursor + 20).unwrap_or(0);
        let uncomp_32 = read_u32_le(cd_bytes, cursor + 24).unwrap_or(0);
        let fname_len = read_u16_le(cd_bytes, cursor + 28).unwrap_or(0) as usize;
        let extra_len = read_u16_le(cd_bytes, cursor + 30).unwrap_or(0) as usize;
        let comment_len = read_u16_le(cd_bytes, cursor + 32).unwrap_or(0) as usize;
        let lfh_offset_32 = read_u32_le(cd_bytes, cursor + 42).unwrap_or(0);

        let header_end = cursor
            .checked_add(46)
            .and_then(|v| v.checked_add(fname_len))
            .and_then(|v| v.checked_add(extra_len))
            .and_then(|v| v.checked_add(comment_len))
            .ok_or_else(|| {
                ZipPreviewError::NotAZipArchive("Central Directory length overflow".to_string())
            })?;
        if header_end > cd_bytes.len() {
            return Err(ZipPreviewError::NotAZipArchive(
                "Central Directory entry extends past Central Directory end".to_string(),
            ));
        }

        let name_slice = &cd_bytes[cursor + 46..cursor + 46 + fname_len];
        let extra_slice = &cd_bytes[cursor + 46 + fname_len..cursor + 46 + fname_len + extra_len];

        let mut uncompressed_size = u64::from(uncomp_32);
        let mut compressed_size = u64::from(comp_32);
        let mut local_header_offset = u64::from(lfh_offset_32);
        let mut is_encrypted = (gp_flags & GP_FLAG_ENCRYPTED) != 0;

        let needs_zip64_uncomp = uncomp_32 == 0xFFFF_FFFF;
        let needs_zip64_comp = comp_32 == 0xFFFF_FFFF;
        let needs_zip64_offset = lfh_offset_32 == 0xFFFF_FFFF;
        let mut found_zip64_extra = false;

        let mut ex_pos = 0usize;
        while ex_pos + 4 <= extra_slice.len() {
            let header_id = read_u16_le(extra_slice, ex_pos).unwrap_or(0);
            let data_size = read_u16_le(extra_slice, ex_pos + 2).unwrap_or(0) as usize;
            let data_start = ex_pos + 4;
            let data_end = data_start.saturating_add(data_size);
            if data_end > extra_slice.len() {
                break;
            }
            let data = &extra_slice[data_start..data_end];
            if header_id == 0x0001 {
                found_zip64_extra = true;
                let mut zpos = 0usize;
                if needs_zip64_uncomp {
                    uncompressed_size = read_u64_le(data, zpos).ok_or_else(|| {
                        ZipPreviewError::Zip64UnsupportedOrCorrupt(
                            "truncated ZIP64 extra uncompressed size".to_string(),
                        )
                    })?;
                    zpos += 8;
                }
                if needs_zip64_comp {
                    compressed_size = read_u64_le(data, zpos).ok_or_else(|| {
                        ZipPreviewError::Zip64UnsupportedOrCorrupt(
                            "truncated ZIP64 extra compressed size".to_string(),
                        )
                    })?;
                    zpos += 8;
                }
                if needs_zip64_offset {
                    local_header_offset = read_u64_le(data, zpos).ok_or_else(|| {
                        ZipPreviewError::Zip64UnsupportedOrCorrupt(
                            "truncated ZIP64 extra local header offset".to_string(),
                        )
                    })?;
                }
            } else if header_id == 0x9901 {
                // WinZip AES encryption extra field
                is_encrypted = true;
            }
            ex_pos = data_end;
        }

        if (needs_zip64_uncomp || needs_zip64_comp || needs_zip64_offset) && !found_zip64_extra {
            return Err(ZipPreviewError::Zip64UnsupportedOrCorrupt(
                "Central Directory entry uses 0xFFFFFFFF sentinel without ZIP64 extra field"
                    .to_string(),
            ));
        }

        let is_utf8 = (gp_flags & GP_FLAG_UTF8) != 0;
        let raw_name = decode_entry_name(name_slice, is_utf8);
        let is_dir = raw_name.ends_with('/') || raw_name.ends_with('\\');
        let safe_relative_path = sanitize_zip_entry_path(&raw_name)?;

        entries.push(ZipPreviewEntry {
            index: idx,
            raw_name,
            safe_relative_path,
            compressed_size,
            uncompressed_size,
            compression_method,
            crc32,
            local_header_offset,
            is_dir,
            is_encrypted,
        });

        idx += 1;
        cursor = header_end;
    }

    if expected_entries > 0 && entries.len() as u64 != expected_entries {
        return Err(ZipPreviewError::NotAZipArchive(format!(
            "Central Directory entry count mismatch: EOCD declared {expected_entries}, parsed {}",
            entries.len()
        )));
    }

    Ok(entries)
}

pub async fn preview_remote_zip(
    url: &str,
    headers: &BTreeMap<String, String>,
    allow_insecure_loopback: bool,
) -> Result<ZipPreviewResult, ZipPreviewError> {
    preview_remote_zip_with_options(
        url,
        headers,
        allow_insecure_loopback,
        &HttpClientOptions::default(),
    )
    .await
}

pub async fn preview_remote_zip_with_options(
    url: &str,
    headers: &BTreeMap<String, String>,
    allow_insecure_loopback: bool,
    client_opts: &HttpClientOptions,
) -> Result<ZipPreviewResult, ZipPreviewError> {
    let validated = validate_zip_url(url, allow_insecure_loopback)?;
    enforce_zip_url_safety(validated.as_str(), None, headers)?;

    let proxy_cfg = client_opts.proxy.as_ref();
    let client = build_platform_http_client_with_options(client_opts).map_err(|e| {
        ZipPreviewError::Http(redact_proxy_secrets(
            &format!("HTTP client init failed: {e}"),
            proxy_cfg,
        ))
    })?;

    // Step 1: Probe total size & Range support with `bytes=0-0`.
    let (probe_bytes, probe_meta) = fetch_range_bytes(
        &client,
        validated.as_str(),
        headers,
        0,
        0,
        1024,
        None,
        allow_insecure_loopback,
        proxy_cfg,
    )
    .await?;
    let mut bytes_fetched = probe_bytes.len() as u64;
    let total_archive_bytes = probe_meta.total;
    let final_url = probe_meta.final_url;
    enforce_zip_url_safety(&final_url, None, headers)?;

    if total_archive_bytes < 22 {
        return Err(ZipPreviewError::NotAZipArchive(format!(
            "archive is {total_archive_bytes} bytes, smaller than 22-byte ZIP EOCD"
        )));
    }

    // Step 2: Adaptive tail fetch — start with 4 KiB (keeps preview well under 32 KB for
    // standard archives), expanding up to the full 65,557-byte EOCD window only if needed.
    let initial_len = total_archive_bytes.min(INITIAL_TAIL_WINDOW_BYTES);
    let mut tail_start = total_archive_bytes - initial_len;
    let (mut tail_buf, _) = fetch_range_bytes(
        &client,
        &final_url,
        headers,
        tail_start,
        total_archive_bytes - 1,
        MAX_EOCD_TAIL_WINDOW_BYTES,
        None,
        allow_insecure_loopback,
        proxy_cfg,
    )
    .await?;
    bytes_fetched = bytes_fetched.saturating_add(tail_buf.len() as u64);

    let eocd = match find_eocd_in_tail(&tail_buf) {
        Some(found) => found,
        None => {
            let max_tail_len = total_archive_bytes.min(MAX_EOCD_TAIL_WINDOW_BYTES);
            let full_tail_start = total_archive_bytes - max_tail_len;
            if full_tail_start < tail_start {
                let (mut prefix, _) = fetch_range_bytes(
                    &client,
                    &final_url,
                    headers,
                    full_tail_start,
                    tail_start - 1,
                    MAX_EOCD_TAIL_WINDOW_BYTES,
                    None,
                    allow_insecure_loopback,
                    proxy_cfg,
                )
                .await?;
                bytes_fetched = bytes_fetched.saturating_add(prefix.len() as u64);
                prefix.extend_from_slice(&tail_buf);
                tail_buf = prefix;
                tail_start = full_tail_start;
            }
            find_eocd_in_tail(&tail_buf).ok_or_else(|| {
                ZipPreviewError::NotAZipArchive(
                    "ZIP End of Central Directory (EOCD) signature not found".to_string(),
                )
            })?
        }
    };

    let mut archive_tail = RemoteArchiveTail {
        client: &client,
        url: &final_url,
        headers,
        allow_insecure_loopback,
        proxy_cfg,
        tail_start,
        tail_buf,
        bytes_fetched,
    };

    let eocd_file_offset = archive_tail
        .tail_start
        .saturating_add(eocd.eocd_pos_in_tail as u64);

    // Step 3: Resolve ZIP64 EOCD Locator + ZIP64 EOCD if present or required by sentinels.
    let mut total_entries = u64::from(eocd.total_entries);
    let mut cd_size = u64::from(eocd.cd_size);
    let mut cd_offset = u64::from(eocd.cd_offset);
    let mut used_zip64 = false;

    if eocd_file_offset >= 20 {
        let locator_offset = eocd_file_offset - 20;
        let locator_bytes = archive_tail.read_slice(locator_offset, 20, 64).await?;

        if read_u32_le(&locator_bytes, 0) == Some(SIG_ZIP64_EOCD_LOCATOR) {
            let zip64_eocd_disk = read_u32_le(&locator_bytes, 4).unwrap_or(0);
            let zip64_eocd_offset = read_u64_le(&locator_bytes, 8).unwrap_or(0);
            let total_disks = read_u32_le(&locator_bytes, 16).unwrap_or(0);

            if zip64_eocd_disk != 0
                || total_disks > 1
                || zip64_eocd_offset
                    .checked_add(56)
                    .is_none_or(|end| end > total_archive_bytes)
            {
                return Err(ZipPreviewError::Zip64UnsupportedOrCorrupt(
                    "invalid ZIP64 EOCD locator disk or offset".to_string(),
                ));
            }

            let z64_bytes = archive_tail.read_slice(zip64_eocd_offset, 56, 128).await?;

            if read_u32_le(&z64_bytes, 0) != Some(SIG_ZIP64_EOCD) {
                return Err(ZipPreviewError::Zip64UnsupportedOrCorrupt(
                    "missing ZIP64 EOCD signature".to_string(),
                ));
            }
            let z64_disk = read_u32_le(&z64_bytes, 16).unwrap_or(0);
            let z64_cd_disk = read_u32_le(&z64_bytes, 20).unwrap_or(0);
            if z64_disk != 0 || z64_cd_disk != 0 {
                return Err(ZipPreviewError::Zip64UnsupportedOrCorrupt(
                    "multi-disk ZIP64 archives are not supported".to_string(),
                ));
            }

            total_entries = read_u64_le(&z64_bytes, 32).ok_or_else(|| {
                ZipPreviewError::Zip64UnsupportedOrCorrupt(
                    "missing ZIP64 total entries".to_string(),
                )
            })?;
            cd_size = read_u64_le(&z64_bytes, 40).ok_or_else(|| {
                ZipPreviewError::Zip64UnsupportedOrCorrupt("missing ZIP64 CD size".to_string())
            })?;
            cd_offset = read_u64_le(&z64_bytes, 48).ok_or_else(|| {
                ZipPreviewError::Zip64UnsupportedOrCorrupt("missing ZIP64 CD offset".to_string())
            })?;
            used_zip64 = true;
        }
    }

    if !used_zip64 {
        if eocd.has_zip64_sentinels() {
            return Err(ZipPreviewError::Zip64UnsupportedOrCorrupt(
                "EOCD contains ZIP64 sentinel values without a valid ZIP64 locator".to_string(),
            ));
        }
        if eocd.disk_num != 0 || eocd.cd_start_disk != 0 {
            return Err(ZipPreviewError::NotAZipArchive(
                "multi-disk ZIP archives are not supported".to_string(),
            ));
        }
    }

    if cd_size > MAX_CENTRAL_DIR_BYTES {
        return Err(ZipPreviewError::ArchiveTooLarge(format!(
            "Central Directory size {cd_size} bytes exceeds {} MiB safety limit",
            MAX_CENTRAL_DIR_BYTES / (1024 * 1024)
        )));
    }
    if cd_offset
        .checked_add(cd_size)
        .is_none_or(|end| end > total_archive_bytes)
    {
        return Err(ZipPreviewError::NotAZipArchive(
            "Central Directory range falls outside archive bounds".to_string(),
        ));
    }

    // Step 4: Fetch ONLY the Central Directory bytes not already present in `tail_buf`.
    let cd_bytes = archive_tail
        .read_slice(cd_offset, cd_size, MAX_CENTRAL_DIR_BYTES)
        .await?;
    let total_fetched = archive_tail.bytes_fetched;

    let entries = parse_central_directory_entries(&cd_bytes, total_entries)?;
    Ok(ZipPreviewResult {
        url: final_url,
        total_archive_bytes,
        entry_count: entries.len(),
        bytes_fetched_for_preview: total_fetched,
        entries,
    })
}

fn crc32_table() -> &'static [u32; 256] {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                if (c & 1) != 0 {
                    c = (c >> 1) ^ 0xEDB8_8320;
                } else {
                    c >>= 1;
                }
            }
            *slot = c;
        }
        t
    })
}

struct Crc32Hasher {
    state: u32,
}

impl Crc32Hasher {
    fn new() -> Self {
        Self { state: 0xFFFF_FFFF }
    }

    fn update(&mut self, data: &[u8]) {
        let table = crc32_table();
        let mut crc = self.state;
        for &b in data {
            let idx = ((crc ^ u32::from(b)) & 0xFF) as usize;
            crc = (crc >> 8) ^ table[idx];
        }
        self.state = crc;
    }

    fn finalize(&self) -> u32 {
        !self.state
    }
}

/// Virtual single-entry ZIP wrapper around a compressed payload `Read + Seek` so we can reuse
/// `zip::ZipArchive` (with its existing `deflate` feature) for streaming decompression without
/// adding any new external crate dependencies.
struct SingleEntryZipView<R> {
    prefix: Vec<u8>,
    payload: R,
    payload_len: u64,
    suffix: Vec<u8>,
    pos: u64,
}

impl<R: Read + Seek> SingleEntryZipView<R> {
    fn new(payload: R, entry: &ZipPreviewEntry) -> Self {
        let name = b"e";
        let needs_zip64 =
            entry.compressed_size >= 0xFFFF_FFFF || entry.uncompressed_size >= 0xFFFF_FFFF;

        let mut lfh_extra = Vec::new();
        if needs_zip64 {
            lfh_extra.extend_from_slice(&0x0001u16.to_le_bytes());
            lfh_extra.extend_from_slice(&16u16.to_le_bytes());
            lfh_extra.extend_from_slice(&entry.uncompressed_size.to_le_bytes());
            lfh_extra.extend_from_slice(&entry.compressed_size.to_le_bytes());
        }

        let comp_32 = if needs_zip64 {
            0xFFFF_FFFFu32
        } else {
            entry.compressed_size as u32
        };
        let uncomp_32 = if needs_zip64 {
            0xFFFF_FFFFu32
        } else {
            entry.uncompressed_size as u32
        };
        let version: u16 = if needs_zip64 { 45 } else { 20 };

        let mut prefix = Vec::with_capacity(30 + name.len() + lfh_extra.len());
        prefix.extend_from_slice(&SIG_LOCAL_FILE_HEADER.to_le_bytes());
        prefix.extend_from_slice(&version.to_le_bytes());
        prefix.extend_from_slice(&GP_FLAG_UTF8.to_le_bytes());
        prefix.extend_from_slice(&entry.compression_method.to_le_bytes());
        prefix.extend_from_slice(&0u16.to_le_bytes()); // mod time
        prefix.extend_from_slice(&0u16.to_le_bytes()); // mod date
        prefix.extend_from_slice(&entry.crc32.to_le_bytes());
        prefix.extend_from_slice(&comp_32.to_le_bytes());
        prefix.extend_from_slice(&uncomp_32.to_le_bytes());
        prefix.extend_from_slice(&(name.len() as u16).to_le_bytes());
        prefix.extend_from_slice(&(lfh_extra.len() as u16).to_le_bytes());
        prefix.extend_from_slice(name);
        prefix.extend_from_slice(&lfh_extra);

        let cd_offset = (prefix.len() as u64) + entry.compressed_size;
        let cd_needs_zip64 = needs_zip64 || cd_offset >= 0xFFFF_FFFF;

        let mut suffix = Vec::new();
        // Central Directory Header
        suffix.extend_from_slice(&SIG_CENTRAL_DIR.to_le_bytes());
        suffix.extend_from_slice(&version.to_le_bytes());
        suffix.extend_from_slice(&version.to_le_bytes());
        suffix.extend_from_slice(&GP_FLAG_UTF8.to_le_bytes());
        suffix.extend_from_slice(&entry.compression_method.to_le_bytes());
        suffix.extend_from_slice(&0u16.to_le_bytes()); // mod time
        suffix.extend_from_slice(&0u16.to_le_bytes()); // mod date
        suffix.extend_from_slice(&entry.crc32.to_le_bytes());
        suffix.extend_from_slice(&comp_32.to_le_bytes());
        suffix.extend_from_slice(&uncomp_32.to_le_bytes());
        suffix.extend_from_slice(&(name.len() as u16).to_le_bytes());
        suffix.extend_from_slice(&(lfh_extra.len() as u16).to_le_bytes());
        suffix.extend_from_slice(&0u16.to_le_bytes()); // comment len
        suffix.extend_from_slice(&0u16.to_le_bytes()); // disk start
        suffix.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        suffix.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        suffix.extend_from_slice(&0u32.to_le_bytes()); // local header offset = 0
        suffix.extend_from_slice(name);
        suffix.extend_from_slice(&lfh_extra);

        let cd_size = suffix.len() as u64;

        if cd_needs_zip64 {
            let zip64_eocd_offset = cd_offset + cd_size;
            suffix.extend_from_slice(&SIG_ZIP64_EOCD.to_le_bytes());
            suffix.extend_from_slice(&44u64.to_le_bytes());
            suffix.extend_from_slice(&45u16.to_le_bytes());
            suffix.extend_from_slice(&45u16.to_le_bytes());
            suffix.extend_from_slice(&0u32.to_le_bytes());
            suffix.extend_from_slice(&0u32.to_le_bytes());
            suffix.extend_from_slice(&1u64.to_le_bytes());
            suffix.extend_from_slice(&1u64.to_le_bytes());
            suffix.extend_from_slice(&cd_size.to_le_bytes());
            suffix.extend_from_slice(&cd_offset.to_le_bytes());

            suffix.extend_from_slice(&SIG_ZIP64_EOCD_LOCATOR.to_le_bytes());
            suffix.extend_from_slice(&0u32.to_le_bytes());
            suffix.extend_from_slice(&zip64_eocd_offset.to_le_bytes());
            suffix.extend_from_slice(&1u32.to_le_bytes());
        }

        // Standard EOCD
        suffix.extend_from_slice(&SIG_EOCD.to_le_bytes());
        suffix.extend_from_slice(&0u16.to_le_bytes());
        suffix.extend_from_slice(&0u16.to_le_bytes());
        suffix.extend_from_slice(&1u16.to_le_bytes());
        suffix.extend_from_slice(&1u16.to_le_bytes());
        suffix.extend_from_slice(&(cd_size as u32).to_le_bytes());
        suffix.extend_from_slice(
            &(if cd_needs_zip64 {
                0xFFFF_FFFFu32
            } else {
                cd_offset as u32
            })
            .to_le_bytes(),
        );
        suffix.extend_from_slice(&0u16.to_le_bytes()); // comment len

        Self {
            prefix,
            payload,
            payload_len: entry.compressed_size,
            suffix,
            pos: 0,
        }
    }

    fn total_len(&self) -> u64 {
        (self.prefix.len() as u64) + self.payload_len + (self.suffix.len() as u64)
    }
}

impl<R: Read + Seek> Read for SingleEntryZipView<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let prefix_end = self.prefix.len() as u64;
        let payload_end = prefix_end + self.payload_len;
        let total = self.total_len();

        if self.pos >= total {
            return Ok(0);
        }

        if self.pos < prefix_end {
            let idx = self.pos as usize;
            let avail = (self.prefix.len() - idx).min(buf.len());
            buf[..avail].copy_from_slice(&self.prefix[idx..idx + avail]);
            self.pos += avail as u64;
            return Ok(avail);
        }

        if self.pos < payload_end {
            let rel = self.pos - prefix_end;
            self.payload.seek(SeekFrom::Start(rel))?;
            let max_read = ((payload_end - self.pos) as usize).min(buf.len());
            let n = self.payload.read(&mut buf[..max_read])?;
            self.pos += n as u64;
            return Ok(n);
        }

        let idx = (self.pos - payload_end) as usize;
        let avail = (self.suffix.len() - idx).min(buf.len());
        buf[..avail].copy_from_slice(&self.suffix[idx..idx + avail]);
        self.pos += avail as u64;
        Ok(avail)
    }
}

impl<R: Read + Seek> Seek for SingleEntryZipView<R> {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let total = self.total_len();
        let next = match style {
            SeekFrom::Start(p) => p,
            SeekFrom::Current(delta) => {
                if delta >= 0 {
                    self.pos.checked_add(delta as u64).ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "seek overflow")
                    })?
                } else {
                    self.pos.checked_sub(delta.unsigned_abs()).ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "negative seek")
                    })?
                }
            }
            SeekFrom::End(delta) => {
                if delta >= 0 {
                    total.checked_add(delta as u64).ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "seek overflow")
                    })?
                } else {
                    total.checked_sub(delta.unsigned_abs()).ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "negative seek")
                    })?
                }
            }
        };
        self.pos = next;
        Ok(self.pos)
    }
}

struct TempCompressedGuard(PathBuf);

impl Drop for TempCompressedGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn decompress_entry_stream<R: Read + Seek>(
    reader: R,
    entry: &ZipPreviewEntry,
    out_file: &mut File,
) -> Result<(u64, u32), ZipPreviewError> {
    let view = SingleEntryZipView::new(reader, entry);
    let mut archive = ZipArchive::new(view)
        .map_err(|e| ZipPreviewError::NotAZipArchive(format!("virtual ZIP open failed: {e}")))?;
    let mut zip_entry = archive.by_index(0).map_err(|e| {
        ZipPreviewError::NotAZipArchive(format!("virtual ZIP entry open failed: {e}"))
    })?;

    let mut hasher = Crc32Hasher::new();
    let mut written = 0u64;
    let mut buf = [0u8; 65_536];

    loop {
        match zip_entry.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let next_total = written.saturating_add(n as u64);
                if next_total > entry.uncompressed_size {
                    return Err(ZipPreviewError::ArchiveTooLarge(format!(
                        "decompressed output exceeded declared uncompressed size ({} bytes)",
                        entry.uncompressed_size
                    )));
                }
                out_file.write_all(&buf[..n])?;
                hasher.update(&buf[..n]);
                written = next_total;
            }
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                let actual = hasher.finalize();
                return Err(ZipPreviewError::CrcMismatch {
                    entry: entry.raw_name.clone(),
                    expected: entry.crc32,
                    actual,
                });
            }
            Err(e) => return Err(ZipPreviewError::Io(e)),
        }
    }

    Ok((written, hasher.finalize()))
}

fn replace_file_atomically(src: &Path, dst: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };

        let src_wide: Vec<u16> = src
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let dst_wide: Vec<u16> = dst
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: Both null-terminated UTF-16 buffers stay alive across the Win32 call.
        unsafe {
            MoveFileExW(
                PCWSTR(src_wide.as_ptr()),
                PCWSTR(dst_wide.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        }
        .map_err(|e| io::Error::other(format!("MoveFileExW failed: {e}")))
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(src, dst)
    }
}

fn check_zip_bomb_limits(entry: &ZipPreviewEntry) -> Result<(), ZipPreviewError> {
    if entry.uncompressed_size > MAX_UNCOMPRESSED_ENTRY_BYTES {
        return Err(ZipPreviewError::ArchiveTooLarge(format!(
            "entry '{}' uncompressed size {} exceeds limit {}",
            entry.raw_name, entry.uncompressed_size, MAX_UNCOMPRESSED_ENTRY_BYTES
        )));
    }
    if entry.uncompressed_size > ZIP_BOMB_MIN_UNCOMPRESSED_FOR_RATIO {
        let ratio = entry
            .uncompressed_size
            .checked_div(entry.compressed_size)
            .unwrap_or(u64::MAX);
        if ratio > ZIP_BOMB_MAX_RATIO {
            return Err(ZipPreviewError::ArchiveTooLarge(format!(
                "entry '{}' compression ratio ({ratio}x) exceeds safety limit",
                entry.raw_name
            )));
        }
    }
    Ok(())
}

fn unique_temp_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}", std::process::id())
}

pub async fn download_remote_zip_entry(
    url: &str,
    headers: &BTreeMap<String, String>,
    entry: &ZipPreviewEntry,
    output_path: &Path,
    referrer_url: Option<&str>,
    allow_insecure_loopback: bool,
) -> Result<u64, ZipPreviewError> {
    download_remote_zip_entry_with_options(
        url,
        headers,
        entry,
        output_path,
        referrer_url,
        allow_insecure_loopback,
        &HttpClientOptions::default(),
    )
    .await
}

pub async fn download_remote_zip_entry_with_options(
    url: &str,
    headers: &BTreeMap<String, String>,
    entry: &ZipPreviewEntry,
    output_path: &Path,
    referrer_url: Option<&str>,
    allow_insecure_loopback: bool,
    client_opts: &HttpClientOptions,
) -> Result<u64, ZipPreviewError> {
    let validated = validate_zip_url(url, allow_insecure_loopback)?;
    enforce_zip_url_safety(validated.as_str(), referrer_url, headers)?;

    if entry.is_encrypted {
        return Err(ZipPreviewError::EncryptedEntryUnsupported(
            entry.raw_name.clone(),
        ));
    }
    if entry.is_dir {
        return Err(ZipPreviewError::EntryNotFound(format!(
            "entry '{}' is a directory",
            entry.raw_name
        )));
    }

    // Defense-in-depth path validation on both raw_name and safe_relative_path.
    sanitize_zip_entry_path(&entry.raw_name)?;
    sanitize_zip_entry_path(&entry.safe_relative_path)?;
    enforce_zip_entry_filename_safety(entry, output_path)?;

    if !matches!(
        entry.compression_method,
        COMPRESSION_STORE | COMPRESSION_DEFLATE
    ) {
        return Err(ZipPreviewError::UnsupportedCompressionMethod(
            entry.compression_method,
        ));
    }

    check_zip_bomb_limits(entry)?;

    let proxy_cfg = client_opts.proxy.as_ref();
    let client = build_platform_http_client_with_options(client_opts).map_err(|e| {
        ZipPreviewError::Http(redact_proxy_secrets(
            &format!("HTTP client init failed: {e}"),
            proxy_cfg,
        ))
    })?;

    // Fetch ONLY the Local File Header (with small 512-byte prefetch for filename/extra + start of data).
    let prefetch_end = entry
        .local_header_offset
        .saturating_add(INITIAL_LFH_PREFETCH_BYTES - 1);
    let (lfh_buf, lfh_meta) = fetch_range_bytes(
        &client,
        validated.as_str(),
        headers,
        entry.local_header_offset,
        prefetch_end,
        INITIAL_LFH_PREFETCH_BYTES + 1024,
        referrer_url,
        allow_insecure_loopback,
        proxy_cfg,
    )
    .await?;

    let final_url = lfh_meta.final_url;
    enforce_zip_url_safety(&final_url, referrer_url, headers)?;
    if lfh_buf.len() < 30 || read_u32_le(&lfh_buf, 0) != Some(SIG_LOCAL_FILE_HEADER) {
        return Err(ZipPreviewError::NotAZipArchive(format!(
            "invalid Local File Header at offset {}",
            entry.local_header_offset
        )));
    }

    let lfh_gp_flags = read_u16_le(&lfh_buf, 6).unwrap_or(0);
    if (lfh_gp_flags & GP_FLAG_ENCRYPTED) != 0 {
        return Err(ZipPreviewError::EncryptedEntryUnsupported(
            entry.raw_name.clone(),
        ));
    }

    let lfh_fname_len = u64::from(read_u16_le(&lfh_buf, 26).unwrap_or(0));
    let lfh_extra_len = u64::from(read_u16_le(&lfh_buf, 28).unwrap_or(0));
    let data_offset = entry
        .local_header_offset
        .checked_add(30)
        .and_then(|v| v.checked_add(lfh_fname_len))
        .and_then(|v| v.checked_add(lfh_extra_len))
        .ok_or_else(|| ZipPreviewError::NotAZipArchive("LFH data offset overflow".to_string()))?;

    let data_end_exclusive = data_offset
        .checked_add(entry.compressed_size)
        .ok_or_else(|| ZipPreviewError::NotAZipArchive("compressed range overflow".to_string()))?;
    if data_end_exclusive > lfh_meta.total {
        return Err(ZipPreviewError::NotAZipArchive(
            "compressed entry data extends past archive end".to_string(),
        ));
    }

    // Extract any compressed payload bytes already prefetched in `lfh_buf`.
    let prefetch_end_exclusive = entry
        .local_header_offset
        .saturating_add(lfh_buf.len() as u64);
    let prefetched_payload: &[u8] = if entry.compressed_size > 0
        && prefetch_end_exclusive > data_offset
    {
        let start_idx = usize::try_from(data_offset - entry.local_header_offset)
            .map_err(|_| ZipPreviewError::NotAZipArchive("prefetch index overflow".to_string()))?;
        let avail =
            usize::try_from((prefetch_end_exclusive - data_offset).min(entry.compressed_size))
                .unwrap_or(0);
        &lfh_buf[start_idx..start_idx + avail]
    } else {
        &[]
    };

    let remaining_start = data_offset.saturating_add(prefetched_payload.len() as u64);
    let remaining_len = entry
        .compressed_size
        .saturating_sub(prefetched_payload.len() as u64);

    if let Some(parent) = output_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }

    let part_path =
        part_path_for(output_path).map_err(|e| ZipPreviewError::UnsafeEntryPath(e.to_string()))?;

    // Stream directly into `<output_path>.hmdm.part`; never touch `output_path` until CRC32 passes.
    let mut out_file = File::create(&part_path)?;
    let (written, actual_crc) = match entry.compression_method {
        COMPRESSION_STORE => {
            if entry.compressed_size != entry.uncompressed_size {
                return Err(ZipPreviewError::NotAZipArchive(format!(
                    "Store entry '{}' compressed size ({}) != uncompressed size ({})",
                    entry.raw_name, entry.compressed_size, entry.uncompressed_size
                )));
            }
            let mut hasher = Crc32Hasher::new();
            let mut written = 0u64;
            if !prefetched_payload.is_empty() {
                out_file.write_all(prefetched_payload)?;
                hasher.update(prefetched_payload);
                written += prefetched_payload.len() as u64;
            }
            if remaining_len > 0 {
                let (mut resp, _) = send_range_request(
                    &client,
                    &final_url,
                    headers,
                    remaining_start,
                    data_end_exclusive - 1,
                    referrer_url,
                    allow_insecure_loopback,
                    proxy_cfg,
                )
                .await?;
                while let Some(chunk) = resp.chunk().await.map_err(|e| {
                    ZipPreviewError::Http(redact_proxy_secrets(
                        &format!("stream read failed: {e}"),
                        proxy_cfg,
                    ))
                })? {
                    let next = written.saturating_add(chunk.len() as u64);
                    if next > entry.uncompressed_size {
                        return Err(ZipPreviewError::ArchiveTooLarge(format!(
                            "Store payload exceeded declared size {} bytes",
                            entry.uncompressed_size
                        )));
                    }
                    out_file.write_all(&chunk)?;
                    hasher.update(&chunk);
                    written = next;
                }
            }
            (written, hasher.finalize())
        }
        COMPRESSION_DEFLATE => {
            if entry.compressed_size <= IN_MEMORY_DEFLATE_LIMIT {
                let mut compressed =
                    Vec::with_capacity(usize::try_from(entry.compressed_size).unwrap_or(0));
                compressed.extend_from_slice(prefetched_payload);
                if remaining_len > 0 {
                    let (mut resp, _) = send_range_request(
                        &client,
                        &final_url,
                        headers,
                        remaining_start,
                        data_end_exclusive - 1,
                        referrer_url,
                        allow_insecure_loopback,
                        proxy_cfg,
                    )
                    .await?;
                    while let Some(chunk) = resp.chunk().await.map_err(|e| {
                        ZipPreviewError::Http(redact_proxy_secrets(
                            &format!("stream read failed: {e}"),
                            proxy_cfg,
                        ))
                    })? {
                        if (compressed.len() as u64).saturating_add(chunk.len() as u64)
                            > entry.compressed_size
                        {
                            return Err(ZipPreviewError::ArchiveTooLarge(
                                "compressed stream exceeded declared compressed size".to_string(),
                            ));
                        }
                        compressed.extend_from_slice(&chunk);
                    }
                }
                if compressed.len() as u64 != entry.compressed_size {
                    return Err(ZipPreviewError::Http(redact_proxy_secrets(
                        &format!(
                            "truncated compressed stream: expected {} bytes, got {}",
                            entry.compressed_size,
                            compressed.len()
                        ),
                        proxy_cfg,
                    )));
                }
                decompress_entry_stream(Cursor::new(compressed), entry, &mut out_file)?
            } else {
                let comp_temp_path =
                    part_path.with_extension(format!("zcmp-{}", unique_temp_suffix()));
                let _comp_guard = TempCompressedGuard(comp_temp_path.clone());
                {
                    let mut comp_file = File::create(&comp_temp_path)?;
                    let mut comp_written = 0u64;
                    if !prefetched_payload.is_empty() {
                        comp_file.write_all(prefetched_payload)?;
                        comp_written += prefetched_payload.len() as u64;
                    }
                    if remaining_len > 0 {
                        let (mut resp, _) = send_range_request(
                            &client,
                            &final_url,
                            headers,
                            remaining_start,
                            data_end_exclusive - 1,
                            referrer_url,
                            allow_insecure_loopback,
                            proxy_cfg,
                        )
                        .await?;
                        while let Some(chunk) = resp.chunk().await.map_err(|e| {
                            ZipPreviewError::Http(redact_proxy_secrets(
                                &format!("stream read failed: {e}"),
                                proxy_cfg,
                            ))
                        })? {
                            let next = comp_written.saturating_add(chunk.len() as u64);
                            if next > entry.compressed_size {
                                return Err(ZipPreviewError::ArchiveTooLarge(
                                    "compressed stream exceeded declared compressed size"
                                        .to_string(),
                                ));
                            }
                            comp_file.write_all(&chunk)?;
                            comp_written = next;
                        }
                    }
                    if comp_written != entry.compressed_size {
                        return Err(ZipPreviewError::Http(redact_proxy_secrets(
                            &format!(
                                "truncated compressed stream: expected {} bytes, got {comp_written}",
                                entry.compressed_size
                            ),
                            proxy_cfg,
                        )));
                    }
                    comp_file.flush()?;
                }
                let comp_reader = File::open(&comp_temp_path)?;
                decompress_entry_stream(comp_reader, entry, &mut out_file)?
            }
        }
        other => return Err(ZipPreviewError::UnsupportedCompressionMethod(other)),
    };

    if actual_crc != entry.crc32 {
        return Err(ZipPreviewError::CrcMismatch {
            entry: entry.raw_name.clone(),
            expected: entry.crc32,
            actual: actual_crc,
        });
    }
    if written != entry.uncompressed_size {
        return Err(ZipPreviewError::NotAZipArchive(format!(
            "extracted size mismatch for '{}': expected {} bytes, got {written}",
            entry.raw_name, entry.uncompressed_size
        )));
    }

    // Flush OS buffers before closing and atomically promoting `.hmdm.part` -> `output_path`.
    out_file.flush()?;
    out_file.sync_data()?;
    drop(out_file);

    replace_file_atomically(&part_path, output_path)?;
    let motw_referrer = referrer_url.or_else(|| header_referer(headers));
    apply_mark_of_the_web(output_path, &final_url, motw_referrer)
        .map_err(|e| ZipPreviewError::Io(io::Error::other(e.to_string())))?;

    Ok(written)
}
