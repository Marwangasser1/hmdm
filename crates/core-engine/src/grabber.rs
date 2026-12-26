use std::collections::{BTreeMap, HashSet, VecDeque};
use std::time::Duration;

use percent_encoding::percent_decode_str;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::watch;

use crate::proxy::redact_proxy_secrets;
use crate::security::{validate_download_url, SecurityError};
use crate::tools::{build_platform_http_client_with_options, HttpClientOptions};

const MAX_HTML_BODY_BYTES: usize = 5 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrabberRequest {
    pub root_url: String,
    pub max_depth: u8,
    pub max_pages: usize,
    pub allowed_extensions: Vec<String>,
    pub same_origin_only: bool,
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrabbedLink {
    pub url: String,
    pub filename: String,
    pub extension: String,
    pub link_text: String,
    pub category: String,
    pub source_tag: String,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Error)]
pub enum GrabberError {
    #[error("Invalid crawl URL: {0}")]
    InvalidUrl(#[from] SecurityError),
    #[error("HTTP crawl error: {0}")]
    Http(String),
    #[error("Site crawl cancelled")]
    Cancelled,
}

/// Maps a file extension (with or without leading `.`) to an HMDM category identifier.
pub fn classify_link_category(ext: &str) -> &'static str {
    let normalized = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    match normalized.as_str() {
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" | "flv" | "ts" | "wmv" | "mpg" | "mpeg"
        | "3gp" | "m3u8" => "video",
        "mp3" | "m4a" | "flac" | "wav" | "aac" | "ogg" | "opus" | "wma" | "mid" | "midi" => "music",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "epub" | "csv"
        | "rtf" | "odt" | "ods" | "odp" | "md" => "documents",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "tgz" | "zst" | "iso" => "compressed",
        "exe" | "msi" | "msix" | "appx" | "dmg" | "deb" | "rpm" | "apk" | "bin" => "programs",
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" | "bmp" | "ico" | "avif" | "tiff"
        | "tif" => "images",
        _ => "other",
    }
}

fn decode_basic_html_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_html_tags(fragment: &str) -> String {
    let mut out = String::with_capacity(fragment.len());
    let mut in_tag = false;
    for ch in fragment.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    collapse_whitespace(&decode_basic_html_entities(&out))
}

fn find_tag_end(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut i = start;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => match b {
                b'"' | b'\'' => quote = Some(b),
                b'>' => return Some(i),
                _ => {}
            },
        }
        i += 1;
    }
    None
}

fn parse_attributes(attr_slice: &str) -> Vec<(String, String)> {
    let bytes = attr_slice.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut attrs = Vec::new();

    while i < len {
        while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        if i >= len {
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
        if name_start == i {
            i += 1;
            continue;
        }
        let name = attr_slice[name_start..i].to_ascii_lowercase();

        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }

        if i < len && bytes[i] == b'=' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= len {
                break;
            }
            let val = if bytes[i] == b'"' || bytes[i] == b'\'' {
                let quote = bytes[i];
                i += 1;
                let val_start = i;
                while i < len && bytes[i] != quote {
                    i += 1;
                }
                let slice = &attr_slice[val_start..i];
                if i < len {
                    i += 1;
                }
                slice
            } else {
                let val_start = i;
                while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                &attr_slice[val_start..i]
            };
            attrs.push((name, decode_basic_html_entities(val)));
        }
    }

    attrs
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || from + n.len() > h.len() {
        return None;
    }
    for i in from..=(h.len() - n.len()) {
        if h[i..i + n.len()].eq_ignore_ascii_case(n) {
            return Some(i);
        }
    }
    None
}

fn extract_filename_and_ext(url: &reqwest::Url) -> (String, String) {
    let last_seg = url
        .path_segments()
        .and_then(|mut segs| segs.next_back())
        .unwrap_or("");
    if last_seg.is_empty() {
        return (String::new(), String::new());
    }
    let decoded = percent_decode_str(last_seg)
        .decode_utf8_lossy()
        .into_owned();
    let ext = decoded
        .rfind('.')
        .filter(|&dot| dot > 0 && dot + 1 < decoded.len())
        .map(|dot| &decoded[dot + 1..])
        .filter(|e| e.len() <= 16 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    (decoded, ext)
}

fn push_resolved_link(
    base: &reqwest::Url,
    raw_ref: &str,
    link_text: &str,
    source_tag: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<GrabbedLink>,
) {
    let trimmed = raw_ref.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return;
    }
    let Ok(mut resolved) = base.join(trimmed) else {
        return;
    };
    if !matches!(resolved.scheme(), "http" | "https") {
        return;
    }
    resolved.set_fragment(None);
    let url_str = resolved.as_str().to_string();
    if validate_download_url(&url_str).is_err() {
        return;
    }
    if !seen.insert(url_str.clone()) {
        return;
    }
    let (filename, extension) = extract_filename_and_ext(&resolved);
    let category = classify_link_category(&extension).to_string();
    out.push(GrabbedLink {
        url: url_str,
        filename,
        extension,
        link_text: link_text.to_string(),
        category,
        source_tag: source_tag.to_string(),
        size_bytes: None,
    });
}

/// Extracts deduplicated HTTP(S) links from `<a>`, `<img>`, `<video>`, `<audio>`, and `<source>`
/// elements, resolving relative paths against `base_url` and stripping `#fragment`.
pub fn extract_links_from_html(base_url: &str, html: &str) -> Vec<GrabbedLink> {
    let Ok(mut base) = validate_download_url(base_url) else {
        return Vec::new();
    };

    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    while i < len {
        let Some(rel_lt) = html[i..].find('<') else {
            break;
        };
        let tag_start = i + rel_lt;

        // Skip HTML comments <!-- ... -->
        if html[tag_start..].starts_with("<!--") {
            if let Some(rel_end) = html[tag_start + 4..].find("-->") {
                i = tag_start + 4 + rel_end + 3;
                continue;
            }
            break;
        }

        let Some(tag_end) = find_tag_end(html, tag_start + 1) else {
            break;
        };

        let tag_inner = html[tag_start + 1..tag_end].trim();
        i = tag_end + 1;

        if tag_inner.is_empty() || tag_inner.starts_with('/') || tag_inner.starts_with('!') {
            continue;
        }

        let name_end = tag_inner
            .find(|c: char| c.is_ascii_whitespace() || c == '/')
            .unwrap_or(tag_inner.len());
        let tag_name = tag_inner[..name_end].to_ascii_lowercase();
        let attr_str = &tag_inner[name_end..];

        // Skip script/style raw text blocks so inline JS strings aren't scanned as tags.
        if tag_name == "script" {
            if let Some(close_pos) = find_ascii_case_insensitive(html, "</script", i) {
                if let Some(close_end) = find_tag_end(html, close_pos + 8) {
                    i = close_end + 1;
                } else {
                    break;
                }
            }
            continue;
        }
        if tag_name == "style" {
            if let Some(close_pos) = find_ascii_case_insensitive(html, "</style", i) {
                if let Some(close_end) = find_tag_end(html, close_pos + 7) {
                    i = close_end + 1;
                } else {
                    break;
                }
            }
            continue;
        }

        if tag_name == "base" {
            let attrs = parse_attributes(attr_str);
            if let Some((_, href)) = attrs.iter().find(|(k, _)| k == "href") {
                if let Ok(new_base) = base.join(href.trim()) {
                    if matches!(new_base.scheme(), "http" | "https") {
                        base = new_base;
                    }
                }
            }
            continue;
        }

        match tag_name.as_str() {
            "a" => {
                let attrs = parse_attributes(attr_str);
                let href = attrs
                    .iter()
                    .find(|(k, _)| k == "href")
                    .map(|(_, v)| v.as_str());
                let link_text = find_ascii_case_insensitive(html, "</a", i)
                    .map(|close_pos| strip_html_tags(&html[i..close_pos]))
                    .unwrap_or_default();
                if let Some(href_val) = href {
                    push_resolved_link(&base, href_val, &link_text, "a", &mut seen, &mut out);
                }
            }
            "img" | "video" | "audio" | "source" => {
                let attrs = parse_attributes(attr_str);
                let alt_text = attrs
                    .iter()
                    .find(|(k, _)| k == "alt" || k == "title")
                    .map(|(_, v)| collapse_whitespace(v))
                    .unwrap_or_default();
                for (k, v) in &attrs {
                    if k == "src" || k == "data-src" {
                        push_resolved_link(&base, v, &alt_text, &tag_name, &mut seen, &mut out);
                    }
                }
            }
            _ => {}
        }
    }

    out
}

/// Filters grabbed links by `allowed_extensions` (case-insensitive, optional leading `.`).
/// If `allowed_extensions` is empty, all links are kept.
pub fn filter_grabbed_links(
    links: Vec<GrabbedLink>,
    allowed_extensions: &[String],
) -> Vec<GrabbedLink> {
    if allowed_extensions.is_empty() {
        return links;
    }

    let allowed: HashSet<String> = allowed_extensions
        .iter()
        .map(|ext| ext.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|ext| !ext.is_empty())
        .collect();

    if allowed.is_empty() {
        return links;
    }

    links
        .into_iter()
        .filter(|link| {
            !link.extension.is_empty() && allowed.contains(&link.extension.to_ascii_lowercase())
        })
        .collect()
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

fn is_likely_html_page(link: &GrabbedLink) -> bool {
    if link.extension.is_empty() {
        return true;
    }
    matches!(
        link.extension.as_str(),
        "html" | "htm" | "xhtml" | "php" | "asp" | "aspx" | "jsp" | "cfm"
    )
}

fn origin_key(url: &reqwest::Url) -> (String, String, Option<u16>) {
    (
        url.scheme().to_ascii_lowercase(),
        url.host_str().unwrap_or_default().to_ascii_lowercase(),
        url.port_or_known_default(),
    )
}

/// Performs a bounded breadth-first HTML link crawl up to `req.max_depth.min(2)` and
/// `req.max_pages.clamp(1, 100)`, checking `cancel_rx` between page fetches.
pub async fn crawl_site_links(
    req: GrabberRequest,
    cancel_rx: watch::Receiver<bool>,
) -> Result<Vec<GrabbedLink>, GrabberError> {
    crawl_site_links_with_options(
        req,
        &HttpClientOptions {
            connect_timeout: Duration::from_secs(15),
            ..Default::default()
        },
        cancel_rx,
    )
    .await
}

/// Performs a bounded breadth-first HTML link crawl using custom [`HttpClientOptions`]
/// (proxy configuration and optional HTTP/2).
pub async fn crawl_site_links_with_options(
    req: GrabberRequest,
    client_opts: &HttpClientOptions,
    cancel_rx: watch::Receiver<bool>,
) -> Result<Vec<GrabbedLink>, GrabberError> {
    let mut root = validate_download_url(&req.root_url)?;
    root.set_fragment(None);

    let max_depth = req.max_depth.min(2);
    let max_pages = req.max_pages.clamp(1, 100);
    let root_origin = origin_key(&root);

    let client = build_platform_http_client_with_options(client_opts).map_err(|e| {
        GrabberError::Http(redact_proxy_secrets(
            &e.to_string(),
            client_opts.proxy.as_ref(),
        ))
    })?;
    let header_map = build_header_map(&req.headers);

    let mut queue = VecDeque::new();
    let mut visited_pages = HashSet::new();
    visited_pages.insert(root.as_str().to_string());
    queue.push_back((root, 0u8));

    let mut discovered = Vec::new();
    let mut seen_links = HashSet::new();
    let mut pages_fetched = 0usize;

    while let Some((page_url, depth)) = queue.pop_front() {
        if *cancel_rx.borrow() {
            return Err(GrabberError::Cancelled);
        }
        if pages_fetched >= max_pages {
            break;
        }

        let resp = match client
            .get(page_url.clone())
            .headers(header_map.clone())
            .timeout(Duration::from_secs(20))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) if depth == 0 => {
                return Err(GrabberError::Http(redact_proxy_secrets(
                    &format!("failed to fetch root page {page_url}: {e}"),
                    client_opts.proxy.as_ref(),
                )));
            }
            Err(_) => continue,
        };

        if !resp.status().is_success() {
            if depth == 0 {
                return Err(GrabberError::Http(format!(
                    "root page {page_url} returned HTTP {}",
                    resp.status()
                )));
            }
            continue;
        }

        let is_html = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|ct| {
                let lower = ct.to_ascii_lowercase();
                lower.contains("text/html") || lower.contains("application/xhtml+xml")
            })
            .unwrap_or(true);
        if !is_html {
            continue;
        }

        let final_url = resp.url().clone();
        let bytes = match resp.bytes().await {
            Ok(b) => b,
            Err(e) if depth == 0 => {
                return Err(GrabberError::Http(redact_proxy_secrets(
                    &format!("failed to read root page body {page_url}: {e}"),
                    client_opts.proxy.as_ref(),
                )));
            }
            Err(_) => continue,
        };
        pages_fetched += 1;

        let capped = if bytes.len() > MAX_HTML_BODY_BYTES {
            &bytes[..MAX_HTML_BODY_BYTES]
        } else {
            &bytes[..]
        };
        let html = String::from_utf8_lossy(capped);
        let page_links = extract_links_from_html(final_url.as_str(), &html);

        for link in page_links {
            if seen_links.insert(link.url.clone()) {
                discovered.push(link.clone());
            }

            if depth < max_depth && link.source_tag == "a" && is_likely_html_page(&link) {
                if let Ok(child_url) = reqwest::Url::parse(&link.url) {
                    if req.same_origin_only && origin_key(&child_url) != root_origin {
                        continue;
                    }
                    if visited_pages.insert(child_url.as_str().to_string()) {
                        queue.push_back((child_url, depth + 1));
                    }
                }
            }
        }
    }

    Ok(filter_grabbed_links(discovered, &req.allowed_extensions))
}
