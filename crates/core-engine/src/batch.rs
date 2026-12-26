use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue, RANGE};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::proxy::redact_proxy_secrets;
use crate::security::{validate_download_or_magnet_url, validate_download_url, SecurityError};
use crate::tools::{build_platform_http_client_with_options, HttpClientOptions};

pub const MAX_BATCH_URLS: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedBatchSequence {
    pub prefix: String,
    pub suffix: String,
    pub start: u64,
    pub pad_width: usize,
    pub sample_pattern: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartProbeResult {
    pub matched_pattern: String,
    pub pad_width: usize,
    pub sample_url: String,
    pub status_code: u16,
}

#[derive(Debug, Error)]
pub enum BatchError {
    #[error("Invalid batch pattern: {0}")]
    InvalidPattern(String),
    #[error("Batch expansion produces {requested} URLs, exceeding maximum of {max}")]
    TooManyUrls { requested: usize, max: usize },
    #[error("Invalid URL in batch: {0}")]
    InvalidUrl(#[from] SecurityError),
    #[error("HTTP probe error: {0}")]
    Http(String),
    #[error("No padding candidate returned HTTP 200/206 for {0}")]
    NoMatch(String),
}

/// Detects the rightmost ASCII digit run in the final path segment of an HTTP(S) URL.
pub fn detect_numeric_sequence(url: &str) -> Option<DetectedBatchSequence> {
    validate_download_url(url).ok()?;

    let scheme_sep = url.find("://")?;
    let after_scheme = scheme_sep + 3;
    let path_end = url[after_scheme..]
        .find(['?', '#'])
        .map(|idx| after_scheme + idx)
        .unwrap_or(url.len());

    let authority_and_path = &url[after_scheme..path_end];
    let first_slash = authority_and_path.find('/')?;
    let last_slash_rel = authority_and_path.rfind('/')?;
    if last_slash_rel < first_slash {
        return None;
    }

    let seg_start = after_scheme + last_slash_rel + 1;
    let segment = &url[seg_start..path_end];

    // Prefer digits in the filename stem so extensions like `.mp4`/`.7z` aren't mistaken for
    // sequence numbers, while still supporting purely numeric split-archive extensions (`.001`).
    let search_slice = match segment.rfind('.') {
        Some(dot) if dot > 0 => {
            let stem = &segment[..dot];
            let ext = &segment[dot + 1..];
            if stem.bytes().any(|b| b.is_ascii_digit()) {
                stem
            } else if !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_digit()) {
                segment
            } else {
                return None;
            }
        }
        _ => segment,
    };

    let bytes = search_slice.as_bytes();
    let end_rel = bytes.iter().rposition(u8::is_ascii_digit)? + 1;
    let mut start_rel = end_rel - 1;
    while start_rel > 0 && bytes[start_rel - 1].is_ascii_digit() {
        start_rel -= 1;
    }

    let digits = &search_slice[start_rel..end_rel];
    let start: u64 = digits.parse().ok()?;
    let pad_width = if digits.len() > 1 && digits.starts_with('0') {
        digits.len()
    } else {
        1
    };

    let abs_start = seg_start + start_rel;
    let abs_end = seg_start + end_rel;
    let prefix = url[..abs_start].to_string();
    let suffix = url[abs_end..].to_string();
    let sample_end = start.saturating_add(9);
    let sample_pattern = format!("{prefix}[{start:0pad_width$}-{sample_end:0pad_width$}]{suffix}");

    Some(DetectedBatchSequence {
        prefix,
        suffix,
        start,
        pad_width,
        sample_pattern,
    })
}

enum PatternSegment {
    Literal(String),
    Choices(Vec<String>),
}

fn parse_bracket_choices(expr: &str) -> Result<Vec<String>, BatchError> {
    let (range_part, step) = match expr.split_once(':') {
        Some((range, step_str)) => {
            if step_str.is_empty() || !step_str.bytes().all(|b| b.is_ascii_digit()) {
                return Err(BatchError::InvalidPattern(format!(
                    "invalid step in '[{expr}]'"
                )));
            }
            let parsed_step: usize = step_str
                .parse()
                .map_err(|_| BatchError::InvalidPattern(format!("invalid step in '[{expr}]'")))?;
            if parsed_step == 0 {
                return Err(BatchError::InvalidPattern(
                    "batch range step must be >= 1".to_string(),
                ));
            }
            (range, parsed_step)
        }
        None => (expr, 1usize),
    };

    let (start_tok, end_tok) = range_part
        .split_once('-')
        .ok_or_else(|| BatchError::InvalidPattern(format!("missing '-' in '[{expr}]'")))?;

    if start_tok.is_empty() || end_tok.is_empty() {
        return Err(BatchError::InvalidPattern(format!(
            "empty range bound in '[{expr}]'"
        )));
    }

    // Numeric range
    if start_tok.bytes().all(|b| b.is_ascii_digit()) && end_tok.bytes().all(|b| b.is_ascii_digit())
    {
        let start: u64 = start_tok
            .parse()
            .map_err(|_| BatchError::InvalidPattern(format!("invalid start in '[{expr}]'")))?;
        let end: u64 = end_tok
            .parse()
            .map_err(|_| BatchError::InvalidPattern(format!("invalid end in '[{expr}]'")))?;
        if start > end {
            return Err(BatchError::InvalidPattern(format!(
                "range start {start} > end {end} in '[{expr}]'"
            )));
        }

        let step_u64 = step as u64;
        let count_u64 = ((end - start) / step_u64).saturating_add(1);
        if count_u64 > MAX_BATCH_URLS as u64 {
            return Err(BatchError::TooManyUrls {
                requested: usize::try_from(count_u64).unwrap_or(usize::MAX),
                max: MAX_BATCH_URLS,
            });
        }

        let pad_width = if start_tok.len() > 1 && start_tok.starts_with('0') {
            start_tok.len()
        } else {
            0
        };

        let mut out = Vec::with_capacity(count_u64 as usize);
        let mut cur = start;
        while cur <= end {
            if pad_width > 0 {
                out.push(format!("{cur:0pad_width$}"));
            } else {
                out.push(cur.to_string());
            }
            match cur.checked_add(step_u64) {
                Some(next) => cur = next,
                None => break,
            }
        }
        return Ok(out);
    }

    // Alphabetic single-character range ([a-z] or [A-Z])
    if start_tok.len() == 1 && end_tok.len() == 1 {
        let s = start_tok.as_bytes()[0];
        let e = end_tok.as_bytes()[0];
        let both_lower = s.is_ascii_lowercase() && e.is_ascii_lowercase();
        let both_upper = s.is_ascii_uppercase() && e.is_ascii_uppercase();
        if (both_lower || both_upper) && s <= e {
            let out: Vec<String> = (s..=e)
                .step_by(step)
                .map(|b| (b as char).to_string())
                .collect();
            return Ok(out);
        }
    }

    Err(BatchError::InvalidPattern(format!(
        "unsupported range expression '[{expr}]'"
    )))
}

/// Expands numeric (`[001-100]`, `[01-20:2]`) and alphabetic (`[a-z]`, `[A-Z:2]`) batch ranges.
/// Supports multiple bracket expressions (cartesian product) capped at [`MAX_BATCH_URLS`].
pub fn expand_batch_pattern(pattern: &str) -> Result<Vec<String>, BatchError> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return Err(BatchError::InvalidPattern(
            "empty batch pattern".to_string(),
        ));
    }

    // Preserve IPv6 literal host brackets such as `http://[::1]:8080/...`
    let authority_end = trimmed
        .find("://")
        .map(|idx| {
            let rest = &trimmed[idx + 3..];
            rest.find('/').map(|s| idx + 3 + s).unwrap_or(trimmed.len())
        })
        .unwrap_or(0);

    let mut segments = Vec::new();
    let mut cursor = 0usize;
    let bytes = trimmed.as_bytes();

    while cursor < bytes.len() {
        if let Some(rel_open) = trimmed[cursor..].find('[') {
            let open_idx = cursor + rel_open;
            if open_idx > cursor {
                let lit = &trimmed[cursor..open_idx];
                if lit.contains(']') {
                    return Err(BatchError::InvalidPattern(
                        "unmatched ']' in batch pattern".to_string(),
                    ));
                }
                segments.push(PatternSegment::Literal(lit.to_string()));
            }

            let Some(rel_close) = trimmed[open_idx + 1..].find(']') else {
                return Err(BatchError::InvalidPattern(
                    "unclosed '[' in batch pattern".to_string(),
                ));
            };
            let close_idx = open_idx + 1 + rel_close;
            let inner = &trimmed[open_idx + 1..close_idx];

            if close_idx < authority_end && inner.contains(':') && !inner.contains('-') {
                segments.push(PatternSegment::Literal(
                    trimmed[open_idx..=close_idx].to_string(),
                ));
            } else {
                let choices = parse_bracket_choices(inner)?;
                segments.push(PatternSegment::Choices(choices));
            }
            cursor = close_idx + 1;
        } else {
            let tail = &trimmed[cursor..];
            if tail.contains(']') {
                return Err(BatchError::InvalidPattern(
                    "unmatched ']' in batch pattern".to_string(),
                ));
            }
            segments.push(PatternSegment::Literal(tail.to_string()));
            break;
        }
    }

    let mut total_count: usize = 1;
    for seg in &segments {
        if let PatternSegment::Choices(choices) = seg {
            total_count = total_count.saturating_mul(choices.len());
            if total_count > MAX_BATCH_URLS {
                return Err(BatchError::TooManyUrls {
                    requested: total_count,
                    max: MAX_BATCH_URLS,
                });
            }
        }
    }

    let mut expanded = vec![String::new()];
    for seg in segments {
        match seg {
            PatternSegment::Literal(lit) => {
                for item in &mut expanded {
                    item.push_str(&lit);
                }
            }
            PatternSegment::Choices(choices) => {
                let mut next = Vec::with_capacity(expanded.len() * choices.len());
                for prefix in &expanded {
                    for choice in &choices {
                        let mut combined = String::with_capacity(prefix.len() + choice.len());
                        combined.push_str(prefix);
                        combined.push_str(choice);
                        next.push(combined);
                    }
                }
                expanded = next;
            }
        }
    }

    let mut validated = Vec::with_capacity(expanded.len());
    for candidate in expanded {
        let parsed = validate_download_url(&candidate)?;
        validated.push(parsed.as_str().to_string());
    }
    Ok(validated)
}

fn build_header_map(headers: &BTreeMap<String, String>) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (k, v) in headers {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.trim().as_bytes()),
            HeaderValue::from_str(v.trim()),
        ) {
            map.insert(name, val);
        }
    }
    map
}

/// Probes a wildcard URL template (e.g. `https://site.com/lec-*.mp4`) against `1`, `01`, `001`,
/// and `0001` via HTTP `HEAD` (falling back to `GET` with `Range: bytes=0-0` on `405`/`501`).
pub async fn smart_probe_padding(
    wildcard_url: &str,
    headers: &BTreeMap<String, String>,
) -> Result<SmartProbeResult, BatchError> {
    smart_probe_padding_with_options(
        wildcard_url,
        headers,
        &HttpClientOptions {
            connect_timeout: Duration::from_secs(10),
            ..Default::default()
        },
    )
    .await
}

/// Probes a wildcard URL template using custom [`HttpClientOptions`] (proxy and optional HTTP/2).
pub async fn smart_probe_padding_with_options(
    wildcard_url: &str,
    headers: &BTreeMap<String, String>,
    client_opts: &HttpClientOptions,
) -> Result<SmartProbeResult, BatchError> {
    const CANDIDATES: &[(&str, usize, &str)] = &[
        ("1", 1, "[1-10]"),
        ("01", 2, "[01-10]"),
        ("001", 3, "[001-010]"),
        ("0001", 4, "[0001-0010]"),
    ];

    let trimmed = wildcard_url.trim();
    if trimmed.matches('*').count() != 1 {
        return Err(BatchError::InvalidPattern(
            "wildcard URL must contain exactly one '*'".to_string(),
        ));
    }

    let client = build_platform_http_client_with_options(client_opts).map_err(|e| {
        BatchError::Http(redact_proxy_secrets(
            &e.to_string(),
            client_opts.proxy.as_ref(),
        ))
    })?;
    let header_map = build_header_map(headers);

    for &(sample_token, pad_width, range_token) in CANDIDATES {
        let sample_candidate = trimmed.replacen('*', sample_token, 1);
        let parsed = validate_download_url(&sample_candidate)?;

        let head_resp = client
            .head(parsed.clone())
            .headers(header_map.clone())
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| {
                BatchError::Http(redact_proxy_secrets(
                    &format!("HEAD probe failed for {parsed}: {e}"),
                    client_opts.proxy.as_ref(),
                ))
            })?;

        let status = head_resp.status().as_u16();
        if status == 200 || status == 206 {
            return Ok(SmartProbeResult {
                matched_pattern: trimmed.replacen('*', range_token, 1),
                pad_width,
                sample_url: parsed.as_str().to_string(),
                status_code: status,
            });
        }

        if status == 405 || status == 501 {
            let mut get_headers = header_map.clone();
            get_headers.insert(RANGE, HeaderValue::from_static("bytes=0-0"));
            let get_resp = client
                .get(parsed.clone())
                .headers(get_headers)
                .timeout(Duration::from_secs(10))
                .send()
                .await
                .map_err(|e| {
                    BatchError::Http(redact_proxy_secrets(
                        &format!("GET probe failed for {parsed}: {e}"),
                        client_opts.proxy.as_ref(),
                    ))
                })?;
            let get_status = get_resp.status().as_u16();
            if get_status == 200 || get_status == 206 {
                return Ok(SmartProbeResult {
                    matched_pattern: trimmed.replacen('*', range_token, 1),
                    pad_width,
                    sample_url: parsed.as_str().to_string(),
                    status_code: get_status,
                });
            }
        }
    }

    Err(BatchError::NoMatch(trimmed.to_string()))
}

/// Parses a newline-delimited list of HTTP(S) URLs and magnet URIs, skipping blanks/comments,
/// validating each entry, deduplicating in order, and capping at [`MAX_BATCH_URLS`].
pub fn parse_url_list(raw_text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for line in raw_text.lines() {
        if out.len() >= MAX_BATCH_URLS {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Ok(validated) = validate_download_or_magnet_url(trimmed) {
            if seen.insert(validated.clone()) {
                out.push(validated);
            }
        }
    }

    out
}
