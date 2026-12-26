use std::fmt;
use std::net::Ipv6Addr;

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::secrets::{protect_secret, unprotect_secret};

/// Strict percent-encoding set for proxy URL userinfo (keeps only RFC 3986 unreserved chars).
const USERINFO_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

const BASE64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[derive(Debug, Error)]
pub enum ProxyError {
    #[error("Invalid proxy host: {0}")]
    InvalidHost(String),
    #[error("Invalid proxy port: {0} (must be 1..=65535)")]
    InvalidPort(u16),
    #[error("Invalid proxy credentials: {0}")]
    InvalidCredential(String),
    #[error("Invalid no_proxy entry: {0}")]
    InvalidNoProxyEntry(String),
    #[error("Invalid proxy URL: {0}")]
    InvalidUrl(String),
    #[error("Proxy credential DPAPI error: {0}")]
    Dpapi(String),
    #[error("HTTP client proxy error: {0}")]
    Client(String),
}

/// How HMDM resolves proxy routing for HTTP, sidecars, and BitTorrent.
///
/// Defaults to [`ProxyMode::System`] so OS/environment proxy settings work out of the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyMode {
    Direct,
    #[default]
    System,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyScheme {
    #[default]
    Http,
    Https,
    Socks5,
}

impl ProxyScheme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Socks5 => "socks5",
        }
    }
}

/// Runtime proxy configuration.
///
/// Intentionally does NOT derive `Serialize` so plaintext passwords cannot be accidentally
/// written to SQLite or JSON logs — persist via [`StoredProxyConfig`] + [`encrypt_for_storage`].
#[derive(Clone, PartialEq, Eq, Default)]
pub struct ProxyConfig {
    pub mode: ProxyMode,
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub no_proxy: Vec<String>,
}

impl fmt::Debug for ProxyConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProxyConfig")
            .field("mode", &self.mode)
            .field("scheme", &self.scheme)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[REDACTED]"))
            .field("no_proxy", &self.no_proxy)
            .finish()
    }
}

/// JSON-serializable proxy configuration safe for SQLite `settings` storage.
/// The password is encrypted with Windows DPAPI (`CryptProtectData`) and stored as Base64.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StoredProxyConfig {
    pub mode: ProxyMode,
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password_dpapi_b64: Option<String>,
    #[serde(default)]
    pub no_proxy: Vec<String>,
}

fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0usize;
    while i < input.len() {
        let b0 = input[i];
        let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };

        let n = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
        out.push(BASE64_TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(BASE64_TABLE[((n >> 12) & 0x3f) as usize] as char);
        if i + 1 < input.len() {
            out.push(BASE64_TABLE[((n >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(BASE64_TABLE[(n & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn decode_b64_char(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn base64_decode(input: &str) -> Result<Vec<u8>, ProxyError> {
    let bytes = input.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return Err(ProxyError::Dpapi("invalid base64 length".to_string()));
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    let mut i = 0usize;
    while i < bytes.len() {
        let c0 = decode_b64_char(bytes[i])
            .ok_or_else(|| ProxyError::Dpapi("invalid base64 character".to_string()))?;
        let c1 = decode_b64_char(bytes[i + 1])
            .ok_or_else(|| ProxyError::Dpapi("invalid base64 character".to_string()))?;
        let pad2 = bytes[i + 2] == b'=';
        let pad3 = bytes[i + 3] == b'=';

        if pad2 && !pad3 {
            return Err(ProxyError::Dpapi("malformed base64 padding".to_string()));
        }
        if (pad2 || pad3) && i + 4 != bytes.len() {
            return Err(ProxyError::Dpapi("unexpected base64 padding".to_string()));
        }

        let c2 = if pad2 {
            0
        } else {
            decode_b64_char(bytes[i + 2])
                .ok_or_else(|| ProxyError::Dpapi("invalid base64 character".to_string()))?
        };
        let c3 = if pad3 {
            0
        } else {
            decode_b64_char(bytes[i + 3])
                .ok_or_else(|| ProxyError::Dpapi("invalid base64 character".to_string()))?
        };

        let n = ((c0 as u32) << 18) | ((c1 as u32) << 12) | ((c2 as u32) << 6) | (c3 as u32);
        out.push(((n >> 16) & 0xff) as u8);
        if !pad2 {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if !pad3 {
            out.push((n & 0xff) as u8);
        }
        i += 4;
    }
    Ok(out)
}

fn format_host_for_url(host: &str) -> String {
    let bare = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    if bare.contains(':') {
        format!("[{bare}]")
    } else {
        bare.to_string()
    }
}

fn validate_host_strict(host: &str) -> Result<(), ProxyError> {
    if host.is_empty() {
        return Err(ProxyError::InvalidHost("host cannot be empty".to_string()));
    }
    if host.starts_with('-') {
        return Err(ProxyError::InvalidHost(
            "host must not start with '-'".to_string(),
        ));
    }
    if host
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '/' | '\\' | '?' | '#' | '@'))
    {
        return Err(ProxyError::InvalidHost(
            "host contains disallowed characters".to_string(),
        ));
    }

    let is_bracketed = host.starts_with('[') || host.ends_with(']');
    if is_bracketed {
        let Some(inner) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
            return Err(ProxyError::InvalidHost(
                "unbalanced IPv6 brackets in host".to_string(),
            ));
        };
        if inner.parse::<Ipv6Addr>().is_err() {
            return Err(ProxyError::InvalidHost(
                "invalid IPv6 address in brackets".to_string(),
            ));
        }
        return Ok(());
    }

    if host.contains(':') && host.parse::<Ipv6Addr>().is_err() {
        return Err(ProxyError::InvalidHost(
            "host must not include scheme or port (use scheme/port fields)".to_string(),
        ));
    }

    Ok(())
}

fn validate_no_proxy_entry(entry: &str) -> Result<(), ProxyError> {
    if entry.is_empty() {
        return Err(ProxyError::InvalidNoProxyEntry(
            "no_proxy entry cannot be empty".to_string(),
        ));
    }
    if entry.starts_with('-') {
        return Err(ProxyError::InvalidNoProxyEntry(
            "no_proxy entry must not start with '-'".to_string(),
        ));
    }
    if entry
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '/' | '\\' | '?' | '#' | '@'))
    {
        return Err(ProxyError::InvalidNoProxyEntry(
            "no_proxy entry contains disallowed characters".to_string(),
        ));
    }
    Ok(())
}

/// Validates a [`ProxyConfig`] against CLI flag injection, CRLF/control characters,
/// malformed hosts, port 0, and credential issues. Never leaks passwords in errors.
pub fn validate_proxy_config(cfg: &ProxyConfig) -> Result<(), ProxyError> {
    if let Some(ref user) = cfg.username {
        if user.chars().any(char::is_control) {
            return Err(ProxyError::InvalidCredential(
                "username contains disallowed control characters".to_string(),
            ));
        }
        if user.contains(':') {
            return Err(ProxyError::InvalidCredential(
                "username must not contain ':'".to_string(),
            ));
        }
    }

    if let Some(ref pass) = cfg.password {
        if pass.chars().any(char::is_control) {
            return Err(ProxyError::InvalidCredential(
                "password contains disallowed control characters".to_string(),
            ));
        }
        if cfg.username.as_deref().unwrap_or("").is_empty() {
            return Err(ProxyError::InvalidCredential(
                "password requires a non-empty username".to_string(),
            ));
        }
    }

    for entry in &cfg.no_proxy {
        validate_no_proxy_entry(entry)?;
    }

    if cfg.mode != ProxyMode::Manual {
        if cfg.host.chars().any(char::is_control) {
            return Err(ProxyError::InvalidHost(
                "host contains disallowed control characters".to_string(),
            ));
        }
        return Ok(());
    }

    validate_host_strict(&cfg.host)?;
    if cfg.port == 0 {
        return Err(ProxyError::InvalidPort(0));
    }

    let probe_url = format!(
        "{}://{}:{}",
        cfg.scheme.as_str(),
        format_host_for_url(&cfg.host),
        cfg.port
    );
    let parsed = reqwest::Url::parse(&probe_url)
        .map_err(|_| ProxyError::InvalidUrl("failed to parse proxy host/port URL".to_string()))?;
    if parsed.host_str().is_none() || parsed.port() != Some(cfg.port) {
        return Err(ProxyError::InvalidUrl(
            "proxy URL host or port mismatch".to_string(),
        ));
    }

    Ok(())
}

/// Encrypts `cfg.password` with Windows DPAPI for safe JSON persistence in SQLite `settings`.
pub fn encrypt_for_storage(cfg: &ProxyConfig) -> Result<StoredProxyConfig, ProxyError> {
    validate_proxy_config(cfg)?;
    let password_dpapi_b64 = match &cfg.password {
        Some(pw) => {
            let ct = protect_secret(pw.as_bytes()).map_err(|e| ProxyError::Dpapi(e.to_string()))?;
            Some(base64_encode(&ct))
        }
        None => None,
    };

    Ok(StoredProxyConfig {
        mode: cfg.mode,
        scheme: cfg.scheme,
        host: cfg.host.clone(),
        port: cfg.port,
        username: cfg.username.clone(),
        password_dpapi_b64,
        no_proxy: cfg.no_proxy.clone(),
    })
}

/// Decrypts a [`StoredProxyConfig`] from SQLite back into a validated [`ProxyConfig`].
pub fn decrypt_from_storage(stored: &StoredProxyConfig) -> Result<ProxyConfig, ProxyError> {
    let password = match &stored.password_dpapi_b64 {
        Some(b64) if !b64.is_empty() => {
            let ct = base64_decode(b64)?;
            let mut pt = unprotect_secret(&ct).map_err(|e| ProxyError::Dpapi(e.to_string()))?;
            let decoded = String::from_utf8(pt.clone()).map_err(|_| {
                ProxyError::Dpapi("decrypted password is not valid UTF-8".to_string())
            });
            pt.fill(0);
            Some(decoded?)
        }
        _ => None,
    };

    let cfg = ProxyConfig {
        mode: stored.mode,
        scheme: stored.scheme,
        host: stored.host.clone(),
        port: stored.port,
        username: stored.username.clone(),
        password,
        no_proxy: stored.no_proxy.clone(),
    };
    validate_proxy_config(&cfg)?;
    Ok(cfg)
}

fn normalize_match_host(raw: &str) -> String {
    let trimmed = raw.trim();
    let unbracketed = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);
    unbracketed.trim_end_matches('.').to_ascii_lowercase()
}

/// Returns `true` if `host` should bypass the configured proxy.
///
/// Handles `localhost`, `127.0.0.1`, `::1` (including `[::1]`), exact hosts,
/// `.suffix` (matches suffix and subdomains), `*.suffix` (matches subdomains),
/// `*`, `<local>`, and case-insensitive matching.
pub fn should_bypass_host(cfg: &ProxyConfig, host: &str) -> bool {
    if cfg.mode == ProxyMode::Direct {
        return true;
    }

    let norm_host = normalize_match_host(host);
    if norm_host.is_empty() {
        return false;
    }

    for raw_entry in &cfg.no_proxy {
        let trimmed = raw_entry.trim().to_ascii_lowercase();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "*" {
            return true;
        }
        if trimmed == "<local>" {
            if !norm_host.contains('.') || norm_host == "127.0.0.1" || norm_host == "::1" {
                return true;
            }
            continue;
        }
        if let Some(suffix) = trimmed.strip_prefix("*.") {
            let clean_suffix = suffix.trim_end_matches('.');
            if !clean_suffix.is_empty() && norm_host.ends_with(&format!(".{clean_suffix}")) {
                return true;
            }
            continue;
        }
        if let Some(suffix) = trimmed.strip_prefix('.') {
            let clean_suffix = suffix.trim_end_matches('.');
            if !clean_suffix.is_empty()
                && (norm_host == clean_suffix || norm_host.ends_with(&format!(".{clean_suffix}")))
            {
                return true;
            }
            continue;
        }

        let norm_entry = normalize_match_host(&trimmed);
        if norm_host == norm_entry {
            return true;
        }
    }

    false
}

fn build_proxy_url_string(cfg: &ProxyConfig, use_socks5h: bool) -> Result<String, ProxyError> {
    validate_proxy_config(cfg)?;
    let scheme = match cfg.scheme {
        ProxyScheme::Http => "http",
        ProxyScheme::Https => "https",
        ProxyScheme::Socks5 => {
            if use_socks5h {
                "socks5h"
            } else {
                "socks5"
            }
        }
    };
    let host_part = format_host_for_url(&cfg.host);
    let url = match (&cfg.username, &cfg.password) {
        (Some(user), Some(pass)) if !user.is_empty() => {
            let enc_user = utf8_percent_encode(user, USERINFO_ENCODE_SET);
            let enc_pass = utf8_percent_encode(pass, USERINFO_ENCODE_SET);
            format!("{scheme}://{enc_user}:{enc_pass}@{host_part}:{}", cfg.port)
        }
        (Some(user), None) if !user.is_empty() => {
            let enc_user = utf8_percent_encode(user, USERINFO_ENCODE_SET);
            format!("{scheme}://{enc_user}@{host_part}:{}", cfg.port)
        }
        _ => format!("{scheme}://{host_part}:{}", cfg.port),
    };
    // Final safety sanity check: constructed URL must never start with '-' or contain whitespace/controls.
    if url.starts_with('-') || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(ProxyError::InvalidUrl(
            "constructed proxy URL failed safety checks".to_string(),
        ));
    }
    Ok(url)
}

/// Builds a [`reqwest::Proxy`] for `Manual` mode, wiring Basic Auth (or SOCKS5 userinfo)
/// and the [`should_bypass_host`] predicate.
///
/// Returns `Ok(None)` for [`ProxyMode::Direct`] (caller must apply `.no_proxy()`) and
/// [`ProxyMode::System`] (reqwest uses OS/environment proxy by default).
pub fn to_reqwest_proxy(cfg: &ProxyConfig) -> Result<Option<reqwest::Proxy>, ProxyError> {
    validate_proxy_config(cfg)?;
    if cfg.mode != ProxyMode::Manual {
        return Ok(None);
    }

    let proxy_url_str = match cfg.scheme {
        // For SOCKS5, reqwest reads username/password from the proxy URL itself and
        // `socks5h://` resolves destination hostnames on the proxy side.
        ProxyScheme::Socks5 => build_proxy_url_string(cfg, true)?,
        // For HTTP/HTTPS, keep credentials out of the URL and wire them via `.basic_auth(...)`.
        ProxyScheme::Http | ProxyScheme::Https => format!(
            "{}://{}:{}",
            cfg.scheme.as_str(),
            format_host_for_url(&cfg.host),
            cfg.port
        ),
    };

    let parsed_proxy_url = reqwest::Url::parse(&proxy_url_str)
        .map_err(|_| ProxyError::InvalidUrl("failed to parse constructed proxy URL".to_string()))?;

    let bypass_cfg = ProxyConfig {
        mode: cfg.mode,
        scheme: cfg.scheme,
        host: cfg.host.clone(),
        port: cfg.port,
        username: None,
        password: None,
        no_proxy: cfg.no_proxy.clone(),
    };

    let mut proxy = reqwest::Proxy::custom(move |target_url| {
        if let Some(host) = target_url.host_str() {
            if should_bypass_host(&bypass_cfg, host) {
                return None;
            }
        }
        Some(parsed_proxy_url.clone())
    });

    if matches!(cfg.scheme, ProxyScheme::Http | ProxyScheme::Https) {
        if let Some(ref user) = cfg.username {
            if !user.is_empty() {
                let pass = cfg.password.as_deref().unwrap_or("");
                proxy = proxy.basic_auth(user, pass);
            }
        }
    }

    Ok(Some(proxy))
}

/// Returns a display-safe proxy URL with any password replaced by `[REDACTED]`.
pub fn to_safe_display_url(cfg: &ProxyConfig) -> Result<Option<String>, ProxyError> {
    validate_proxy_config(cfg)?;
    if cfg.mode != ProxyMode::Manual {
        return Ok(None);
    }
    let scheme = cfg.scheme.as_str();
    let host_part = format_host_for_url(&cfg.host);
    let display = match (&cfg.username, &cfg.password) {
        (Some(user), Some(_)) if !user.is_empty() => {
            let enc_user = utf8_percent_encode(user, USERINFO_ENCODE_SET);
            format!("{scheme}://{enc_user}:[REDACTED]@{host_part}:{}", cfg.port)
        }
        (Some(user), None) if !user.is_empty() => {
            let enc_user = utf8_percent_encode(user, USERINFO_ENCODE_SET);
            format!("{scheme}://{enc_user}@{host_part}:{}", cfg.port)
        }
        _ => format!("{scheme}://{host_part}:{}", cfg.port),
    };
    Ok(Some(display))
}

/// Returns CLI arguments to pass to `yt-dlp` (ALWAYS before `-- <url>`).
pub fn yt_dlp_proxy_args(cfg: &ProxyConfig) -> Result<Vec<String>, ProxyError> {
    validate_proxy_config(cfg)?;
    match cfg.mode {
        ProxyMode::Manual => Ok(vec![
            "--proxy".to_string(),
            build_proxy_url_string(cfg, false)?,
        ]),
        ProxyMode::Direct => Ok(vec!["--proxy".to_string(), String::new()]),
        ProxyMode::System => Ok(Vec::new()),
    }
}

/// Returns CLI arguments to pass to `N_m3u8DL-RE` (ALWAYS before `-- <url>`).
pub fn n_m3u8dl_proxy_args(cfg: &ProxyConfig) -> Result<Vec<String>, ProxyError> {
    validate_proxy_config(cfg)?;
    match cfg.mode {
        ProxyMode::Manual => Ok(vec![
            "--custom-proxy".to_string(),
            build_proxy_url_string(cfg, false)?,
        ]),
        ProxyMode::Direct => Ok(vec!["--use-system-proxy".to_string(), "false".to_string()]),
        ProxyMode::System => Ok(Vec::new()),
    }
}

/// Returns the proxy URL for `librqbit` 9.1 `SessionOptions.connect.proxy_url`.
///
/// `librqbit` 9.1 (`ConnectionOptions::proxy_url` -> `SocksProxyConfig::parse`) only supports
/// `socks5://` / `socks5h://` URLs and rejects HTTP/HTTPS proxy schemes. Accordingly, this returns
/// `Ok(Some("socks5h://..."))` for `ProxyMode::Manual` + `ProxyScheme::Socks5`, and `Ok(None)`
/// for `Direct`, `System`, or HTTP/HTTPS manual proxies.
pub fn librqbit_proxy_url(cfg: &ProxyConfig) -> Result<Option<String>, ProxyError> {
    validate_proxy_config(cfg)?;
    match (cfg.mode, cfg.scheme) {
        (ProxyMode::Manual, ProxyScheme::Socks5) => Ok(Some(build_proxy_url_string(cfg, true)?)),
        _ => Ok(None),
    }
}

/// Redacts embedded proxy URL userinfo credentials (`scheme://user:pass@host`),
/// sensitive HTTP headers (`Authorization`, `Proxy-Authorization`, `Cookie`, etc.),
/// and any raw or percent-encoded password from `cfg` so errors/logs never leak secrets.
pub fn redact_proxy_secrets(input: &str, cfg: Option<&ProxyConfig>) -> String {
    let mut text = crate::secrets::redact_log_line(input);

    // Mask credentials inside any URL authority (`scheme://user:pass@host`).
    let mut masked = String::with_capacity(text.len());
    let mut cursor = 0usize;
    while let Some(rel_sep) = text[cursor..].find("://") {
        let authority_start = cursor + rel_sep + 3;
        masked.push_str(&text[cursor..authority_start]);

        let rest = &text[authority_start..];
        let authority_end_rel = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#' | '"' | '\'' | ')'))
            .unwrap_or(rest.len());
        let authority = &rest[..authority_end_rel];

        if let Some(at_idx) = authority.rfind('@') {
            let userinfo = &authority[..at_idx];
            let host_part = &authority[at_idx + 1..];
            if let Some((user, _pass)) = userinfo.split_once(':') {
                masked.push_str(user);
                masked.push_str(":[REDACTED]@");
            } else {
                masked.push_str("[REDACTED]@");
            }
            masked.push_str(host_part);
        } else {
            masked.push_str(authority);
        }
        cursor = authority_start + authority_end_rel;
    }
    masked.push_str(&text[cursor..]);
    text = masked;

    if let Some(pw) = cfg
        .and_then(|c| c.password.as_deref())
        .filter(|p| !p.is_empty())
    {
        let encoded = utf8_percent_encode(pw, USERINFO_ENCODE_SET).to_string();
        if !encoded.is_empty() {
            text = text.replace(&encoded, "[REDACTED]");
        }
        text = text.replace(pw, "[REDACTED]");
    }

    text
}
