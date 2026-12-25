use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rustls_platform_verifier::BuilderVerifierExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use zip::ZipArchive;

use crate::db::Database;
use crate::sidecars::yt_dlp::{
    decide_yt_dlp_update, parse_sha256sums_for_asset, UpdateDecision, YtDlpUpdateChannel,
};

const EMBEDDED_TOOLS_JSON: &str = include_str!("../config/tools.json");
const TOOL_META_FILE: &str = ".hmdm-tool-meta.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolEntry {
    pub version: String,
    pub archive_type: String,
    pub url: String,
    pub sha256: String,
    pub entrypoint: String,
    #[serde(default)]
    pub entrypoint_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolsManifest {
    pub schema_version: u32,
    pub tools: BTreeMap<String, ToolEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolInstallMeta {
    pub tool_name: String,
    pub version: String,
    pub archive_sha256: String,
    pub entrypoint: String,
    pub entrypoint_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ToolStatus {
    Missing,
    Installed {
        version: String,
        entrypoint_path: String,
    },
    Corrupted {
        version: String,
        reason: String,
    },
}

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Manifest JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("SHA-256 mismatch: expected {expected}, got {actual}")]
    HashMismatch { expected: String, actual: String },
    #[error("Unsafe archive entry path rejected: {0}")]
    UnsafeArchivePath(String),
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("Insecure or invalid tool URL rejected: {0}")]
    InsecureUrl(String),
    #[error("Missing tool entrypoint binary: {0}")]
    MissingEntrypoint(String),
    #[error("Missing or invalid tool metadata: {0}")]
    MissingMetadata(String),
}

impl ToolsManifest {
    pub fn embedded() -> Result<Self, ToolError> {
        Ok(serde_json::from_str(EMBEDDED_TOOLS_JSON)?)
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn compute_sha256_file(path: &Path) -> Result<String, ToolError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn verify_file_sha256(path: &Path, expected_hex: &str) -> Result<(), ToolError> {
    let actual = compute_sha256_file(path)?;
    let expected = expected_hex.to_ascii_lowercase();
    if actual != expected {
        return Err(ToolError::HashMismatch { expected, actual });
    }
    Ok(())
}

pub fn extract_zip_verified(
    archive_path: &Path,
    expected_sha256: &str,
    dest_dir: &Path,
) -> Result<(), ToolError> {
    verify_file_sha256(archive_path, expected_sha256)?;
    let file = File::open(archive_path)?;
    let mut archive = ZipArchive::new(file)?;
    std::fs::create_dir_all(dest_dir)?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(rel_path) = entry.enclosed_name() else {
            return Err(ToolError::UnsafeArchivePath(entry.name().to_string()));
        };
        let out_path = dest_dir.join(rel_path);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out_file = File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out_file)?;
        }
    }
    Ok(())
}

pub fn tool_install_dir(base_dir: &Path, tool_name: &str, version: &str) -> PathBuf {
    base_dir.join(tool_name).join(version)
}

pub fn resolve_tools_base_dir(
    exe_dir: Option<&Path>,
    local_appdata: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    crate::db::resolve_data_root(exe_dir, local_appdata).map(|root| root.join("tools"))
}

pub fn default_tools_base_dir() -> Option<PathBuf> {
    crate::db::current_data_root().map(|root| root.join("tools"))
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn safe_path_component(val: &str) -> Result<(), ToolError> {
    if val.is_empty()
        || val == "."
        || val == ".."
        || val.contains(['/', '\\', ':', '\0'])
        || val.chars().any(char::is_control)
    {
        return Err(ToolError::UnsafeArchivePath(val.to_string()));
    }
    let mut comps = Path::new(val).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(ToolError::UnsafeArchivePath(val.to_string())),
    }
}

fn safe_relative_path(rel: &str) -> Result<PathBuf, ToolError> {
    if rel.is_empty() || rel.contains(['\0', ':']) || rel.chars().any(char::is_control) {
        return Err(ToolError::UnsafeArchivePath(rel.to_string()));
    }
    let mut out = PathBuf::new();
    for segment in rel.split(['/', '\\']) {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(ToolError::UnsafeArchivePath(rel.to_string()));
        }
        out.push(segment);
    }
    if out.as_os_str().is_empty() {
        return Err(ToolError::UnsafeArchivePath(rel.to_string()));
    }
    let has_only_normal = out.components().all(|c| matches!(c, Component::Normal(_)));
    if !has_only_normal {
        return Err(ToolError::UnsafeArchivePath(rel.to_string()));
    }
    Ok(out)
}

struct TempPathGuard(Option<PathBuf>);

impl TempPathGuard {
    fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }

    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for TempPathGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(&path);
            } else if path.exists() {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

pub fn install_tool_from_archive(
    base_dir: &Path,
    tool_name: &str,
    entry: &ToolEntry,
    archive_path: &Path,
) -> Result<PathBuf, ToolError> {
    safe_path_component(tool_name)?;
    safe_path_component(&entry.version)?;
    let rel_entrypoint = safe_relative_path(&entry.entrypoint)?;
    if !entry.archive_type.eq_ignore_ascii_case("zip") {
        return Err(ToolError::UnsafeArchivePath(format!(
            "unsupported archive_type: {}",
            entry.archive_type
        )));
    }

    let tool_root = base_dir.join(tool_name);
    std::fs::create_dir_all(&tool_root)?;

    let unique = format!("{}-{}", std::process::id(), now_nanos());
    let staging_dir = tool_root.join(format!(".staging-{}-{unique}", entry.version));
    let mut staging_guard = TempPathGuard::new(staging_dir.clone());

    extract_zip_verified(archive_path, &entry.sha256, &staging_dir)?;

    let staged_entrypoint = staging_dir.join(&rel_entrypoint);
    if !staged_entrypoint.is_file() {
        return Err(ToolError::MissingEntrypoint(entry.entrypoint.clone()));
    }

    let actual_entry_sha = compute_sha256_file(&staged_entrypoint)?;
    if let Some(expected_entry_sha) = &entry.entrypoint_sha256 {
        let expected_lower = expected_entry_sha.to_ascii_lowercase();
        if actual_entry_sha != expected_lower {
            return Err(ToolError::HashMismatch {
                expected: expected_lower,
                actual: actual_entry_sha,
            });
        }
    }

    let meta = ToolInstallMeta {
        tool_name: tool_name.to_string(),
        version: entry.version.clone(),
        archive_sha256: entry.sha256.to_ascii_lowercase(),
        entrypoint: entry.entrypoint.clone(),
        entrypoint_sha256: actual_entry_sha,
    };
    let meta_bytes = serde_json::to_vec_pretty(&meta)?;
    std::fs::write(staging_dir.join(TOOL_META_FILE), meta_bytes)?;

    let dest_dir = tool_install_dir(base_dir, tool_name, &entry.version);
    if dest_dir.exists() {
        let backup_dir = tool_root.join(format!(".backup-{}-{unique}", entry.version));
        std::fs::rename(&dest_dir, &backup_dir)?;
        if let Err(err) = std::fs::rename(&staging_dir, &dest_dir) {
            let _ = std::fs::rename(&backup_dir, &dest_dir);
            return Err(err.into());
        }
        staging_guard.disarm();
        let _ = std::fs::remove_dir_all(&backup_dir);
    } else {
        std::fs::rename(&staging_dir, &dest_dir)?;
        staging_guard.disarm();
    }

    Ok(dest_dir.join(rel_entrypoint))
}

pub fn verify_installed_entrypoint(
    base_dir: &Path,
    tool_name: &str,
    entry: &ToolEntry,
) -> Result<PathBuf, ToolError> {
    safe_path_component(tool_name)?;
    safe_path_component(&entry.version)?;
    let rel_entrypoint = safe_relative_path(&entry.entrypoint)?;

    let dest_dir = tool_install_dir(base_dir, tool_name, &entry.version);
    let meta_path = dest_dir.join(TOOL_META_FILE);
    if !meta_path.is_file() {
        return Err(ToolError::MissingMetadata(meta_path.display().to_string()));
    }

    let meta_raw = std::fs::read(&meta_path)?;
    let meta: ToolInstallMeta = serde_json::from_slice(&meta_raw)?;
    if meta.tool_name != tool_name
        || meta.version != entry.version
        || !meta.archive_sha256.eq_ignore_ascii_case(&entry.sha256)
        || meta.entrypoint != entry.entrypoint
    {
        return Err(ToolError::MissingMetadata(
            "installed tool metadata does not match manifest entry".to_string(),
        ));
    }

    if let Some(expected_entry_sha) = &entry.entrypoint_sha256 {
        let expected_lower = expected_entry_sha.to_ascii_lowercase();
        if !meta.entrypoint_sha256.eq_ignore_ascii_case(&expected_lower) {
            return Err(ToolError::HashMismatch {
                expected: expected_lower,
                actual: meta.entrypoint_sha256,
            });
        }
    }

    let entrypoint_path = dest_dir.join(rel_entrypoint);
    if !entrypoint_path.is_file() {
        return Err(ToolError::MissingEntrypoint(
            entrypoint_path.display().to_string(),
        ));
    }

    verify_file_sha256(&entrypoint_path, &meta.entrypoint_sha256)?;
    Ok(entrypoint_path)
}

pub fn inspect_tools_status(
    base_dir: &Path,
    manifest: &ToolsManifest,
) -> BTreeMap<String, ToolStatus> {
    let mut out = BTreeMap::new();
    for (name, entry) in &manifest.tools {
        let status = match (
            safe_path_component(name),
            safe_path_component(&entry.version),
        ) {
            (Ok(()), Ok(())) => {
                let install_dir = tool_install_dir(base_dir, name, &entry.version);
                if !install_dir.exists() {
                    ToolStatus::Missing
                } else {
                    match verify_installed_entrypoint(base_dir, name, entry) {
                        Ok(entrypoint) => ToolStatus::Installed {
                            version: entry.version.clone(),
                            entrypoint_path: entrypoint.display().to_string(),
                        },
                        Err(err) => ToolStatus::Corrupted {
                            version: entry.version.clone(),
                            reason: err.to_string(),
                        },
                    }
                }
            }
            (Err(err), _) | (_, Err(err)) => ToolStatus::Corrupted {
                version: entry.version.clone(),
                reason: err.to_string(),
            },
        };
        out.insert(name.clone(), status);
    }
    out
}

pub fn build_platform_http_client() -> Result<reqwest::Client, ToolError> {
    build_platform_http_client_with_connect_timeout(std::time::Duration::from_secs(20))
}

/// Returns `true` if a redirect attempts to downgrade from `https://` to `http://`.
pub fn is_https_downgrade_redirect(from_url: &str, to_url: &str) -> bool {
    let Ok(from) = reqwest::Url::parse(from_url) else {
        return false;
    };
    let Ok(to) = reqwest::Url::parse(to_url) else {
        return false;
    };
    from.scheme().eq_ignore_ascii_case("https") && to.scheme().eq_ignore_ascii_case("http")
}

static SHARED_DEFAULT_HTTP_CLIENT: std::sync::OnceLock<reqwest::Client> =
    std::sync::OnceLock::new();
const DEFAULT_SHARED_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpClientOptions {
    pub connect_timeout: std::time::Duration,
    pub proxy: Option<crate::proxy::ProxyConfig>,
    pub enable_http2: bool,
}

impl Default for HttpClientOptions {
    fn default() -> Self {
        Self {
            connect_timeout: DEFAULT_SHARED_CONNECT_TIMEOUT,
            proxy: None,
            enable_http2: false,
        }
    }
}

fn build_fresh_platform_http_client(
    opts: &HttpClientOptions,
) -> Result<reqwest::Client, ToolError> {
    // ADR-002 locks pure-Rust `ring` crypto (instead of `aws-lc-rs`) to avoid CMake/NASM build friction on Windows.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let mut tls = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .map_err(|e| ToolError::Http(format!("TLS setup failed: {e}")))?
        .with_platform_verifier()
        .with_no_client_auth();

    if opts.enable_http2 {
        tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    }

    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("too many redirects");
        }
        if attempt
            .previous()
            .iter()
            .any(|prev| prev.scheme().eq_ignore_ascii_case("https"))
            && attempt.url().scheme().eq_ignore_ascii_case("http")
        {
            return attempt.error("blocked insecure HTTPS-to-HTTP redirect downgrade");
        }
        attempt.follow()
    });

    let mut builder = reqwest::Client::builder()
        .use_preconfigured_tls(tls)
        .pool_idle_timeout(std::time::Duration::from_secs(90))
        .pool_max_idle_per_host(32)
        .redirect(redirect_policy)
        .connect_timeout(opts.connect_timeout)
        .user_agent(concat!("HMDM/", env!("CARGO_PKG_VERSION")));

    if opts.enable_http2 {
        builder = builder
            .http2_adaptive_window(true)
            .http2_keep_alive_while_idle(true);
    } else {
        builder = builder.http1_only();
    }

    if let Some(ref proxy_cfg) = opts.proxy {
        match proxy_cfg.mode {
            crate::proxy::ProxyMode::Direct => {
                builder = builder.no_proxy();
            }
            crate::proxy::ProxyMode::System => {}
            crate::proxy::ProxyMode::Manual => {
                if let Some(proxy) = crate::proxy::to_reqwest_proxy(proxy_cfg)
                    .map_err(|e| ToolError::Http(format!("proxy configuration failed: {e}")))?
                {
                    builder = builder.proxy(proxy);
                }
            }
        }
    }

    builder
        .build()
        .map_err(|e| ToolError::Http(format!("HTTP client init failed: {e}")))
}

pub fn build_platform_http_client_with_options(
    opts: &HttpClientOptions,
) -> Result<reqwest::Client, ToolError> {
    if opts.connect_timeout == DEFAULT_SHARED_CONNECT_TIMEOUT
        && opts.proxy.is_none()
        && !opts.enable_http2
    {
        if let Some(client) = SHARED_DEFAULT_HTTP_CLIENT.get() {
            return Ok(client.clone());
        }
        let client = build_fresh_platform_http_client(opts)?;
        let _ = SHARED_DEFAULT_HTTP_CLIENT.set(client.clone());
        return Ok(client);
    }
    build_fresh_platform_http_client(opts)
}

pub fn build_platform_http_client_with_connect_timeout(
    connect_timeout: std::time::Duration,
) -> Result<reqwest::Client, ToolError> {
    build_platform_http_client_with_options(&HttpClientOptions {
        connect_timeout,
        proxy: None,
        enable_http2: false,
    })
}

fn validate_tool_download_url(
    raw_url: &str,
    allow_insecure_loopback: bool,
) -> Result<reqwest::Url, ToolError> {
    let parsed = reqwest::Url::parse(raw_url)
        .map_err(|e| ToolError::InsecureUrl(format!("invalid URL '{raw_url}': {e}")))?;
    match parsed.scheme() {
        "https" => Ok(parsed),
        "http"
            if allow_insecure_loopback
                && matches!(
                    parsed.host_str(),
                    Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
                ) =>
        {
            Ok(parsed)
        }
        _ => Err(ToolError::InsecureUrl(raw_url.to_string())),
    }
}

pub async fn download_and_install_tool(
    base_dir: &Path,
    tool_name: &str,
    entry: &ToolEntry,
) -> Result<PathBuf, ToolError> {
    let client = build_platform_http_client()?;
    download_and_install_tool_with_client(&client, base_dir, tool_name, entry, false).await
}

pub async fn download_and_install_tool_with_client(
    client: &reqwest::Client,
    base_dir: &Path,
    tool_name: &str,
    entry: &ToolEntry,
    allow_insecure_loopback: bool,
) -> Result<PathBuf, ToolError> {
    safe_path_component(tool_name)?;
    safe_path_component(&entry.version)?;
    let _ = safe_relative_path(&entry.entrypoint)?;

    if let Ok(path) = verify_installed_entrypoint(base_dir, tool_name, entry) {
        return Ok(path);
    }

    let url = validate_tool_download_url(&entry.url, allow_insecure_loopback)?;

    let tool_root = base_dir.join(tool_name);
    std::fs::create_dir_all(&tool_root)?;
    let tmp_archive = tool_root.join(format!(
        ".download-{}-{}-{}.tmp",
        entry.version,
        std::process::id(),
        now_nanos()
    ));
    let _tmp_guard = TempPathGuard::new(tmp_archive.clone());

    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| ToolError::Http(format!("request failed for {}: {e}", entry.url)))?;
    if !resp.status().is_success() {
        return Err(ToolError::Http(format!(
            "HTTP {} while downloading {}",
            resp.status(),
            entry.url
        )));
    }

    {
        let mut out_file = File::create(&tmp_archive)?;
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| ToolError::Http(format!("stream failed for {}: {e}", entry.url)))?
        {
            out_file.write_all(&chunk)?;
        }
        out_file.flush()?;
    }

    install_tool_from_archive(base_dir, tool_name, entry, &tmp_archive)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolBootstrapProgress {
    pub tool_name: String,
    pub version: String,
    pub completed: usize,
    pub total: usize,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YtDlpAutoUpdateConfig {
    pub stable_api_url: String,
    pub nightly_api_url: String,
    pub allow_insecure_loopback: bool,
}

impl Default for YtDlpAutoUpdateConfig {
    fn default() -> Self {
        Self {
            stable_api_url: "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest"
                .to_string(),
            nightly_api_url:
                "https://api.github.com/repos/yt-dlp/yt-dlp-nightly-builds/releases/latest"
                    .to_string(),
            allow_insecure_loopback: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoUpdateOutcome {
    UpToDate {
        version: String,
    },
    Updated {
        version: String,
        channel: YtDlpUpdateChannel,
        entrypoint: PathBuf,
    },
    SkippedCooldown,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseJson {
    tag_name: String,
    #[serde(default)]
    assets: Vec<GithubReleaseAsset>,
}

fn entry_for_active_version(
    manifest_entry: &ToolEntry,
    version: &str,
    archive_sha256: &str,
) -> ToolEntry {
    ToolEntry {
        version: version.to_string(),
        archive_type: manifest_entry.archive_type.clone(),
        url: manifest_entry.url.clone(),
        sha256: archive_sha256.to_string(),
        entrypoint: manifest_entry.entrypoint.clone(),
        entrypoint_sha256: if version == manifest_entry.version {
            manifest_entry.entrypoint_sha256.clone()
        } else {
            None
        },
    }
}

pub fn resolve_active_tool_entrypoint(
    base_dir: &Path,
    db: &Database,
    manifest: &ToolsManifest,
    tool_name: &str,
) -> Result<PathBuf, ToolError> {
    let manifest_entry = manifest
        .tools
        .get(tool_name)
        .ok_or_else(|| ToolError::MissingMetadata(format!("unknown tool: {tool_name}")))?;

    if let Ok(Some(active)) = db.get_active_tool_version(tool_name) {
        let active_entry =
            entry_for_active_version(manifest_entry, &active.version, &active.sha256);
        match verify_installed_entrypoint(base_dir, tool_name, &active_entry) {
            Ok(path) => return Ok(path),
            Err(err) if active.version == manifest_entry.version => return Err(err),
            Err(_) => {}
        }
    }

    verify_installed_entrypoint(base_dir, tool_name, manifest_entry)
}

pub fn inspect_active_tools_status(
    base_dir: &Path,
    db: &Database,
    manifest: &ToolsManifest,
) -> BTreeMap<String, ToolStatus> {
    let mut out = BTreeMap::new();
    for (name, manifest_entry) in &manifest.tools {
        let active_opt = db.get_active_tool_version(name).ok().flatten();
        let status = match active_opt {
            Some(active) => {
                let active_entry =
                    entry_for_active_version(manifest_entry, &active.version, &active.sha256);
                match (
                    safe_path_component(name),
                    safe_path_component(&active_entry.version),
                ) {
                    (Ok(()), Ok(())) => {
                        let install_dir = tool_install_dir(base_dir, name, &active_entry.version);
                        if install_dir.exists() {
                            match verify_installed_entrypoint(base_dir, name, &active_entry) {
                                Ok(ep) => ToolStatus::Installed {
                                    version: active_entry.version,
                                    entrypoint_path: ep.display().to_string(),
                                },
                                Err(err) => ToolStatus::Corrupted {
                                    version: active_entry.version,
                                    reason: err.to_string(),
                                },
                            }
                        } else if let Ok(ep) =
                            verify_installed_entrypoint(base_dir, name, manifest_entry)
                        {
                            ToolStatus::Installed {
                                version: manifest_entry.version.clone(),
                                entrypoint_path: ep.display().to_string(),
                            }
                        } else {
                            ToolStatus::Missing
                        }
                    }
                    (Err(err), _) | (_, Err(err)) => ToolStatus::Corrupted {
                        version: active.version,
                        reason: err.to_string(),
                    },
                }
            }
            None => inspect_tools_status(
                base_dir,
                &ToolsManifest {
                    schema_version: manifest.schema_version,
                    tools: BTreeMap::from([(name.clone(), manifest_entry.clone())]),
                },
            )
            .remove(name)
            .unwrap_or(ToolStatus::Missing),
        };
        out.insert(name.clone(), status);
    }
    out
}

pub async fn ensure_all_tools_installed<F>(
    client: &reqwest::Client,
    base_dir: &Path,
    db: &Arc<Mutex<Database>>,
    manifest: &ToolsManifest,
    allow_insecure_loopback: bool,
    mut on_progress: F,
) -> BTreeMap<String, Result<PathBuf, String>>
where
    F: FnMut(ToolBootstrapProgress),
{
    let total = manifest.tools.len();
    let mut results = BTreeMap::new();
    let mut completed = 0usize;

    for (name, entry) in &manifest.tools {
        let already_ok = db.lock().ok().and_then(|guard| {
            resolve_active_tool_entrypoint(base_dir, &guard, manifest, name).ok()
        });

        if let Some(existing_path) = already_ok {
            completed += 1;
            let active_ver = db
                .lock()
                .ok()
                .and_then(|g| g.get_active_tool_version(name).ok().flatten())
                .map(|r| r.version)
                .unwrap_or_else(|| entry.version.clone());
            on_progress(ToolBootstrapProgress {
                tool_name: name.clone(),
                version: active_ver,
                completed,
                total,
                state: "installed".to_string(),
            });
            results.insert(name.clone(), Ok(existing_path));
            continue;
        }

        on_progress(ToolBootstrapProgress {
            tool_name: name.clone(),
            version: entry.version.clone(),
            completed,
            total,
            state: "downloading".to_string(),
        });

        match download_and_install_tool_with_client(
            client,
            base_dir,
            name,
            entry,
            allow_insecure_loopback,
        )
        .await
        {
            Ok(installed_path) => {
                if let Ok(mut guard) = db.lock() {
                    let _ = guard.record_tool_version(
                        name,
                        &entry.version,
                        &entry.sha256,
                        &installed_path.display().to_string(),
                    );
                }
                completed += 1;
                on_progress(ToolBootstrapProgress {
                    tool_name: name.clone(),
                    version: entry.version.clone(),
                    completed,
                    total,
                    state: "installed".to_string(),
                });
                results.insert(name.clone(), Ok(installed_path));
            }
            Err(err) => {
                let msg = err.to_string();
                on_progress(ToolBootstrapProgress {
                    tool_name: name.clone(),
                    version: entry.version.clone(),
                    completed,
                    total,
                    state: "failed".to_string(),
                });
                results.insert(name.clone(), Err(msg));
            }
        }
    }

    results
}

async fn try_update_yt_dlp_channel(
    client: &reqwest::Client,
    base_dir: &Path,
    db: &Arc<Mutex<Database>>,
    manifest: &ToolsManifest,
    channel: YtDlpUpdateChannel,
    now_secs: i64,
    cfg: &YtDlpAutoUpdateConfig,
) -> Result<AutoUpdateOutcome, ToolError> {
    let manifest_entry = manifest
        .tools
        .get("yt-dlp")
        .ok_or_else(|| ToolError::MissingMetadata("yt-dlp missing from manifest".to_string()))?;

    let api_url = match channel {
        YtDlpUpdateChannel::Stable => &cfg.stable_api_url,
        YtDlpUpdateChannel::Nightly => &cfg.nightly_api_url,
    };
    let validated_api = validate_tool_download_url(api_url, cfg.allow_insecure_loopback)?;
    let api_resp = client
        .get(validated_api)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| ToolError::Http(format!("yt-dlp release metadata request failed: {e}")))?;

    if !api_resp.status().is_success() {
        return Err(ToolError::Http(format!(
            "HTTP {} while fetching yt-dlp release metadata",
            api_resp.status()
        )));
    }

    let api_bytes = api_resp
        .bytes()
        .await
        .map_err(|e| ToolError::Http(format!("yt-dlp release body read failed: {e}")))?;
    let release: GithubReleaseJson = serde_json::from_slice(&api_bytes)?;

    safe_path_component(&release.tag_name)?;
    let zip_asset = release
        .assets
        .iter()
        .find(|a| a.name == "yt-dlp_win.zip")
        .ok_or_else(|| ToolError::MissingMetadata("yt-dlp_win.zip asset missing".to_string()))?;
    let sums_asset = release
        .assets
        .iter()
        .find(|a| a.name == "SHA2-256SUMS")
        .ok_or_else(|| ToolError::MissingMetadata("SHA2-256SUMS asset missing".to_string()))?;

    let sums_url = validate_tool_download_url(
        &sums_asset.browser_download_url,
        cfg.allow_insecure_loopback,
    )?;
    let sums_resp = client
        .get(sums_url)
        .send()
        .await
        .map_err(|e| ToolError::Http(format!("SHA2-256SUMS request failed: {e}")))?;
    if !sums_resp.status().is_success() {
        return Err(ToolError::Http(format!(
            "HTTP {} while fetching SHA2-256SUMS",
            sums_resp.status()
        )));
    }
    let sums_text = sums_resp
        .text()
        .await
        .map_err(|e| ToolError::Http(format!("SHA2-256SUMS read failed: {e}")))?;
    let expected_sha =
        parse_sha256sums_for_asset(&sums_text, "yt-dlp_win.zip").ok_or_else(|| {
            ToolError::MissingMetadata("yt-dlp_win.zip missing in SHA2-256SUMS".to_string())
        })?;

    let already_latest = db.lock().ok().and_then(|guard| {
        let active = guard.get_active_tool_version("yt-dlp").ok().flatten()?;
        if active.version == release.tag_name && active.sha256.eq_ignore_ascii_case(&expected_sha) {
            resolve_active_tool_entrypoint(base_dir, &guard, manifest, "yt-dlp").ok()?;
            Some(active.version)
        } else {
            None
        }
    });

    if let Some(ver) = already_latest {
        if let Ok(guard) = db.lock() {
            let _ =
                guard.set_setting_json("yt_dlp_last_update_check", &serde_json::json!(now_secs));
        }
        return Ok(AutoUpdateOutcome::UpToDate { version: ver });
    }

    let next_entry = ToolEntry {
        version: release.tag_name.clone(),
        archive_type: "zip".to_string(),
        url: zip_asset.browser_download_url.clone(),
        sha256: expected_sha.clone(),
        entrypoint: manifest_entry.entrypoint.clone(),
        entrypoint_sha256: None,
    };

    let installed_path = download_and_install_tool_with_client(
        client,
        base_dir,
        "yt-dlp",
        &next_entry,
        cfg.allow_insecure_loopback,
    )
    .await?;

    let ch_str = match channel {
        YtDlpUpdateChannel::Stable => "stable",
        YtDlpUpdateChannel::Nightly => "nightly",
    };

    if let Ok(mut guard) = db.lock() {
        guard
            .record_tool_version(
                "yt-dlp",
                &release.tag_name,
                &expected_sha,
                &installed_path.display().to_string(),
            )
            .map_err(|e| ToolError::MissingMetadata(format!("SQLite record failed: {e}")))?;
        let _ = guard.set_setting_json("yt_dlp_last_update_check", &serde_json::json!(now_secs));
        let _ = guard.set_setting_json("yt_dlp_channel", &serde_json::json!(ch_str));
    }

    // Best-effort cleanup of stale yt-dlp version directories, keeping the active one.
    let tool_root = base_dir.join("yt-dlp");
    if let Ok(entries) = std::fs::read_dir(&tool_root) {
        for dir_ent in entries.flatten() {
            let p = dir_ent.path();
            if p.is_dir()
                && p.file_name().and_then(|n| n.to_str()) != Some(release.tag_name.as_str())
            {
                let _ = std::fs::remove_dir_all(p);
            }
        }
    }

    Ok(AutoUpdateOutcome::Updated {
        version: release.tag_name,
        channel,
        entrypoint: installed_path,
    })
}

pub async fn check_and_update_yt_dlp(
    client: &reqwest::Client,
    base_dir: &Path,
    db: &Arc<Mutex<Database>>,
    manifest: &ToolsManifest,
    failed_recently: bool,
    cfg: &YtDlpAutoUpdateConfig,
) -> Result<AutoUpdateOutcome, ToolError> {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0);

    let (last_checked, channel) = db
        .lock()
        .ok()
        .map(|guard| {
            let last = guard
                .get_setting_json("yt_dlp_last_update_check")
                .ok()
                .flatten()
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let ch = match guard
                .get_setting_json("yt_dlp_channel")
                .ok()
                .flatten()
                .and_then(|v| v.as_str().map(ToString::to_string))
                .as_deref()
            {
                Some("nightly") => YtDlpUpdateChannel::Nightly,
                _ => YtDlpUpdateChannel::Stable,
            };
            (last, ch)
        })
        .unwrap_or((0, YtDlpUpdateChannel::Stable));

    let decision = decide_yt_dlp_update(last_checked, now_secs, failed_recently, channel);
    match decision {
        UpdateDecision::UpToDate => Ok(AutoUpdateOutcome::SkippedCooldown),
        UpdateDecision::CheckStable => {
            try_update_yt_dlp_channel(
                client,
                base_dir,
                db,
                manifest,
                YtDlpUpdateChannel::Stable,
                now_secs,
                cfg,
            )
            .await
        }
        UpdateDecision::TryStableThenNightly => {
            match try_update_yt_dlp_channel(
                client,
                base_dir,
                db,
                manifest,
                YtDlpUpdateChannel::Stable,
                now_secs,
                cfg,
            )
            .await
            {
                Ok(AutoUpdateOutcome::Updated {
                    version,
                    channel,
                    entrypoint,
                }) => Ok(AutoUpdateOutcome::Updated {
                    version,
                    channel,
                    entrypoint,
                }),
                Ok(AutoUpdateOutcome::UpToDate { .. }) | Err(_) => {
                    try_update_yt_dlp_channel(
                        client,
                        base_dir,
                        db,
                        manifest,
                        YtDlpUpdateChannel::Nightly,
                        now_secs,
                        cfg,
                    )
                    .await
                }
                Ok(AutoUpdateOutcome::SkippedCooldown) => Ok(AutoUpdateOutcome::SkippedCooldown),
            }
        }
        UpdateDecision::FallbackToNightly => {
            try_update_yt_dlp_channel(
                client,
                base_dir,
                db,
                manifest,
                YtDlpUpdateChannel::Nightly,
                now_secs,
                cfg,
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use sha2::{Digest, Sha256};
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    use super::*;

    #[test]
    fn embedded_manifest_contains_all_four_pinned_tools() {
        let manifest = ToolsManifest::embedded().expect("embedded manifest");
        assert_eq!(manifest.schema_version, 1);
        for key in ["yt-dlp", "deno", "n_m3u8dl_re", "ffmpeg"] {
            let tool = manifest
                .tools
                .get(key)
                .unwrap_or_else(|| panic!("missing tool {key}"));
            assert_eq!(tool.sha256.len(), 64, "sha256 length for {key}");
            assert!(
                tool.sha256
                    .chars()
                    .all(|c| matches!(c, '0'..='9' | 'a'..='f')),
                "sha256 must be lowercase hex for {key}"
            );
            assert!(tool.url.starts_with("https://"));
        }
    }

    #[test]
    fn verify_file_sha256_passes_and_detects_tampering() {
        let dir = tempdir().expect("tempdir");
        let file_path = dir.path().join("sample.bin");
        let payload = b"hmdm-sha256-payload";
        std::fs::write(&file_path, payload).expect("write");

        let expected = hex::encode(Sha256::digest(payload));
        verify_file_sha256(&file_path, &expected).expect("matching hash must pass");

        std::fs::write(&file_path, b"hmdm-tampered-payload").expect("overwrite");
        let err = verify_file_sha256(&file_path, &expected).expect_err("tampered must fail");
        assert!(matches!(err, ToolError::HashMismatch { .. }));
    }

    #[test]
    fn extract_zip_verified_extracts_clean_archive() {
        let dir = tempdir().expect("tempdir");
        let zip_path = dir.path().join("clean.zip");
        {
            let f = std::fs::File::create(&zip_path).expect("create zip");
            let mut zw = ZipWriter::new(f);
            zw.start_file("bin/tool.txt", SimpleFileOptions::default())
                .expect("start_file");
            zw.write_all(b"hello-tool").expect("write");
            zw.finish().expect("finish");
        }

        let expected = hex::encode(Sha256::digest(std::fs::read(&zip_path).expect("read zip")));
        let out_dir = dir.path().join("out");
        extract_zip_verified(&zip_path, &expected, &out_dir).expect("extract");

        let extracted =
            std::fs::read_to_string(out_dir.join("bin").join("tool.txt")).expect("read");
        assert_eq!(extracted, "hello-tool");
    }

    #[test]
    fn extract_zip_verified_rejects_zip_slip() {
        let dir = tempdir().expect("tempdir");
        let zip_path = dir.path().join("slip.zip");
        {
            let f = std::fs::File::create(&zip_path).expect("create zip");
            let mut zw = ZipWriter::new(f);
            zw.start_file("../escape.txt", SimpleFileOptions::default())
                .expect("start_file");
            zw.write_all(b"bad").expect("write");
            zw.finish().expect("finish");
        }

        let expected = hex::encode(Sha256::digest(std::fs::read(&zip_path).expect("read zip")));
        let out_dir = dir.path().join("nested").join("out");
        let err = extract_zip_verified(&zip_path, &expected, &out_dir).expect_err("must reject");
        assert!(matches!(err, ToolError::UnsafeArchivePath(_)));
        assert!(!dir.path().join("nested").join("escape.txt").exists());
    }

    #[test]
    fn tool_install_dir_builds_versioned_layout() {
        let base = Path::new(r"C:\Users\Test\AppData\Local\HMDM\tools");
        let resolved = tool_install_dir(base, "yt-dlp", "2026.12.06");
        assert_eq!(
            resolved,
            PathBuf::from(r"C:\Users\Test\AppData\Local\HMDM\tools\yt-dlp\2026.12.06")
        );
    }

    #[test]
    fn resolve_tools_base_dir_switches_between_portable_and_standard_modes() {
        let dir = tempdir().expect("tempdir");
        let exe_dir = dir.path().join("HMDM Portable");
        std::fs::create_dir_all(&exe_dir).expect("create exe dir");
        let local = std::ffi::OsString::from(r"C:\Users\Test\AppData\Local");

        // Standard mode: %LOCALAPPDATA%\HMDM\tools
        assert_eq!(
            resolve_tools_base_dir(Some(&exe_dir), Some(local.as_os_str())),
            Some(PathBuf::from(r"C:\Users\Test\AppData\Local\HMDM\tools"))
        );

        // Portable mode: portable.flag beside hmdm.exe -> <exe_dir>\data\tools
        std::fs::write(exe_dir.join(crate::db::PORTABLE_FLAG_FILE), b"").expect("portable.flag");
        assert_eq!(
            resolve_tools_base_dir(Some(&exe_dir), Some(local.as_os_str())),
            Some(exe_dir.join("data").join("tools"))
        );
        assert_eq!(
            resolve_tools_base_dir(Some(&exe_dir), None),
            Some(exe_dir.join("data").join("tools"))
        );
    }

    fn build_test_zip(zip_path: &Path, files: &[(&str, &[u8])]) -> String {
        let f = std::fs::File::create(zip_path).expect("create zip");
        let mut zw = ZipWriter::new(f);
        for (name, content) in files {
            zw.start_file(*name, SimpleFileOptions::default())
                .expect("start_file");
            zw.write_all(content).expect("write");
        }
        zw.finish().expect("finish");
        hex::encode(Sha256::digest(std::fs::read(zip_path).expect("read zip")))
    }

    #[test]
    fn install_tool_from_archive_and_verify_entrypoint_detects_on_disk_tampering() {
        let dir = tempdir().expect("tempdir");
        let base_dir = dir.path().join("tools");
        let zip_path = dir.path().join("yt-dlp.zip");
        let payload = b"MZ-mock-yt-dlp-binary";
        let archive_sha = build_test_zip(&zip_path, &[("yt-dlp.exe", payload)]);
        let entry = ToolEntry {
            version: "2026.12.06".to_string(),
            archive_type: "zip".to_string(),
            url: "https://example.com/yt-dlp_win.zip".to_string(),
            sha256: archive_sha,
            entrypoint: "yt-dlp.exe".to_string(),
            entrypoint_sha256: None,
        };

        let installed = install_tool_from_archive(&base_dir, "yt-dlp", &entry, &zip_path)
            .expect("install must succeed");
        assert!(installed.is_file());

        let verified = verify_installed_entrypoint(&base_dir, "yt-dlp", &entry)
            .expect("pre-spawn verification must pass");
        assert_eq!(verified, installed);

        let mut manifest_map = BTreeMap::new();
        manifest_map.insert("yt-dlp".to_string(), entry.clone());
        let manifest = ToolsManifest {
            schema_version: 1,
            tools: manifest_map,
        };
        let status = inspect_tools_status(&base_dir, &manifest);
        assert!(matches!(
            status.get("yt-dlp"),
            Some(ToolStatus::Installed { version, .. }) if version == "2026.12.06"
        ));

        // Tamper with the extracted binary on disk and verify pre-spawn check rejects it.
        std::fs::write(&installed, b"tampered-binary").expect("tamper file");
        let err = verify_installed_entrypoint(&base_dir, "yt-dlp", &entry)
            .expect_err("tampered binary must fail pre-spawn verification");
        assert!(matches!(err, ToolError::HashMismatch { .. }));

        let corrupted_status = inspect_tools_status(&base_dir, &manifest);
        assert!(matches!(
            corrupted_status.get("yt-dlp"),
            Some(ToolStatus::Corrupted { .. })
        ));
    }

    #[test]
    fn install_tool_from_archive_rejects_missing_or_traversal_entrypoint_atomically() {
        let dir = tempdir().expect("tempdir");
        let base_dir = dir.path().join("tools");
        let zip_path = dir.path().join("tool.zip");
        let archive_sha = build_test_zip(&zip_path, &[("other.exe", b"abc")]);

        let missing_entry = ToolEntry {
            version: "1.0.0".to_string(),
            archive_type: "zip".to_string(),
            url: "https://example.com/tool.zip".to_string(),
            sha256: archive_sha.clone(),
            entrypoint: "expected.exe".to_string(),
            entrypoint_sha256: None,
        };
        let err = install_tool_from_archive(&base_dir, "demo", &missing_entry, &zip_path)
            .expect_err("missing entrypoint must fail");
        assert!(matches!(err, ToolError::MissingEntrypoint(_)));

        let traversal_entry = ToolEntry {
            version: "1.0.0".to_string(),
            archive_type: "zip".to_string(),
            url: "https://example.com/tool.zip".to_string(),
            sha256: archive_sha,
            entrypoint: "../escape.exe".to_string(),
            entrypoint_sha256: None,
        };
        let err = install_tool_from_archive(&base_dir, "demo", &traversal_entry, &zip_path)
            .expect_err("traversal entrypoint must fail");
        assert!(matches!(err, ToolError::UnsafeArchivePath(_)));

        let install_dir = tool_install_dir(&base_dir, "demo", "1.0.0");
        assert!(!install_dir.exists());
        let tool_parent = base_dir.join("demo");
        if tool_parent.exists() {
            let leftovers: Vec<_> = std::fs::read_dir(&tool_parent)
                .expect("read_dir")
                .filter_map(Result::ok)
                .collect();
            assert!(leftovers.is_empty(), "leftovers remained: {leftovers:?}");
        }
    }

    #[tokio::test]
    async fn download_and_install_tool_from_mock_http_server_verifies_and_caches() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let dir = tempdir().expect("tempdir");
        let base_dir = dir.path().join("tools");
        let zip_path = dir.path().join("deno.zip");
        let archive_sha = build_test_zip(&zip_path, &[("deno.exe", b"deno-runtime-bytes")]);
        let zip_bytes = Arc::new(std::fs::read(&zip_path).expect("read zip"));
        let hits = Arc::new(AtomicUsize::new(0));

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock listener");
        let addr = listener.local_addr().expect("local_addr");

        let hits_srv = Arc::clone(&hits);
        let bytes_srv = Arc::clone(&zip_bytes);
        let server_task = tokio::spawn(async move {
            for _ in 0..2 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    hits_srv.fetch_add(1, Ordering::SeqCst);
                    let mut req_buf = [0u8; 1024];
                    let _ = sock.read(&mut req_buf).await;
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes_srv.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    let _ = sock.write_all(&bytes_srv).await;
                    let _ = sock.shutdown().await;
                }
            }
        });

        let entry = ToolEntry {
            version: "v2.9.9".to_string(),
            archive_type: "zip".to_string(),
            url: format!("http://{addr}/deno.zip"),
            sha256: archive_sha,
            entrypoint: "deno.exe".to_string(),
            entrypoint_sha256: None,
        };
        let client = build_platform_http_client().expect("build http client");

        let first = download_and_install_tool_with_client(&client, &base_dir, "deno", &entry, true)
            .await
            .expect("first download must succeed");
        assert!(first.is_file());
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        let second =
            download_and_install_tool_with_client(&client, &base_dir, "deno", &entry, true)
                .await
                .expect("second call must use cached verified install");
        assert_eq!(second, first);
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        server_task.abort();
    }

    #[tokio::test]
    async fn download_and_install_tool_rejects_corrupted_stream_and_non_https_in_prod() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let dir = tempdir().expect("tempdir");
        let base_dir = dir.path().join("tools");
        let zip_path = dir.path().join("valid.zip");
        let valid_sha = build_test_zip(&zip_path, &[("ffmpeg.exe", b"valid-bytes")]);
        let client = build_platform_http_client().expect("build http client");

        let non_https_entry = ToolEntry {
            version: "1.0.0".to_string(),
            archive_type: "zip".to_string(),
            url: "http://127.0.0.1:9999/ffmpeg.zip".to_string(),
            sha256: valid_sha.clone(),
            entrypoint: "ffmpeg.exe".to_string(),
            entrypoint_sha256: None,
        };
        let err = download_and_install_tool_with_client(
            &client,
            &base_dir,
            "ffmpeg",
            &non_https_entry,
            false,
        )
        .await
        .expect_err("non-https must be rejected when allow_insecure_loopback=false");
        assert!(matches!(err, ToolError::InsecureUrl(_)));

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock listener");
        let addr = listener.local_addr().expect("local_addr");
        let bad_zip_path = dir.path().join("bad.zip");
        let _bad_sha = build_test_zip(&bad_zip_path, &[("ffmpeg.exe", b"corrupted-bytes")]);
        let bad_bytes = std::fs::read(&bad_zip_path).expect("read bad zip");

        let server_task = tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req_buf = [0u8; 1024];
                let _ = sock.read(&mut req_buf).await;
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bad_bytes.len()
                );
                let _ = sock.write_all(header.as_bytes()).await;
                let _ = sock.write_all(&bad_bytes).await;
                let _ = sock.shutdown().await;
            }
        });

        let corrupted_entry = ToolEntry {
            version: "1.0.0".to_string(),
            archive_type: "zip".to_string(),
            url: format!("http://{addr}/ffmpeg.zip"),
            sha256: valid_sha,
            entrypoint: "ffmpeg.exe".to_string(),
            entrypoint_sha256: None,
        };
        let err = download_and_install_tool_with_client(
            &client,
            &base_dir,
            "ffmpeg",
            &corrupted_entry,
            true,
        )
        .await
        .expect_err("corrupted stream must fail SHA-256");
        assert!(matches!(err, ToolError::HashMismatch { .. }));
        assert!(!tool_install_dir(&base_dir, "ffmpeg", "1.0.0").exists());

        server_task.abort();
    }
}
