use thiserror::Error;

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
