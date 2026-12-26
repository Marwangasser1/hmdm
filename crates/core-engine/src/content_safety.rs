//! Always-on Content Safety Shield (Adult +18, Gambling, Malware/Phishing & Masquerading Executables).
//!
//! Hard-coded safety policy: there are intentionally NO bypass flags,
//! NO disable toggles, and NO configuration overrides in this module.

use std::cmp::Ordering;
use std::path::Path;
use std::sync::OnceLock;

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

const FNV_OFFSET_BASIS_64: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME_64: u64 = 0x0000_0100_0000_01b3;

const HMSB_MAGIC: &[u8; 4] = b"HMSB";
const HMSB_VERSION_V1: u16 = 1;
const HMSB_VERSION_V2: u16 = 2;
const HMSB_HEADER_LEN_V1: usize = 16;
const HMSB_HEADER_LEN_V2: usize = 20;

const RTA_LABEL_LOWER: &str = "rta-5042-1996-1400-1577-rta";

const EMBEDDED_SAFETY_BIN: &[u8] = include_bytes!("../data/safety_hashes.bin");

const MSG_ADULT_AR: &str =
    "تم حظر هذا المحتوى بواسطة درع الأمان المدمج في HMDM (محتوى للبالغين +18 غير مدعوم).";
const MSG_ADULT_EN: &str =
    "This content was blocked by HMDM's built-in Content Safety Shield (18+ adult content is not permitted).";

const MSG_GAMBLING_AR: &str =
    "تم حظر هذا المحتوى بواسطة درع الأمان المدمج في HMDM (مواقع المقامرة والرهانات غير مدعومة).";
const MSG_GAMBLING_EN: &str =
    "This content was blocked by HMDM's built-in Content Safety Shield (gambling and betting sites are not permitted).";

const MSG_MALWARE_AR: &str =
    "تم حظر هذا المحتوى بواسطة درع الأمان المدمج في HMDM (موقع برمجيات خبيثة أو تصيّد احتيالي غير مسموح به).";
const MSG_MALWARE_EN: &str =
    "This content was blocked by HMDM's built-in Content Safety Shield (malware or phishing site is not permitted).";

const MSG_MASQUERADING_AR: &str =
    "تم حظر هذا الملف بواسطة درع الأمان المدمج في HMDM (ملف تنفيذي مخادع بامتداد مزدوج مزيّف).";
const MSG_MASQUERADING_EN: &str =
    "This file was blocked by HMDM's built-in Content Safety Shield (deceptive masquerading executable double extension).";

/// Benign media, document, and archive extensions commonly abused as decoys
/// immediately before a dangerous executable/script extension.
const BENIGN_MASQUERADE_EXTS: &[&str] = &[
    "mp4", "mkv", "avi", "mp3", "jpg", "jpeg", "png", "webp", "pdf", "doc", "docx", "xls", "xlsx",
    "ppt", "pptx", "txt", "zip", "rar", "7z", "iso",
];

/// Dangerous Windows executable and script extensions blocked when masquerading
/// behind a decoy media/document/archive extension.
const DANGEROUS_EXEC_EXTS: &[&str] = &[
    "exe", "scr", "pif", "com", "bat", "cmd", "vbs", "vbe", "js", "jse", "hta", "ps1", "lnk",
    "wsf", "msc",
];

/// Unambiguous explicit tokens checked strictly on whole token boundaries
/// (never substring matching) so normal domains/paths never false-positive.
const EXPLICIT_PATH_TOKENS: &[&str] = &[
    "porn",
    "porno",
    "pornhub",
    "xvideos",
    "xnxx",
    "xhamster",
    "redtube",
    "youporn",
    "spankbang",
    "eporner",
    "tnaflix",
    "tube8",
    "brazzers",
    "bangbros",
    "naughtyamerica",
    "realitykings",
    "chaturbate",
    "stripchat",
    "bongacams",
    "livejasmin",
    "myfreecams",
    "camsoda",
    "camwhores",
    "onlyfans",
    "hentai",
    "rule34",
    "javhd",
    "milf",
    "bdsm",
    "xxx",
    "hardcoreporn",
    "gangbang",
    "creampie",
    "blowjob",
    "handjob",
    "deepthroat",
    "fapello",
    "erothots",
];

/// Additional explicit tokens applied only to torrent magnet `dn=` display names.
const EXPLICIT_MAGNET_EXTRA_TOKENS: &[&str] = &["nsfw", "18plus", "adultxxx"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SafetyCategory {
    Adult,
    Gambling,
    MalwarePhishing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SafetyBlockReason {
    BlockedDomain {
        host: String,
        category: SafetyCategory,
    },
    AdultPageMetadata {
        signal: String,
    },
    AgeRestrictedMedia {
        age_limit: u32,
    },
    ExplicitMagnetOrFilename {
        matched: String,
    },
    MasqueradingExecutable {
        filename: String,
        pattern: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentSafetyDecision {
    pub blocked: bool,
    pub reason: Option<SafetyBlockReason>,
    pub user_message_ar: Option<String>,
    pub user_message_en: Option<String>,
}

impl ContentSafetyDecision {
    pub fn allow() -> Self {
        Self {
            blocked: false,
            reason: None,
            user_message_ar: None,
            user_message_en: None,
        }
    }

    pub fn block(reason: SafetyBlockReason) -> Self {
        let (ar, en) = match &reason {
            SafetyBlockReason::BlockedDomain {
                category: SafetyCategory::Gambling,
                ..
            } => (MSG_GAMBLING_AR, MSG_GAMBLING_EN),
            SafetyBlockReason::BlockedDomain {
                category: SafetyCategory::MalwarePhishing,
                ..
            } => (MSG_MALWARE_AR, MSG_MALWARE_EN),
            SafetyBlockReason::MasqueradingExecutable { .. } => {
                (MSG_MASQUERADING_AR, MSG_MASQUERADING_EN)
            }
            _ => (MSG_ADULT_AR, MSG_ADULT_EN),
        };
        Self {
            blocked: true,
            reason: Some(reason),
            user_message_ar: Some(ar.to_string()),
            user_message_en: Some(en.to_string()),
        }
    }
}

#[derive(Debug, Error)]
pub enum ContentSafetyError {
    #[error("I/O error reading safety blocklist: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid expected SHA-256 hex digest: {0}")]
    InvalidExpectedHash(String),
    #[error("safety blocklist SHA-256 mismatch: expected {expected}, got {actual}")]
    HashMismatch { expected: String, actual: String },
    #[error("malformed safety blocklist: {0}")]
    MalformedBlocklist(String),
}

struct ParsedHmsbSlices<'a> {
    adult_bytes: &'a [u8],
    adult_count: usize,
    gambling_bytes: &'a [u8],
    gambling_count: usize,
    malware_bytes: &'a [u8],
    malware_count: usize,
}

static EMBEDDED_VALIDATED: OnceLock<bool> = OnceLock::new();

fn ensure_embedded_valid() -> ParsedHmsbSlices<'static> {
    let parsed = parse_hmsb_slices(EMBEDDED_SAFETY_BIN)
        .expect("embedded safety_hashes.bin must be valid HMSB v1 or v2");
    EMBEDDED_VALIDATED.get_or_init(|| true);
    parsed
}

fn parse_hmsb_slices(bytes: &[u8]) -> Result<ParsedHmsbSlices<'_>, ContentSafetyError> {
    if bytes.len() < HMSB_HEADER_LEN_V1 {
        return Err(ContentSafetyError::MalformedBlocklist(format!(
            "file too short ({} bytes, expected >= {HMSB_HEADER_LEN_V1})",
            bytes.len()
        )));
    }
    if &bytes[0..4] != HMSB_MAGIC {
        return Err(ContentSafetyError::MalformedBlocklist(
            "invalid HMSB magic header".to_string(),
        ));
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    let header_len = match version {
        HMSB_VERSION_V1 => HMSB_HEADER_LEN_V1,
        HMSB_VERSION_V2 => HMSB_HEADER_LEN_V2,
        _ => {
            return Err(ContentSafetyError::MalformedBlocklist(format!(
                "unsupported HMSB version {version}"
            )));
        }
    };
    if bytes.len() < header_len {
        return Err(ContentSafetyError::MalformedBlocklist(format!(
            "file too short for HMSB v{version} ({} bytes, expected >= {header_len})",
            bytes.len()
        )));
    }
    let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
    if flags != 0 {
        return Err(ContentSafetyError::MalformedBlocklist(format!(
            "unsupported HMSB flags {flags}"
        )));
    }

    let adult_count = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    let gambling_count = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    let malware_count = if version == HMSB_VERSION_V2 {
        u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize
    } else {
        0
    };

    let total_entries = adult_count
        .checked_add(gambling_count)
        .and_then(|n| n.checked_add(malware_count))
        .ok_or_else(|| {
            ContentSafetyError::MalformedBlocklist("entry count overflow".to_string())
        })?;
    let body_bytes = total_entries.checked_mul(8).ok_or_else(|| {
        ContentSafetyError::MalformedBlocklist("body byte size overflow".to_string())
    })?;
    let expected_len = header_len.checked_add(body_bytes).ok_or_else(|| {
        ContentSafetyError::MalformedBlocklist("total byte size overflow".to_string())
    })?;

    if bytes.len() != expected_len {
        return Err(ContentSafetyError::MalformedBlocklist(format!(
            "length mismatch: expected {expected_len} bytes, got {}",
            bytes.len()
        )));
    }

    let adult_end = header_len + adult_count * 8;
    let gambling_end = adult_end + gambling_count * 8;
    let adult_bytes = &bytes[header_len..adult_end];
    let gambling_bytes = &bytes[adult_end..gambling_end];
    let malware_bytes = &bytes[gambling_end..expected_len];

    verify_strictly_ascending(adult_bytes, adult_count, "adult")?;
    verify_strictly_ascending(gambling_bytes, gambling_count, "gambling")?;
    verify_strictly_ascending(malware_bytes, malware_count, "malware")?;

    Ok(ParsedHmsbSlices {
        adult_bytes,
        adult_count,
        gambling_bytes,
        gambling_count,
        malware_bytes,
        malware_count,
    })
}

fn read_u64_le_at(buf: &[u8], idx: usize) -> u64 {
    let start = idx * 8;
    u64::from_le_bytes([
        buf[start],
        buf[start + 1],
        buf[start + 2],
        buf[start + 3],
        buf[start + 4],
        buf[start + 5],
        buf[start + 6],
        buf[start + 7],
    ])
}

fn verify_strictly_ascending(
    buf: &[u8],
    count: usize,
    section: &str,
) -> Result<(), ContentSafetyError> {
    if count <= 1 {
        return Ok(());
    }
    let mut prev = read_u64_le_at(buf, 0);
    for i in 1..count {
        let cur = read_u64_le_at(buf, i);
        if cur <= prev {
            return Err(ContentSafetyError::MalformedBlocklist(format!(
                "{section} section is not strictly sorted ascending at index {i}"
            )));
        }
        prev = cur;
    }
    Ok(())
}

fn binary_search_u64_le(buf: &[u8], count: usize, needle: u64) -> bool {
    let mut lo = 0usize;
    let mut hi = count;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        match read_u64_le_at(buf, mid).cmp(&needle) {
            Ordering::Equal => return true,
            Ordering::Less => lo = mid + 1,
            Ordering::Greater => hi = mid,
        }
    }
    false
}

fn normalize_host(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// Deterministic FNV-1a 64-bit hash of a normalized domain/host.
/// Uses offset basis `0xcbf29ce484222325` and prime `0x100000001b3`.
pub fn domain_hash64(normalized_host: &str) -> u64 {
    let normalized = normalize_host(normalized_host);
    let mut hash = FNV_OFFSET_BASIS_64;
    for byte in normalized.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME_64);
    }
    hash
}

fn lookup_blocked_host(raw_host: &str) -> Option<(String, SafetyCategory)> {
    let normalized = normalize_host(raw_host);
    if normalized.is_empty() || !normalized.contains('.') {
        return None;
    }

    let slices = ensure_embedded_valid();
    let mut candidate = normalized.as_str();
    loop {
        if !candidate.contains('.') {
            break;
        }
        let h = domain_hash64(candidate);
        if binary_search_u64_le(slices.adult_bytes, slices.adult_count, h) {
            return Some((candidate.to_string(), SafetyCategory::Adult));
        }
        if binary_search_u64_le(slices.gambling_bytes, slices.gambling_count, h) {
            return Some((candidate.to_string(), SafetyCategory::Gambling));
        }
        if binary_search_u64_le(slices.malware_bytes, slices.malware_count, h) {
            return Some((candidate.to_string(), SafetyCategory::MalwarePhishing));
        }
        match candidate.find('.') {
            Some(dot_idx) => candidate = &candidate[dot_idx + 1..],
            None => break,
        }
    }
    None
}

fn find_explicit_token(text: &str, include_magnet_extras: bool) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if include_magnet_extras {
        // Detect standalone "18+" marker before punctuation splitting drops '+'.
        for part in lower.split(|c: char| !c.is_ascii_alphanumeric() && c != '+') {
            if part == "18+" {
                return Some("18+".to_string());
            }
        }
    }

    for token in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
        if token.is_empty() {
            continue;
        }
        if EXPLICIT_PATH_TOKENS.contains(&token) {
            return Some(token.to_string());
        }
        if include_magnet_extras && EXPLICIT_MAGNET_EXTRA_TOKENS.contains(&token) {
            return Some(token.to_string());
        }
    }
    None
}

fn is_bidi_override_char(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn is_bidi_control_char(c: char) -> bool {
    is_bidi_override_char(c) || matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}')
}

/// Detects deceptive masquerading executables where a benign media/document/archive
/// extension is immediately followed by a dangerous executable/script extension
/// (e.g. `invoice.pdf.exe`, `clip.mp4.scr`), or where Unicode Bidi override controls
/// spoof a dangerous executable extension.
///
/// Legitimate single-extension installers like `HMDM_0.3.0_x64-setup.exe` or
/// `installer.msi` are never blocked.
pub fn check_masquerading_filename(filename: &str) -> ContentSafetyDecision {
    let basename = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    let has_bidi_override = basename.chars().any(is_bidi_override_char);

    let stripped: String = basename
        .chars()
        .filter(|&c| !is_bidi_control_char(c) && !c.is_control())
        .collect();
    let cleaned = stripped
        .trim()
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace());

    if cleaned.is_empty() {
        return ContentSafetyDecision::allow();
    }

    let parts: Vec<&str> = cleaned.split('.').collect();
    if parts.len() >= 3 {
        let last = parts[parts.len() - 1].trim().to_ascii_lowercase();
        let prev = parts[parts.len() - 2].trim().to_ascii_lowercase();
        if DANGEROUS_EXEC_EXTS.contains(&last.as_str())
            && BENIGN_MASQUERADE_EXTS.contains(&prev.as_str())
        {
            return ContentSafetyDecision::block(SafetyBlockReason::MasqueradingExecutable {
                filename: cleaned.to_string(),
                pattern: format!(".{prev}.{last}"),
            });
        }
    }

    if has_bidi_override && parts.len() >= 2 {
        let last = parts[parts.len() - 1].trim().to_ascii_lowercase();
        if DANGEROUS_EXEC_EXTS.contains(&last.as_str()) {
            return ContentSafetyDecision::block(SafetyBlockReason::MasqueradingExecutable {
                filename: cleaned.to_string(),
                pattern: format!("bidi-override+.{last}"),
            });
        }
    }

    ContentSafetyDecision::allow()
}

fn check_magnet_uri(raw: &str) -> ContentSafetyDecision {
    let query = &raw[8..];
    for pair in query.split('&') {
        let Some((key, val)) = pair.split_once('=') else {
            continue;
        };
        if key.eq_ignore_ascii_case("dn") {
            let plus_as_space = val.replace('+', " ");
            let decoded = percent_decode_str(&plus_as_space).decode_utf8_lossy();
            if let Some(matched) = find_explicit_token(&decoded, true) {
                return ContentSafetyDecision::block(SafetyBlockReason::ExplicitMagnetOrFilename {
                    matched,
                });
            }
            let masq = check_masquerading_filename(&decoded);
            if masq.blocked {
                return masq;
            }
        } else if key.eq_ignore_ascii_case("tr")
            || key.eq_ignore_ascii_case("ws")
            || key.eq_ignore_ascii_case("as")
        {
            let decoded = percent_decode_str(val).decode_utf8_lossy();
            if let Some(decision) = check_single_http_like_url(&decoded) {
                return decision;
            }
        }
    }
    ContentSafetyDecision::allow()
}

fn parse_url_lenient(raw: &str) -> Option<reqwest::Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(parsed) = reqwest::Url::parse(trimmed) {
        return Some(parsed);
    }
    if !trimmed.contains("://") {
        let synthetic = format!("https://{trimmed}");
        if let Ok(parsed) = reqwest::Url::parse(&synthetic) {
            return Some(parsed);
        }
    }
    None
}

fn check_single_http_like_url(raw: &str) -> Option<ContentSafetyDecision> {
    let parsed = parse_url_lenient(raw)?;

    if let Some(host) = parsed.host_str() {
        if let Some((matched_host, category)) = lookup_blocked_host(host) {
            return Some(ContentSafetyDecision::block(
                SafetyBlockReason::BlockedDomain {
                    host: matched_host,
                    category,
                },
            ));
        }
    }

    let decoded_path = percent_decode_str(parsed.path()).decode_utf8_lossy();
    if let Some(matched) = find_explicit_token(&decoded_path, false) {
        return Some(ContentSafetyDecision::block(
            SafetyBlockReason::ExplicitMagnetOrFilename { matched },
        ));
    }
    if let Some(last_seg) = decoded_path.rsplit('/').find(|s| !s.is_empty()) {
        let masq = check_masquerading_filename(last_seg);
        if masq.blocked {
            return Some(masq);
        }
    }

    if let Some(query) = parsed.query() {
        let plus_as_space = query.replace('+', " ");
        let decoded_query = percent_decode_str(&plus_as_space).decode_utf8_lossy();
        if let Some(matched) = find_explicit_token(&decoded_query, false) {
            return Some(ContentSafetyDecision::block(
                SafetyBlockReason::ExplicitMagnetOrFilename { matched },
            ));
        }
    }

    None
}

fn check_single_target(raw: &str) -> ContentSafetyDecision {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ContentSafetyDecision::allow();
    }
    if trimmed.len() >= 8 && trimmed[..8].eq_ignore_ascii_case("magnet:?") {
        return check_magnet_uri(trimmed);
    }
    check_single_http_like_url(trimmed).unwrap_or_else(ContentSafetyDecision::allow)
}

/// Checks a target URL along with optional page URL and referrer URL against HMDM's
/// always-on Content Safety Shield (Adult +18 and Gambling).
pub fn check_url_safety(
    url: &str,
    page_url: Option<&str>,
    referrer_url: Option<&str>,
) -> ContentSafetyDecision {
    let first = check_single_target(url);
    if first.blocked {
        return first;
    }
    if let Some(page) = page_url {
        let page_decision = check_single_target(page);
        if page_decision.blocked {
            return page_decision;
        }
    }
    if let Some(referrer) = referrer_url {
        let ref_decision = check_single_target(referrer);
        if ref_decision.blocked {
            return ref_decision;
        }
    }
    ContentSafetyDecision::allow()
}

/// Checks every URL in a redirect chain and blocks on the first unsafe hop.
pub fn check_redirect_chain_safety(urls: &[&str]) -> ContentSafetyDecision {
    for &url in urls {
        let decision = check_url_safety(url, None, None);
        if decision.blocked {
            return decision;
        }
    }
    ContentSafetyDecision::allow()
}

fn parse_html_attributes(tag_inner: &str) -> Vec<(String, String)> {
    let bytes = tag_inner.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut attrs = Vec::new();

    while i < len {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len || bytes[i] == b'/' {
            break;
        }

        let name_start = i;
        while i < len
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
            && bytes[i] != b'>'
        {
            i += 1;
        }
        let attr_name = tag_inner[name_start..i].to_ascii_lowercase();
        if attr_name.is_empty() {
            i += 1;
            continue;
        }

        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len || bytes[i] != b'=' {
            attrs.push((attr_name, String::new()));
            continue;
        }
        i += 1; // consume '='
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            attrs.push((attr_name, String::new()));
            break;
        }

        let val = if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            let val_start = i;
            while i < len && bytes[i] != quote {
                i += 1;
            }
            let slice = &tag_inner[val_start..i];
            if i < len && bytes[i] == quote {
                i += 1;
            }
            slice.to_string()
        } else {
            let val_start = i;
            while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                i += 1;
            }
            tag_inner[val_start..i].to_string()
        };

        attrs.push((attr_name, val));
    }

    attrs
}

fn is_adult_rating_value(raw_content: &str) -> bool {
    let val = raw_content.trim().to_ascii_lowercase();
    if val.is_empty() {
        return false;
    }
    if val.starts_with("rta-") || val.contains(RTA_LABEL_LOWER) {
        return true;
    }
    if matches!(
        val.as_str(),
        "adult" | "mature" | "18+" | "restricted" | "x" | "nsfw"
    ) {
        return true;
    }
    val.split(|c: char| !c.is_ascii_alphanumeric() && c != '+')
        .any(|tok| matches!(tok, "adult" | "mature" | "18+" | "rta"))
}

/// Inspects an HTML `<head>` snippet for RTA or adult/mature `<meta name="rating">` signals.
pub fn check_html_adult_metadata(html_head_snippet: &str) -> ContentSafetyDecision {
    if html_head_snippet.is_empty() {
        return ContentSafetyDecision::allow();
    }

    let lower = html_head_snippet.to_ascii_lowercase();
    if lower.contains(RTA_LABEL_LOWER) {
        return ContentSafetyDecision::block(SafetyBlockReason::AdultPageMetadata {
            signal: "RTA-5042-1996-1400-1577-RTA".to_string(),
        });
    }

    let mut search_from = 0usize;
    while let Some(rel_idx) = lower[search_from..].find("<meta") {
        let tag_start = search_from + rel_idx + 5;
        // Ensure "<meta" is followed by whitespace or '/' or '>' (not "<metadata")
        let next_byte = lower.as_bytes().get(tag_start).copied();
        if !matches!(next_byte, Some(b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>')) {
            search_from = tag_start;
            continue;
        }
        let Some(rel_end) = html_head_snippet[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + rel_end;
        let inner = &html_head_snippet[tag_start..tag_end];
        let attrs = parse_html_attributes(inner);

        let mut meta_name: Option<&str> = None;
        let mut meta_content: Option<&str> = None;
        for (k, v) in &attrs {
            if k == "name" || k == "property" {
                meta_name = Some(v.as_str());
            } else if k == "content" {
                meta_content = Some(v.as_str());
            }
        }

        if let (Some(name), Some(content)) = (meta_name, meta_content) {
            if name.trim().eq_ignore_ascii_case("rating") && is_adult_rating_value(content) {
                return ContentSafetyDecision::block(SafetyBlockReason::AdultPageMetadata {
                    signal: format!("meta:rating={}", content.trim()),
                });
            }
        }

        search_from = tag_end + 1;
    }

    ContentSafetyDecision::allow()
}

/// Checks `yt-dlp` `age_limit` metadata; blocks any media with `age_limit >= 18`.
pub fn check_yt_dlp_age_limit(age_limit: Option<u32>) -> ContentSafetyDecision {
    match age_limit {
        Some(limit) if limit >= 18 => {
            ContentSafetyDecision::block(SafetyBlockReason::AgeRestrictedMedia { age_limit: limit })
        }
        _ => ContentSafetyDecision::allow(),
    }
}

/// Loads an external HMSB v1 or v2 safety blocklist overlay after verifying its SHA-256 digest
/// and structural integrity (magic, version, exact length, strictly sorted hashes).
pub fn load_external_blocklist_if_valid(
    path: &Path,
    expected_sha256: &str,
) -> Result<Vec<u64>, ContentSafetyError> {
    let normalized_expected = expected_sha256.trim().to_ascii_lowercase();
    if normalized_expected.len() != 64
        || !normalized_expected.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err(ContentSafetyError::InvalidExpectedHash(
            expected_sha256.to_string(),
        ));
    }

    let bytes = std::fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let actual_sha256 = hex::encode(hasher.finalize());

    if actual_sha256 != normalized_expected {
        return Err(ContentSafetyError::HashMismatch {
            expected: normalized_expected,
            actual: actual_sha256,
        });
    }

    let parsed = parse_hmsb_slices(&bytes)?;
    let mut merged =
        Vec::with_capacity(parsed.adult_count + parsed.gambling_count + parsed.malware_count);
    for i in 0..parsed.adult_count {
        merged.push(read_u64_le_at(parsed.adult_bytes, i));
    }
    for i in 0..parsed.gambling_count {
        merged.push(read_u64_le_at(parsed.gambling_bytes, i));
    }
    for i in 0..parsed.malware_count {
        merged.push(read_u64_le_at(parsed.malware_bytes, i));
    }
    merged.sort_unstable();
    merged.dedup();
    Ok(merged)
}
