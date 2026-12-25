use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MIN_SITE_RULE_CONNECTIONS: u32 = 1;
pub const MAX_SITE_RULE_CONNECTIONS: u32 = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteRule {
    pub id: i64,
    pub host_pattern: String,
    pub enabled: bool,
    pub max_connections: Option<u32>,
    pub speed_limit_bps: Option<u64>,
    pub save_dir: Option<String>,
    pub custom_headers_json: Option<String>,
    pub disable_floating_button: bool,
    pub bypass_interception: bool,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewSiteRule {
    pub host_pattern: String,
    pub enabled: bool,
    pub max_connections: Option<u32>,
    pub speed_limit_bps: Option<u64>,
    pub save_dir: Option<String>,
    pub custom_headers_json: Option<String>,
    pub disable_floating_button: bool,
    pub bypass_interception: bool,
    pub notes: Option<String>,
}

impl Default for NewSiteRule {
    fn default() -> Self {
        Self {
            host_pattern: String::new(),
            enabled: true,
            max_connections: None,
            speed_limit_bps: None,
            save_dir: None,
            custom_headers_json: None,
            disable_floating_button: false,
            bypass_interception: false,
            notes: None,
        }
    }
}

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum SiteRuleError {
    #[error("Invalid host pattern: {0}")]
    InvalidPattern(String),
    #[error("Invalid max_connections (must be 1..=32): {0}")]
    InvalidMaxConnections(u32),
    #[error("Invalid custom headers JSON: {0}")]
    InvalidHeaders(String),
    #[error("Invalid save directory: {0}")]
    InvalidSaveDir(String),
    #[error("Site rule error: {0}")]
    Other(String),
}

/// Normalizes a site host pattern (`example.com` or `*.example.com`).
///
/// Lowercases input, strips optional `http://` / `https://` scheme, path/query/fragment,
/// and trailing dot, and rejects empty, whitespace, control characters, or invalid DNS labels.
pub fn normalize_host_pattern(raw: &str) -> Result<String, SiteRuleError> {
    if raw.chars().any(char::is_control) {
        return Err(SiteRuleError::InvalidPattern(raw.to_string()));
    }

    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return Err(SiteRuleError::InvalidPattern(raw.to_string()));
    }

    let lower = trimmed.to_ascii_lowercase();
    let without_scheme = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(&lower);

    if without_scheme.contains("://") {
        return Err(SiteRuleError::InvalidPattern(raw.to_string()));
    }

    let authority = without_scheme.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') || authority.contains(':') {
        return Err(SiteRuleError::InvalidPattern(raw.to_string()));
    }

    let cleaned = authority.trim_end_matches('.');
    if cleaned.is_empty() {
        return Err(SiteRuleError::InvalidPattern(raw.to_string()));
    }

    let (is_wildcard, domain) = if let Some(rest) = cleaned.strip_prefix("*.") {
        (true, rest)
    } else if cleaned.contains('*') {
        return Err(SiteRuleError::InvalidPattern(raw.to_string()));
    } else {
        (false, cleaned)
    };

    if domain.is_empty() || domain.len() > 253 || domain.contains('*') {
        return Err(SiteRuleError::InvalidPattern(raw.to_string()));
    }

    for label in domain.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(SiteRuleError::InvalidPattern(raw.to_string()));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(SiteRuleError::InvalidPattern(raw.to_string()));
        }
        if !label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(SiteRuleError::InvalidPattern(raw.to_string()));
        }
    }

    if is_wildcard {
        Ok(format!("*.{domain}"))
    } else {
        Ok(domain.to_string())
    }
}

/// Validates and normalizes a [`NewSiteRule`].
pub fn validate_site_rule(rule: &NewSiteRule) -> Result<NewSiteRule, SiteRuleError> {
    let host_pattern = normalize_host_pattern(&rule.host_pattern)?;

    if let Some(conn) = rule.max_connections {
        if !(MIN_SITE_RULE_CONNECTIONS..=MAX_SITE_RULE_CONNECTIONS).contains(&conn) {
            return Err(SiteRuleError::InvalidMaxConnections(conn));
        }
    }

    let save_dir = match rule.save_dir.as_deref() {
        Some(raw) => {
            if raw.chars().any(char::is_control) {
                return Err(SiteRuleError::InvalidSaveDir(
                    "save_dir contains control characters".to_string(),
                ));
            }
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                let has_dotdot_segment = trimmed.split(['/', '\\']).any(|seg| seg == "..");
                let has_parent_component = Path::new(trimmed)
                    .components()
                    .any(|c| matches!(c, Component::ParentDir));
                if has_dotdot_segment || has_parent_component {
                    return Err(SiteRuleError::InvalidSaveDir(
                        "save_dir must not contain '..' path traversal".to_string(),
                    ));
                }
                Some(trimmed.to_string())
            }
        }
        None => None,
    };

    let custom_headers_json = match rule.custom_headers_json.as_deref() {
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => {
            let parsed: serde_json::Value = serde_json::from_str(raw)
                .map_err(|e| SiteRuleError::InvalidHeaders(format!("invalid JSON: {e}")))?;
            let serde_json::Value::Object(obj) = parsed else {
                return Err(SiteRuleError::InvalidHeaders(
                    "custom_headers_json must be a JSON object of string -> string".to_string(),
                ));
            };

            let mut canonical = BTreeMap::new();
            for (name, val) in obj {
                if name.is_empty()
                    || name
                        .chars()
                        .any(|c| c.is_control() || c.is_whitespace() || c == ':')
                {
                    return Err(SiteRuleError::InvalidHeaders(format!(
                        "invalid header name '{name}'"
                    )));
                }
                let serde_json::Value::String(val_str) = val else {
                    return Err(SiteRuleError::InvalidHeaders(format!(
                        "header '{name}' value must be a string"
                    )));
                };
                if val_str
                    .chars()
                    .any(|c| c == '\r' || c == '\n' || c.is_control())
                {
                    return Err(SiteRuleError::InvalidHeaders(format!(
                        "header '{name}' value contains forbidden control or CR/LF characters"
                    )));
                }
                canonical.insert(name, val_str);
            }

            let serialized = serde_json::to_string(&canonical)
                .map_err(|e| SiteRuleError::InvalidHeaders(e.to_string()))?;
            Some(serialized)
        }
        None => None,
    };

    let notes = rule
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    Ok(NewSiteRule {
        host_pattern,
        enabled: rule.enabled,
        max_connections: rule.max_connections,
        speed_limit_bps: rule.speed_limit_bps,
        save_dir,
        custom_headers_json,
        disable_floating_button: rule.disable_floating_button,
        bypass_interception: rule.bypass_interception,
        notes,
    })
}

fn extract_target_host(url_or_host: &str) -> Option<String> {
    let trimmed = url_or_host.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }

    let parsed = reqwest::Url::parse(trimmed)
        .or_else(|_| reqwest::Url::parse(&format!("https://{trimmed}")))
        .ok()?;
    let host = parsed
        .host_str()?
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

/// Matches the highest-priority enabled [`SiteRule`] for `url_or_host`.
///
/// Precedence: exact host match > longest wildcard subdomain suffix match > lower `id`.
pub fn match_site_rule<'a>(rules: &'a [SiteRule], url_or_host: &str) -> Option<&'a SiteRule> {
    let target_host = extract_target_host(url_or_host)?;

    type MatchRank = (bool, usize, Reverse<i64>);

    let mut best: Option<(MatchRank, &'a SiteRule)> = None;

    for rule in rules {
        if !rule.enabled {
            continue;
        }
        let Ok(pattern) = normalize_host_pattern(&rule.host_pattern) else {
            continue;
        };

        let rank = if let Some(suffix) = pattern.strip_prefix("*.") {
            let matches_sub = target_host.len() > suffix.len() + 1
                && target_host.ends_with(suffix)
                && target_host.as_bytes()[target_host.len() - suffix.len() - 1] == b'.';
            if !matches_sub {
                continue;
            }
            (false, suffix.len(), Reverse(rule.id))
        } else {
            if target_host != pattern {
                continue;
            }
            (true, pattern.len(), Reverse(rule.id))
        };

        if best.is_none_or(|(best_rank, _)| rank > best_rank) {
            best = Some((rank, rule));
        }
    }

    best.map(|(_, rule)| rule)
}
