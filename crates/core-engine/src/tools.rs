use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use rustls_platform_verifier::BuilderVerifierExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use zip::ZipArchive;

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

pub fn default_tools_base_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("HMDM").join("tools"))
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
    // ADR-002 locks pure-Rust `ring` crypto (instead of `aws-lc-rs`) to avoid CMake/NASM build friction on Windows.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .map_err(|e| ToolError::Http(format!("TLS setup failed: {e}")))?
        .with_platform_verifier()
        .with_no_client_auth();

    reqwest::Client::builder()
        .use_preconfigured_tls(tls)
        .user_agent(concat!("HMDM/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| ToolError::Http(format!("HTTP client init failed: {e}")))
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
