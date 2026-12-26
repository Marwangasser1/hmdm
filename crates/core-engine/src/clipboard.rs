use std::collections::{HashMap, HashSet};
use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::security::validate_download_or_magnet_url;

const MAX_CLIPBOARD_BYTES: usize = 256 * 1024;

const DIRECT_FILE_EXTENSIONS: &[&str] = &[
    // Archives
    "zip", "rar", "7z", "tar", "gz", "bz2", "xz", "zst", "lz4", "cab",
    // Disk images & installers
    "iso", "img", "dmg", "vhd", "vhdx", "exe", "msi", "msix", "appx", "deb", "rpm", "appimage",
    "pkg", "apk", "xapk", "bin", // Documents
    "pdf", "epub", "djvu", "doc", "docx", "xls", "xlsx", "ppt", "pptx", // Video
    "mp4", "mkv", "webm", "mov", "avi", "m4v", "flv", "ts", "wmv", "ogv", // Audio
    "mp3", "m4a", "flac", "wav", "aac", "ogg", "opus", "wma", // Torrent files
    "torrent",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipboardCandidateKind {
    DirectFile { ext: String },
    MediaStream,
    Magnet,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardMonitorConfig {
    pub enabled: bool,
    pub capture_direct_files: bool,
    pub capture_media_urls: bool,
    pub capture_magnets: bool,
    pub ignored_domains: Vec<String>,
    pub dedupe_ttl_secs: u64,
}

impl Default for ClipboardMonitorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            capture_direct_files: true,
            capture_media_urls: true,
            capture_magnets: true,
            ignored_domains: Vec::new(),
            dedupe_ttl_secs: 60,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardCandidate {
    pub url: String,
    pub kind: ClipboardCandidateKind,
}

#[derive(Debug, Default)]
pub struct ClipboardMonitorState {
    seen: HashMap<String, u64>,
}

impl ClipboardMonitorState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks a URL copied from inside HMDM so the clipboard monitor does not re-trigger on it.
    pub fn mark_internal_copy(&mut self, url: &str, now_secs: u64) {
        let key = canonical_dedupe_key(url);
        if !key.is_empty() {
            self.seen.insert(key, now_secs);
        }
    }

    pub fn evaluate_text(
        &mut self,
        text: &str,
        now_secs: u64,
        cfg: &ClipboardMonitorConfig,
    ) -> Vec<ClipboardCandidate> {
        if !cfg.enabled {
            return Vec::new();
        }

        // Prune expired dedupe entries first.
        self.seen
            .retain(|_, &mut seen_at| now_secs.saturating_sub(seen_at) < cfg.dedupe_ttl_secs);

        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.len() > MAX_CLIPBOARD_BYTES {
            return Vec::new();
        }

        // Collect clean URL lines; reject prose or multi-paragraph chatter.
        let mut lines = Vec::new();
        for raw_line in trimmed.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if line.chars().any(char::is_whitespace) || !looks_like_uri_token(line) {
                return Vec::new();
            }
            lines.push(line);
        }

        if lines.is_empty() {
            return Vec::new();
        }

        let normalized_ignored: Vec<String> = cfg
            .ignored_domains
            .iter()
            .filter_map(|d| normalize_ignored_domain(d))
            .collect();

        let mut results = Vec::new();
        let mut batch_seen = HashSet::new();

        for line in lines {
            let Ok(validated) = validate_download_or_magnet_url(line) else {
                continue;
            };

            if !batch_seen.insert(validated.clone()) {
                continue;
            }

            if self.seen.contains_key(&validated) {
                continue;
            }

            let kind = if validated.len() >= 8 && validated[..8].eq_ignore_ascii_case("magnet:?") {
                if !cfg.capture_magnets {
                    continue;
                }
                ClipboardCandidateKind::Magnet
            } else {
                let Ok(parsed) = reqwest::Url::parse(&validated) else {
                    continue;
                };
                let Some(raw_host) = parsed.host_str() else {
                    continue;
                };
                if is_local_or_loopback_host(raw_host)
                    || is_ignored_host(raw_host, &normalized_ignored)
                {
                    continue;
                }

                let Some(classified) = classify_http_url(&parsed) else {
                    continue;
                };
                match classified {
                    ClipboardCandidateKind::DirectFile { .. } if !cfg.capture_direct_files => {
                        continue
                    }
                    ClipboardCandidateKind::MediaStream if !cfg.capture_media_urls => continue,
                    other => other,
                }
            };

            if cfg.dedupe_ttl_secs > 0 {
                self.seen.insert(validated.clone(), now_secs);
            }
            results.push(ClipboardCandidate {
                url: validated,
                kind,
            });
        }

        results
    }
}

fn canonical_dedupe_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    validate_download_or_magnet_url(trimmed).unwrap_or_else(|_| trimmed.to_string())
}

fn looks_like_uri_token(token: &str) -> bool {
    let Some((scheme, rest)) = token.split_once(':') else {
        return false;
    };
    if scheme.is_empty() || rest.is_empty() {
        return false;
    }
    let mut chars = scheme.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    first_ok && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn normalize_host_str(host: &str) -> String {
    host.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

fn is_local_or_loopback_host(raw_host: &str) -> bool {
    let host = normalize_host_str(raw_host);
    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host == "local"
        || host.ends_with(".local")
    {
        return true;
    }

    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => v4.is_loopback() || v4.is_unspecified(),
            IpAddr::V6(v6) => v6.is_loopback() || v6.is_unspecified(),
        };
    }

    false
}

fn normalize_ignored_domain(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let without_scheme = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(&lower);
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim_start_matches("*.")
        .trim_start_matches('.')
        .trim_end_matches('.');
    if authority.is_empty() {
        None
    } else {
        Some(authority.to_string())
    }
}

fn is_ignored_host(raw_host: &str, ignored_domains: &[String]) -> bool {
    let host = normalize_host_str(raw_host);
    ignored_domains
        .iter()
        .any(|dom| host_matches_domain(&host, dom))
}

fn host_matches_domain(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

fn classify_http_url(parsed: &reqwest::Url) -> Option<ClipboardCandidateKind> {
    let lower_path = parsed.path().to_ascii_lowercase();

    // HLS / DASH manifest streams.
    if lower_path.ends_with(".m3u8")
        || lower_path.contains(".m3u8/")
        || lower_path.ends_with(".mpd")
        || lower_path.contains(".mpd/")
    {
        return Some(ClipboardCandidateKind::MediaStream);
    }

    // Direct downloadable file extension on the final path segment.
    if let Some(ext) = extract_direct_file_extension(parsed.path()) {
        return Some(ClipboardCandidateKind::DirectFile { ext });
    }

    // Recognized media/video platform URL patterns.
    if let Some(host) = parsed.host_str() {
        if is_recognized_media_url(&normalize_host_str(host), parsed) {
            return Some(ClipboardCandidateKind::MediaStream);
        }
    }

    None
}

fn extract_direct_file_extension(path: &str) -> Option<String> {
    if path.ends_with('/') {
        return None;
    }
    let last_segment = path.rsplit('/').next()?;
    let (_, raw_ext) = last_segment.rsplit_once('.')?;
    if raw_ext.is_empty() || raw_ext.len() > 12 {
        return None;
    }
    let ext = raw_ext.to_ascii_lowercase();
    if DIRECT_FILE_EXTENSIONS.contains(&ext.as_str()) {
        Some(ext)
    } else {
        None
    }
}

fn has_non_empty_query_param(parsed: &reqwest::Url, key: &str) -> bool {
    parsed
        .query_pairs()
        .any(|(k, v)| k.eq_ignore_ascii_case(key) && !v.trim().is_empty())
}

fn non_empty_segments(parsed: &reqwest::Url) -> Vec<&str> {
    parsed
        .path_segments()
        .map(|segs| segs.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

fn is_recognized_media_url(host: &str, parsed: &reqwest::Url) -> bool {
    let segs = non_empty_segments(parsed);

    if host_matches_domain(host, "youtube.com") {
        return match segs.first().copied() {
            Some("watch") => has_non_empty_query_param(parsed, "v"),
            Some("playlist") => has_non_empty_query_param(parsed, "list"),
            Some("shorts" | "live" | "embed") => segs.len() >= 2,
            _ => false,
        };
    }

    if host == "youtu.be" {
        return !segs.is_empty();
    }

    if host_matches_domain(host, "vimeo.com") {
        return match segs.as_slice() {
            [first, ..] if first.chars().all(|c| c.is_ascii_digit()) => true,
            ["video", id, ..] if !id.is_empty() => true,
            ["channels", _, id, ..] if id.chars().all(|c| c.is_ascii_digit()) => true,
            _ => false,
        };
    }

    if host_matches_domain(host, "tiktok.com") {
        if matches!(host, "vm.tiktok.com" | "vt.tiktok.com") {
            return !segs.is_empty();
        }
        return segs.contains(&"video") || segs.contains(&"photo") || segs.first() == Some(&"t");
    }

    if host_matches_domain(host, "instagram.com") {
        return matches!(segs.first().copied(), Some("reel" | "reels" | "p" | "tv"))
            && segs.len() >= 2;
    }

    if host == "fb.watch" {
        return !segs.is_empty();
    }

    if host_matches_domain(host, "facebook.com") {
        if segs.first() == Some(&"watch") {
            return has_non_empty_query_param(parsed, "v") || segs.len() >= 2;
        }
        return segs.first() == Some(&"reel") && segs.len() >= 2
            || segs.contains(&"videos")
            || matches!(segs.as_slice(), ["share", "v" | "r", _, ..]);
    }

    if host_matches_domain(host, "x.com") || host_matches_domain(host, "twitter.com") {
        return segs.contains(&"status") && segs.len() >= 3;
    }

    if host_matches_domain(host, "dailymotion.com") {
        return segs.first() == Some(&"video") && segs.len() >= 2;
    }
    if host == "dai.ly" {
        return !segs.is_empty();
    }

    if host_matches_domain(host, "twitch.tv") {
        if host == "clips.twitch.tv" {
            return !segs.is_empty();
        }
        return (segs.first() == Some(&"videos") && segs.len() >= 2)
            || (segs.contains(&"clip") && segs.len() >= 3);
    }

    if host == "v.redd.it" {
        return !segs.is_empty();
    }
    if host_matches_domain(host, "reddit.com") {
        return segs.contains(&"comments") && segs.len() >= 4;
    }

    if host_matches_domain(host, "bilibili.com") {
        return segs.first() == Some(&"video") && segs.len() >= 2;
    }
    if host == "b23.tv" {
        return !segs.is_empty();
    }

    if host_matches_domain(host, "soundcloud.com") {
        return segs.len() >= 2
            && !matches!(
                segs[0],
                "discover" | "search" | "stream" | "settings" | "upload" | "you"
            );
    }

    false
}
