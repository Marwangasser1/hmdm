use percent_encoding::percent_decode_str;
use thiserror::Error;

pub const ACCOUNT_LOCK_SITES: &[&str] = &[
    "instagram.com",
    "instagr.am",
    "cdninstagram.com",
    "facebook.com",
    "fb.watch",
    "fb.com",
    "fbcdn.net",
    "messenger.com",
    "m.me",
    "linkedin.com",
    "lnkd.in",
    "licdn.com",
    "threads.net",
    "threads.com",
];

#[derive(Debug, Error)]
pub enum SecurityError {
    #[error("Invalid or disallowed download URL: {0}")]
    InvalidUrl(String),
    #[error("Unsafe sidecar CLI flag rejected: {0}")]
    UnsafeFlag(String),
    #[error("Output path exceeds safe Windows path limit: {0}")]
    PathTooLong(String),
    #[error("Windows DPAPI protection failed: {0}")]
    Dpapi(String),
    #[error("Mark-of-the-Web operation failed: {0}")]
    Motw(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn validate_download_url(raw: &str) -> Result<reqwest::Url, SecurityError> {
    if raw.is_empty()
        || raw.starts_with('-')
        || raw.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(SecurityError::InvalidUrl(raw.to_string()));
    }

    let parsed = reqwest::Url::parse(raw)
        .map_err(|e| SecurityError::InvalidUrl(format!("invalid URL '{raw}': {e}")))?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(SecurityError::InvalidUrl(format!(
            "unsupported URL scheme: {}",
            parsed.scheme()
        )));
    }

    match parsed.host_str() {
        Some(host) if !host.is_empty() => Ok(parsed),
        _ => Err(SecurityError::InvalidUrl("URL host is missing".to_string())),
    }
}

fn is_valid_btih_hash(hash: &str) -> bool {
    let is_hex40 = hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit());
    let is_base32_32 = hash.len() == 32
        && hash
            .chars()
            .all(|c| matches!(c, 'A'..='Z' | 'a'..='z' | '2'..='7'));
    is_hex40 || is_base32_32
}

pub fn validate_magnet_uri(raw: &str) -> Result<String, SecurityError> {
    if raw.is_empty()
        || raw.starts_with('-')
        || raw.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(SecurityError::InvalidUrl(raw.to_string()));
    }

    if raw.len() <= 8 || !raw[..8].eq_ignore_ascii_case("magnet:?") {
        return Err(SecurityError::InvalidUrl(format!(
            "expected magnet:? URI: {raw}"
        )));
    }

    let query = &raw[8..];
    let has_valid_btih = query.split('&').any(|pair| {
        let Some((key, val)) = pair.split_once('=') else {
            return false;
        };
        if !key.eq_ignore_ascii_case("xt") {
            return false;
        }
        let decoded = percent_decode_str(val).decode_utf8_lossy();
        if decoded.len() > 9 && decoded[..9].eq_ignore_ascii_case("urn:btih:") {
            is_valid_btih_hash(&decoded[9..])
        } else {
            false
        }
    });

    if !has_valid_btih {
        return Err(SecurityError::InvalidUrl(format!(
            "magnet URI missing valid xt=urn:btih info hash: {raw}"
        )));
    }

    Ok(raw.to_string())
}

pub fn validate_download_or_magnet_url(raw: &str) -> Result<String, SecurityError> {
    if raw.len() >= 8 && raw[..8].eq_ignore_ascii_case("magnet:?") {
        validate_magnet_uri(raw)
    } else {
        validate_download_url(raw).map(|u| u.as_str().to_string())
    }
}

pub fn is_account_lock_domain(domain: &str) -> bool {
    let normalized = domain
        .trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }
    ACCOUNT_LOCK_SITES
        .iter()
        .any(|site| normalized == *site || normalized.ends_with(&format!(".{site}")))
}

pub fn is_account_lock_site(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url.trim()) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    is_account_lock_domain(host)
}

/// RFC-6265 domain/path/secure cookie matcher that also blocks all `ACCOUNT_LOCK_SITES`.
pub fn cookie_matches_url(
    cookie_domain: &str,
    cookie_path: &str,
    cookie_secure: bool,
    include_subdomains: bool,
    target_url: &str,
) -> bool {
    let Ok(parsed) = reqwest::Url::parse(target_url.trim()) else {
        return false;
    };
    let Some(raw_host) = parsed.host_str() else {
        return false;
    };
    let target_host = raw_host.trim_end_matches('.').to_ascii_lowercase();
    if is_account_lock_domain(&target_host) || is_account_lock_domain(cookie_domain) {
        return false;
    }
    if cookie_secure && !parsed.scheme().eq_ignore_ascii_case("https") {
        return false;
    }

    let trimmed_dom = cookie_domain
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let has_leading_dot = trimmed_dom.starts_with('.');
    let norm_dom = trimmed_dom.trim_start_matches('.');
    if norm_dom.is_empty() {
        return false;
    }
    let host_ok = if include_subdomains || has_leading_dot {
        target_host == norm_dom || target_host.ends_with(&format!(".{norm_dom}"))
    } else {
        target_host == norm_dom
    };
    if !host_ok {
        return false;
    }

    let norm_path = if cookie_path.trim().is_empty() {
        "/"
    } else {
        cookie_path.trim()
    };
    let req_path = parsed.path();
    if norm_path == "/" || req_path == norm_path {
        return true;
    }
    if req_path.starts_with(norm_path) {
        return norm_path.ends_with('/') || req_path.as_bytes().get(norm_path.len()) == Some(&b'/');
    }
    false
}

pub fn should_strip_cookies_for_yt_dlp(url: &str, allow_unsafe_override: bool) -> bool {
    !allow_unsafe_override && is_account_lock_site(url)
}

pub fn build_sidecar_args(flags: &[&str], url: &str) -> Result<Vec<String>, SecurityError> {
    let mut args = Vec::with_capacity(flags.len() + 2);
    for &flag in flags {
        if flag.chars().any(char::is_control) {
            return Err(SecurityError::UnsafeFlag(flag.to_string()));
        }
        args.push(flag.to_string());
    }
    let validated = validate_download_url(url)?;
    args.push("--".to_string());
    args.push(validated.as_str().to_string());
    Ok(args)
}
