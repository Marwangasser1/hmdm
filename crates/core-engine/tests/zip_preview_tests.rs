use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use core_engine::http_engine::part_path_for;
use core_engine::motw::read_mark_of_the_web;
use core_engine::proxy::{ProxyConfig, ProxyMode, ProxyScheme};
use core_engine::tools::HttpClientOptions;
use core_engine::zip_preview::{
    download_remote_zip_entry, download_remote_zip_entry_with_options, preview_remote_zip,
    preview_remote_zip_with_options, sanitize_zip_entry_path, ZipPreviewEntry, ZipPreviewError,
};
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn deterministic_bytes(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| seed.wrapping_add(((i * 31 + (i >> 8) * 17) & 0xff) as u8))
        .collect()
}

fn compressible_text_bytes(len: usize) -> Vec<u8> {
    let pattern = b"HMDM selective remote ZIP extraction test line with repeatable words.\n";
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let take = (len - out.len()).min(pattern.len());
        out.extend_from_slice(&pattern[..take]);
    }
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[derive(Clone)]
struct ZipMockServerState {
    data: Arc<Mutex<Vec<u8>>>,
    support_range: Arc<Mutex<bool>>,
    bytes_sent: Arc<AtomicU64>,
    request_count: Arc<AtomicU64>,
}

impl ZipMockServerState {
    fn new(data: Vec<u8>, support_range: bool) -> Self {
        Self {
            data: Arc::new(Mutex::new(data)),
            support_range: Arc::new(Mutex::new(support_range)),
            bytes_sent: Arc::new(AtomicU64::new(0)),
            request_count: Arc::new(AtomicU64::new(0)),
        }
    }

    fn reset_counters(&self) {
        self.bytes_sent.store(0, Ordering::SeqCst);
        self.request_count.store(0, Ordering::SeqCst);
    }

    fn total_bytes_sent(&self) -> u64 {
        self.bytes_sent.load(Ordering::SeqCst)
    }
}

fn parse_range_header(raw: &str, total: usize) -> Option<(usize, usize)> {
    let spec = raw.trim().strip_prefix("bytes=")?;
    let (s, e) = spec.split_once('-')?;
    let start: usize = s.trim().parse().ok()?;
    let end: usize = if e.trim().is_empty() {
        total.saturating_sub(1)
    } else {
        e.trim().parse::<usize>().ok()?.min(total.saturating_sub(1))
    };
    if start <= end && start < total {
        Some((start, end))
    } else {
        None
    }
}

async fn spawn_zip_mock_server(state: ZipMockServerState) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback mock server");
    let addr = listener.local_addr().expect("local_addr");

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let st = state.clone();
            tokio::spawn(async move {
                let mut req_buf = Vec::with_capacity(2048);
                let mut chunk = [0u8; 1024];
                let header_end = loop {
                    match socket.read(&mut chunk).await {
                        Ok(0) => return,
                        Ok(n) => {
                            req_buf.extend_from_slice(&chunk[..n]);
                            if let Some(pos) = req_buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                break pos + 4;
                            }
                            if req_buf.len() > 64 * 1024 {
                                return;
                            }
                        }
                        Err(_) => return,
                    }
                };

                let header_text = String::from_utf8_lossy(&req_buf[..header_end]);
                let mut range_hdr: Option<String> = None;
                for line in header_text.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("range") {
                            range_hdr = Some(v.trim().to_string());
                        }
                    }
                }

                st.request_count.fetch_add(1, Ordering::SeqCst);
                let data = st.data.lock().expect("lock data").clone();
                let support_range = *st.support_range.lock().expect("lock range flag");
                let total = data.len();

                if let Some(rh) = range_hdr.as_deref().filter(|_| support_range) {
                    if let Some((start, end)) = parse_range_header(rh, total) {
                        let slice = &data[start..=end];
                        let resp_head = format!(
                            "HTTP/1.1 206 Partial Content\r\n\
                                 Content-Type: application/zip\r\n\
                                 Accept-Ranges: bytes\r\n\
                                 Content-Range: bytes {start}-{end}/{total}\r\n\
                                 Content-Length: {}\r\n\
                                 Connection: close\r\n\r\n",
                            slice.len()
                        );
                        if socket.write_all(resp_head.as_bytes()).await.is_err() {
                            return;
                        }
                        if socket.write_all(slice).await.is_err() {
                            return;
                        }
                        st.bytes_sent
                            .fetch_add(slice.len() as u64, Ordering::SeqCst);
                        let _ = socket.shutdown().await;
                        return;
                    } else {
                        let resp_head = format!(
                            "HTTP/1.1 416 Range Not Satisfiable\r\n\
                                 Content-Range: bytes */{total}\r\n\
                                 Content-Length: 0\r\n\
                                 Connection: close\r\n\r\n"
                        );
                        let _ = socket.write_all(resp_head.as_bytes()).await;
                        let _ = socket.shutdown().await;
                        return;
                    }
                }

                let resp_head = format!(
                    "HTTP/1.1 200 OK\r\n\
                     Content-Type: application/zip\r\n\
                     Content-Length: {total}\r\n\
                     Connection: close\r\n\r\n"
                );
                if socket.write_all(resp_head.as_bytes()).await.is_err() {
                    return;
                }
                if socket.write_all(&data).await.is_err() {
                    return;
                }
                st.bytes_sent.fetch_add(data.len() as u64, Ordering::SeqCst);
                let _ = socket.shutdown().await;
            });
        }
    });

    addr
}

fn build_multi_entry_zip() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let filler = deterministic_bytes(2 * 1024 * 1024, 0x33);
    let deflate_payload = compressible_text_bytes(20 * 1024);
    let store_payload = deterministic_bytes(10 * 1024, 0x7a);

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);

        writer
            .start_file(
                "big/filler.bin",
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .expect("start filler");
        writer.write_all(&filler).expect("write filler");

        writer
            .start_file(
                "docs/target_deflate.txt",
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
            )
            .expect("start deflate");
        writer.write_all(&deflate_payload).expect("write deflate");

        writer
            .start_file(
                "assets/target_store.bin",
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .expect("start store");
        writer.write_all(&store_payload).expect("write store");

        writer.finish().expect("finish zip");
    }

    (cursor.into_inner(), deflate_payload, store_payload)
}

/// Builds a raw single-entry ZIP manually so we can test malicious names, encrypted flags,
/// custom compression methods, ZIP64 structures, and archive comments precisely.
fn build_raw_single_entry_zip(
    name: &str,
    payload: &[u8],
    gp_flags: u16,
    compression_method: u16,
    crc32_override: Option<u32>,
    archive_comment: &[u8],
    force_zip64: bool,
) -> Vec<u8> {
    let crc = crc32_override.unwrap_or_else(|| compute_test_crc32(payload));
    let name_bytes = name.as_bytes();
    let mut buf = Vec::new();

    // Local File Header (30 bytes + name)
    let lfh_offset = 0u64;
    buf.extend_from_slice(&0x04034b50u32.to_le_bytes());
    buf.extend_from_slice(&(if force_zip64 { 45u16 } else { 20u16 }).to_le_bytes());
    buf.extend_from_slice(&gp_flags.to_le_bytes());
    buf.extend_from_slice(&compression_method.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes()); // mod time
    buf.extend_from_slice(&0u16.to_le_bytes()); // mod date
    buf.extend_from_slice(&crc.to_le_bytes());
    buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes()); // extra len
    buf.extend_from_slice(name_bytes);
    buf.extend_from_slice(payload);

    let cd_offset = buf.len() as u64;

    // Optional ZIP64 extra field for CD entry
    let mut cd_extra = Vec::new();
    if force_zip64 {
        cd_extra.extend_from_slice(&0x0001u16.to_le_bytes());
        cd_extra.extend_from_slice(&24u16.to_le_bytes());
        cd_extra.extend_from_slice(&(payload.len() as u64).to_le_bytes()); // uncompressed
        cd_extra.extend_from_slice(&(payload.len() as u64).to_le_bytes()); // compressed
        cd_extra.extend_from_slice(&lfh_offset.to_le_bytes()); // local header offset
    }

    // Central Directory Header (46 bytes + name + extra)
    buf.extend_from_slice(&0x02014b50u32.to_le_bytes());
    buf.extend_from_slice(&(if force_zip64 { 45u16 } else { 20u16 }).to_le_bytes());
    buf.extend_from_slice(&(if force_zip64 { 45u16 } else { 20u16 }).to_le_bytes());
    buf.extend_from_slice(&gp_flags.to_le_bytes());
    buf.extend_from_slice(&compression_method.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes()); // mod time
    buf.extend_from_slice(&0u16.to_le_bytes()); // mod date
    buf.extend_from_slice(&crc.to_le_bytes());
    buf.extend_from_slice(
        &(if force_zip64 {
            0xFFFF_FFFFu32
        } else {
            payload.len() as u32
        })
        .to_le_bytes(),
    );
    buf.extend_from_slice(
        &(if force_zip64 {
            0xFFFF_FFFFu32
        } else {
            payload.len() as u32
        })
        .to_le_bytes(),
    );
    buf.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
    buf.extend_from_slice(&(cd_extra.len() as u16).to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes()); // comment len
    buf.extend_from_slice(&0u16.to_le_bytes()); // disk start
    buf.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
    buf.extend_from_slice(&0u32.to_le_bytes()); // external attrs
    buf.extend_from_slice(
        &(if force_zip64 {
            0xFFFF_FFFFu32
        } else {
            lfh_offset as u32
        })
        .to_le_bytes(),
    );
    buf.extend_from_slice(name_bytes);
    buf.extend_from_slice(&cd_extra);

    let cd_size = (buf.len() as u64) - cd_offset;

    if force_zip64 {
        let zip64_eocd_offset = buf.len() as u64;
        // ZIP64 EOCD (56 bytes)
        buf.extend_from_slice(&0x06064b50u32.to_le_bytes());
        buf.extend_from_slice(&44u64.to_le_bytes()); // remaining size
        buf.extend_from_slice(&45u16.to_le_bytes()); // version made by
        buf.extend_from_slice(&45u16.to_le_bytes()); // version needed
        buf.extend_from_slice(&0u32.to_le_bytes()); // disk number
        buf.extend_from_slice(&0u32.to_le_bytes()); // cd start disk
        buf.extend_from_slice(&1u64.to_le_bytes()); // entries on disk
        buf.extend_from_slice(&1u64.to_le_bytes()); // total entries
        buf.extend_from_slice(&cd_size.to_le_bytes());
        buf.extend_from_slice(&cd_offset.to_le_bytes());

        // ZIP64 EOCD Locator (20 bytes)
        buf.extend_from_slice(&0x07064b50u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // zip64 eocd disk
        buf.extend_from_slice(&zip64_eocd_offset.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes()); // total disks
    }

    // Standard EOCD (22 bytes + archive_comment)
    buf.extend_from_slice(&0x06054b50u32.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes()); // disk number
    buf.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    buf.extend_from_slice(&(if force_zip64 { 0xFFFFu16 } else { 1u16 }).to_le_bytes());
    buf.extend_from_slice(&(if force_zip64 { 0xFFFFu16 } else { 1u16 }).to_le_bytes());
    buf.extend_from_slice(
        &(if force_zip64 {
            0xFFFF_FFFFu32
        } else {
            cd_size as u32
        })
        .to_le_bytes(),
    );
    buf.extend_from_slice(
        &(if force_zip64 {
            0xFFFF_FFFFu32
        } else {
            cd_offset as u32
        })
        .to_le_bytes(),
    );
    buf.extend_from_slice(&(archive_comment.len() as u16).to_le_bytes());
    buf.extend_from_slice(archive_comment);

    buf
}

fn compute_test_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[tokio::test]
async fn preview_remote_zip_transfers_under_32kb_and_lists_all_entries() {
    let (zip_bytes, deflate_payload, store_payload) = build_multi_entry_zip();
    assert!(zip_bytes.len() > 2 * 1024 * 1024);

    let state = ZipMockServerState::new(zip_bytes.clone(), true);
    let addr = spawn_zip_mock_server(state.clone()).await;
    let url = format!("http://{addr}/archive.zip");

    let preview = preview_remote_zip(&url, &BTreeMap::new(), true)
        .await
        .expect("preview should succeed");

    assert_eq!(preview.total_archive_bytes, zip_bytes.len() as u64);
    assert_eq!(preview.entry_count, 3);
    assert_eq!(preview.entries.len(), 3);
    assert!(
        preview.bytes_fetched_for_preview < 32 * 1024,
        "expected preview bytes_fetched < 32 KB, got {}",
        preview.bytes_fetched_for_preview
    );
    assert!(
        state.total_bytes_sent() < 32 * 1024,
        "expected mock server total bytes sent < 32 KB, got {}",
        state.total_bytes_sent()
    );

    let filler_entry = &preview.entries[0];
    assert_eq!(filler_entry.raw_name, "big/filler.bin");
    assert_eq!(filler_entry.safe_relative_path, "big/filler.bin");
    assert_eq!(filler_entry.uncompressed_size, 2 * 1024 * 1024);
    assert_eq!(filler_entry.compression_method, 0);
    assert!(!filler_entry.is_dir);
    assert!(!filler_entry.is_encrypted);

    let deflate_entry = &preview.entries[1];
    assert_eq!(deflate_entry.raw_name, "docs/target_deflate.txt");
    assert_eq!(deflate_entry.safe_relative_path, "docs/target_deflate.txt");
    assert_eq!(
        deflate_entry.uncompressed_size,
        deflate_payload.len() as u64
    );
    assert_eq!(deflate_entry.compression_method, 8);
    assert_eq!(deflate_entry.crc32, compute_test_crc32(&deflate_payload));
    assert!(deflate_entry.compressed_size < deflate_entry.uncompressed_size);

    let store_entry = &preview.entries[2];
    assert_eq!(store_entry.raw_name, "assets/target_store.bin");
    assert_eq!(store_entry.safe_relative_path, "assets/target_store.bin");
    assert_eq!(store_entry.uncompressed_size, store_payload.len() as u64);
    assert_eq!(store_entry.compressed_size, store_payload.len() as u64);
    assert_eq!(store_entry.compression_method, 0);
    assert_eq!(store_entry.crc32, compute_test_crc32(&store_payload));
}

#[tokio::test]
async fn download_remote_zip_entry_extracts_deflate_and_store_under_32kb_with_motw() {
    let (zip_bytes, deflate_payload, store_payload) = build_multi_entry_zip();
    let state = ZipMockServerState::new(zip_bytes, true);
    let addr = spawn_zip_mock_server(state.clone()).await;
    let url = format!("http://{addr}/bundle.zip");

    let preview = preview_remote_zip(&url, &BTreeMap::new(), true)
        .await
        .expect("preview should succeed");

    let tmp = tempdir().expect("tempdir");

    // 1) Deflate entry extraction
    state.reset_counters();
    let deflate_entry = &preview.entries[1];
    let deflate_out = tmp.path().join("target_deflate.txt");
    let written_deflate = download_remote_zip_entry(
        &url,
        &BTreeMap::new(),
        deflate_entry,
        &deflate_out,
        Some("https://example.com/downloads"),
        true,
    )
    .await
    .expect("deflate extraction should succeed");

    assert_eq!(written_deflate, deflate_payload.len() as u64);
    assert!(
        state.total_bytes_sent() < 32 * 1024,
        "expected deflate selective download < 32 KB, got {}",
        state.total_bytes_sent()
    );
    let actual_deflate = std::fs::read(&deflate_out).expect("read extracted deflate file");
    assert_eq!(sha256_hex(&actual_deflate), sha256_hex(&deflate_payload));
    assert_eq!(compute_test_crc32(&actual_deflate), deflate_entry.crc32);
    assert!(!part_path_for(&deflate_out).expect("part path").exists());

    let motw_deflate = read_mark_of_the_web(&deflate_out)
        .expect("read motw")
        .expect("Zone.Identifier must exist on extracted file");
    assert!(motw_deflate.contains("ZoneId=3"), "got: {motw_deflate}");
    assert!(
        motw_deflate.contains("ReferrerUrl=https://example.com/downloads"),
        "got: {motw_deflate}"
    );
    assert!(motw_deflate.contains("HostUrl="), "got: {motw_deflate}");

    // 2) Store entry extraction
    state.reset_counters();
    let store_entry = &preview.entries[2];
    let store_out = tmp.path().join("target_store.bin");
    let written_store =
        download_remote_zip_entry(&url, &BTreeMap::new(), store_entry, &store_out, None, true)
            .await
            .expect("store extraction should succeed");

    assert_eq!(written_store, store_payload.len() as u64);
    assert!(
        state.total_bytes_sent() < 32 * 1024,
        "expected store selective download < 32 KB, got {}",
        state.total_bytes_sent()
    );
    let actual_store = std::fs::read(&store_out).expect("read extracted store file");
    assert_eq!(sha256_hex(&actual_store), sha256_hex(&store_payload));
    assert_eq!(compute_test_crc32(&actual_store), store_entry.crc32);
    assert!(!part_path_for(&store_out).expect("part path").exists());

    let motw_store = read_mark_of_the_web(&store_out)
        .expect("read motw")
        .expect("Zone.Identifier must exist on store file");
    assert!(motw_store.contains("ZoneId=3"), "got: {motw_store}");
}

#[tokio::test]
async fn preview_remote_zip_rejects_non_range_server() {
    let zip_bytes = build_raw_single_entry_zip("hello.txt", b"hello", 0x0800, 0, None, &[], false);
    let state = ZipMockServerState::new(zip_bytes, false);
    let addr = spawn_zip_mock_server(state).await;
    let url = format!("http://{addr}/no-range.zip");

    let err = preview_remote_zip(&url, &BTreeMap::new(), true)
        .await
        .expect_err("non-Range 200 OK server must fail");
    assert!(
        matches!(err, ZipPreviewError::RangeNotSupported),
        "expected RangeNotSupported, got {err:?}"
    );
}

#[tokio::test]
async fn zip_slip_drive_prefix_and_bidi_spoof_are_safely_handled() {
    // 1) Traversal `../../evil.exe` rejected
    let traversal_zip =
        build_raw_single_entry_zip("../../evil.exe", b"boom", 0x0800, 0, None, &[], false);
    let addr1 = spawn_zip_mock_server(ZipMockServerState::new(traversal_zip, true)).await;
    let err1 = preview_remote_zip(&format!("http://{addr1}/slip.zip"), &BTreeMap::new(), true)
        .await
        .expect_err("traversal entry must be rejected");
    assert!(
        matches!(err1, ZipPreviewError::UnsafeEntryPath(_)),
        "expected UnsafeEntryPath, got {err1:?}"
    );

    // 2) Windows drive letter `C:\Windows\foo` rejected
    let drive_zip =
        build_raw_single_entry_zip(r"C:\Windows\foo", b"boom", 0x0800, 0, None, &[], false);
    let addr2 = spawn_zip_mock_server(ZipMockServerState::new(drive_zip, true)).await;
    let err2 = preview_remote_zip(&format!("http://{addr2}/drive.zip"), &BTreeMap::new(), true)
        .await
        .expect_err("drive-prefixed entry must be rejected");
    assert!(
        matches!(err2, ZipPreviewError::UnsafeEntryPath(_)),
        "expected UnsafeEntryPath, got {err2:?}"
    );

    // 3) Leading slash rejected
    assert!(matches!(
        sanitize_zip_entry_path("/etc/passwd"),
        Err(ZipPreviewError::UnsafeEntryPath(_))
    ));

    // 4) Direct download_remote_zip_entry with forged unsafe entry is also rejected
    let tmp = tempdir().expect("tempdir");
    let forged = ZipPreviewEntry {
        index: 0,
        raw_name: "../../evil.exe".to_string(),
        safe_relative_path: "../../evil.exe".to_string(),
        compressed_size: 4,
        uncompressed_size: 4,
        compression_method: 0,
        crc32: compute_test_crc32(b"boom"),
        local_header_offset: 0,
        is_dir: false,
        is_encrypted: false,
    };
    let out_path = tmp.path().join("evil.exe");
    let err_dl = download_remote_zip_entry(
        &format!("http://{addr1}/slip.zip"),
        &BTreeMap::new(),
        &forged,
        &out_path,
        None,
        true,
    )
    .await
    .expect_err("unsafe entry download must fail");
    assert!(matches!(err_dl, ZipPreviewError::UnsafeEntryPath(_)));
    assert!(!out_path.exists());

    // 5) Bidi spoof + reserved Windows name sanitized cleanly
    let bidi_name = "reports/invoice_\u{202E}fdp.exe";
    let bidi_zip = build_raw_single_entry_zip(bidi_name, b"safe", 0x0800, 0, None, &[], false);
    let addr3 = spawn_zip_mock_server(ZipMockServerState::new(bidi_zip, true)).await;
    let preview = preview_remote_zip(&format!("http://{addr3}/bidi.zip"), &BTreeMap::new(), true)
        .await
        .expect("bidi filename should be sanitized");
    assert_eq!(
        preview.entries[0].safe_relative_path,
        "reports/invoice_fdp.exe"
    );
    assert!(!preview.entries[0].safe_relative_path.contains('\u{202E}'));

    assert_eq!(
        sanitize_zip_entry_path("folder/CON.txt").expect("reserved name sanitized"),
        "folder/_CON.txt"
    );
}

#[tokio::test]
async fn corrupted_payload_triggers_crc_mismatch_without_creating_or_corrupting_output() {
    let payload = b"integrity-checked-payload-bytes-1234567890";
    let zip_bytes = build_raw_single_entry_zip("data.bin", payload, 0x0800, 0, None, &[], false);
    let state = ZipMockServerState::new(zip_bytes, true);
    let addr = spawn_zip_mock_server(state.clone()).await;
    let url = format!("http://{addr}/corrupt.zip");

    let preview = preview_remote_zip(&url, &BTreeMap::new(), true)
        .await
        .expect("preview should succeed");
    let entry = &preview.entries[0];

    // Corrupt a byte inside the payload in the server buffer (local header is 30 + 8 = 38 bytes).
    {
        let mut guard = state.data.lock().expect("lock data");
        guard[38] ^= 0xFF;
    }

    let tmp = tempdir().expect("tempdir");

    // Case A: output does not exist -> must remain absent after CRC mismatch
    let fresh_out = tmp.path().join("fresh.bin");
    let err_a = download_remote_zip_entry(&url, &BTreeMap::new(), entry, &fresh_out, None, true)
        .await
        .expect_err("corrupted payload must fail CRC check");
    assert!(
        matches!(err_a, ZipPreviewError::CrcMismatch { .. }),
        "expected CrcMismatch, got {err_a:?}"
    );
    assert!(
        !fresh_out.exists(),
        "output_path must not be created on CrcMismatch"
    );

    // Case B: pre-existing output -> must not be overwritten or corrupted
    let existing_out = tmp.path().join("existing.bin");
    std::fs::write(&existing_out, b"keep-intact").expect("write existing");
    let err_b = download_remote_zip_entry(&url, &BTreeMap::new(), entry, &existing_out, None, true)
        .await
        .expect_err("corrupted payload must fail CRC check");
    assert!(matches!(err_b, ZipPreviewError::CrcMismatch { .. }));
    assert_eq!(
        std::fs::read(&existing_out).expect("read existing"),
        b"keep-intact"
    );

    // Case C: Deflate entry with mismatched CRC32 must return CrcMismatch without creating output
    let (mut multi_zip, _, _) = build_multi_entry_zip();
    let multi_state = ZipMockServerState::new(multi_zip.clone(), true);
    let multi_addr = spawn_zip_mock_server(multi_state.clone()).await;
    let multi_url = format!("http://{multi_addr}/multi-corrupt.zip");
    let multi_preview = preview_remote_zip(&multi_url, &BTreeMap::new(), true)
        .await
        .expect("preview should succeed");

    let mut wrong_crc_deflate = multi_preview.entries[1].clone();
    wrong_crc_deflate.crc32 ^= 0xDEAD_BEEF;
    let def_crc_out = tmp.path().join("wrong_crc_deflate.txt");
    let err_c = download_remote_zip_entry(
        &multi_url,
        &BTreeMap::new(),
        &wrong_crc_deflate,
        &def_crc_out,
        None,
        true,
    )
    .await
    .expect_err("deflate CRC mismatch must fail");
    assert!(
        matches!(err_c, ZipPreviewError::CrcMismatch { .. }),
        "expected CrcMismatch for deflate entry with wrong CRC, got {err_c:?}"
    );
    assert!(!def_crc_out.exists());

    // Case D: bit-flipped Deflate stream must fail cleanly (CrcMismatch or ArchiveTooLarge) without creating output
    let def_entry = &multi_preview.entries[1];
    let corrupt_pos = (def_entry.local_header_offset as usize)
        + 30
        + def_entry.raw_name.len()
        + (def_entry.compressed_size as usize / 2);
    multi_zip[corrupt_pos] ^= 0xFF;
    *multi_state.data.lock().expect("lock multi") = multi_zip;

    let def_out = tmp.path().join("corrupt_deflate.txt");
    let err_d = download_remote_zip_entry(
        &multi_url,
        &BTreeMap::new(),
        def_entry,
        &def_out,
        None,
        true,
    )
    .await
    .expect_err("corrupted deflate bitstream must fail");
    assert!(
        matches!(
            err_d,
            ZipPreviewError::CrcMismatch { .. } | ZipPreviewError::ArchiveTooLarge(_)
        ),
        "expected CrcMismatch or ArchiveTooLarge for corrupted deflate stream, got {err_d:?}"
    );
    assert!(!def_out.exists());
}

#[tokio::test]
async fn encrypted_entry_is_flagged_in_preview_and_rejected_on_download() {
    // GP bit 0 (0x0001) marks encrypted entry; bit 11 (0x0800) marks UTF-8.
    let zip_bytes =
        build_raw_single_entry_zip("secret.txt", b"ciphertext", 0x0801, 0, None, &[], false);
    let state = ZipMockServerState::new(zip_bytes, true);
    let addr = spawn_zip_mock_server(state).await;
    let url = format!("http://{addr}/encrypted.zip");

    let preview = preview_remote_zip(&url, &BTreeMap::new(), true)
        .await
        .expect("preview should list encrypted entry");
    assert_eq!(preview.entries.len(), 1);
    assert!(preview.entries[0].is_encrypted);

    let tmp = tempdir().expect("tempdir");
    let out_path = tmp.path().join("secret.txt");
    let err = download_remote_zip_entry(
        &url,
        &BTreeMap::new(),
        &preview.entries[0],
        &out_path,
        None,
        true,
    )
    .await
    .expect_err("encrypted entry download must fail");
    assert!(
        matches!(err, ZipPreviewError::EncryptedEntryUnsupported(_)),
        "expected EncryptedEntryUnsupported, got {err:?}"
    );
    assert!(!out_path.exists());
}

#[tokio::test]
async fn preview_and_extract_support_zip64_and_large_archive_comments() {
    let payload = b"zip64-payload-content-verified";
    let comment = vec![b'C'; 20_000];
    let zip_bytes = build_raw_single_entry_zip(
        "archive64/item.txt",
        payload,
        0x0800,
        0,
        None,
        &comment,
        true,
    );
    let state = ZipMockServerState::new(zip_bytes, true);
    let addr = spawn_zip_mock_server(state).await;
    let url = format!("http://{addr}/zip64.zip");

    let preview = preview_remote_zip(&url, &BTreeMap::new(), true)
        .await
        .expect("ZIP64 with 20 KB comment should preview cleanly");
    assert_eq!(preview.entry_count, 1);
    assert_eq!(preview.entries[0].safe_relative_path, "archive64/item.txt");
    assert_eq!(preview.entries[0].uncompressed_size, payload.len() as u64);

    let tmp = tempdir().expect("tempdir");
    let out_path = tmp.path().join("item.txt");
    let written = download_remote_zip_entry(
        &url,
        &BTreeMap::new(),
        &preview.entries[0],
        &out_path,
        None,
        true,
    )
    .await
    .expect("ZIP64 entry extraction should succeed");
    assert_eq!(written, payload.len() as u64);
    assert_eq!(std::fs::read(&out_path).expect("read"), payload);
}

#[tokio::test]
async fn url_validation_and_unsupported_compression_guards() {
    for bad in [
        "file:///C:/Windows/win.ini",
        "ftp://example.com/archive.zip",
        "http://127.0.0.1:8080/local.zip",
    ] {
        let err = preview_remote_zip(bad, &BTreeMap::new(), false)
            .await
            .expect_err("disallowed URL must be rejected");
        assert!(
            matches!(err, ZipPreviewError::InvalidUrl(_)),
            "expected InvalidUrl for {bad}, got {err:?}"
        );
    }

    // Compression method 12 (BZIP2) must be rejected on download
    let bzip_zip =
        build_raw_single_entry_zip("data.bz2", b"fake-bz2", 0x0800, 12, None, &[], false);
    let addr = spawn_zip_mock_server(ZipMockServerState::new(bzip_zip, true)).await;
    let url = format!("http://{addr}/bzip.zip");
    let preview = preview_remote_zip(&url, &BTreeMap::new(), true)
        .await
        .expect("preview should list entry");
    let tmp = tempdir().expect("tempdir");
    let err = download_remote_zip_entry(
        &url,
        &BTreeMap::new(),
        &preview.entries[0],
        &tmp.path().join("data.bz2"),
        None,
        true,
    )
    .await
    .expect_err("unsupported compression method must fail");
    assert!(matches!(
        err,
        ZipPreviewError::UnsupportedCompressionMethod(12)
    ));

    // Directory entry must be rejected on download
    let dir_zip = build_raw_single_entry_zip("subdir/", b"", 0x0800, 0, None, &[], false);
    let dir_addr = spawn_zip_mock_server(ZipMockServerState::new(dir_zip, true)).await;
    let dir_url = format!("http://{dir_addr}/dir.zip");
    let dir_preview = preview_remote_zip(&dir_url, &BTreeMap::new(), true)
        .await
        .expect("dir preview should succeed");
    assert!(dir_preview.entries[0].is_dir);
    let dir_err = download_remote_zip_entry(
        &dir_url,
        &BTreeMap::new(),
        &dir_preview.entries[0],
        &tmp.path().join("subdir"),
        None,
        true,
    )
    .await
    .expect_err("directory entry download must fail");
    assert!(matches!(dir_err, ZipPreviewError::EntryNotFound(_)));

    // Oversized Central Directory (> 16 MiB) must be rejected before reading CD
    let mut oversized_eocd = Vec::new();
    oversized_eocd.extend_from_slice(&0x06054b50u32.to_le_bytes());
    oversized_eocd.extend_from_slice(&0u16.to_le_bytes());
    oversized_eocd.extend_from_slice(&0u16.to_le_bytes());
    oversized_eocd.extend_from_slice(&1u16.to_le_bytes());
    oversized_eocd.extend_from_slice(&1u16.to_le_bytes());
    oversized_eocd.extend_from_slice(&(20u32 * 1024 * 1024).to_le_bytes()); // 20 MiB CD size
    oversized_eocd.extend_from_slice(&0u32.to_le_bytes());
    oversized_eocd.extend_from_slice(&0u16.to_le_bytes());
    let oversized_addr = spawn_zip_mock_server(ZipMockServerState::new(oversized_eocd, true)).await;
    let oversized_err = preview_remote_zip(
        &format!("http://{oversized_addr}/huge-cd.zip"),
        &BTreeMap::new(),
        true,
    )
    .await
    .expect_err("oversized Central Directory must be rejected");
    assert!(
        matches!(oversized_err, ZipPreviewError::ArchiveTooLarge(_)),
        "expected ArchiveTooLarge, got {oversized_err:?}"
    );
}

#[tokio::test]
async fn blocked_unsafe_host_referer_and_redirect_return_content_safety_blocked() {
    // 1) Unsafe host blocked immediately before any network traffic
    let err_host = preview_remote_zip_with_options(
        "https://pornhub.com/downloads/sample.zip",
        &BTreeMap::new(),
        false,
        &HttpClientOptions::default(),
    )
    .await
    .expect_err("unsafe host must be blocked by Content Safety Shield");
    assert!(
        matches!(err_host, ZipPreviewError::ContentSafetyBlocked(_)),
        "expected ContentSafetyBlocked for unsafe host, got {err_host:?}"
    );

    // 2) Unsafe Referer header blocked on otherwise safe archive URL
    let zip_bytes =
        build_raw_single_entry_zip("readme.txt", b"safe-content", 0x0800, 0, None, &[], false);
    let state = ZipMockServerState::new(zip_bytes.clone(), true);
    let addr = spawn_zip_mock_server(state.clone()).await;
    let url = format!("http://{addr}/safe.zip");

    let mut bad_headers = BTreeMap::new();
    bad_headers.insert(
        "Referer".to_string(),
        "https://pornhub.com/landing".to_string(),
    );
    let err_ref =
        preview_remote_zip_with_options(&url, &bad_headers, true, &HttpClientOptions::default())
            .await
            .expect_err("unsafe Referer must be blocked");
    assert!(
        matches!(err_ref, ZipPreviewError::ContentSafetyBlocked(_)),
        "expected ContentSafetyBlocked for unsafe Referer, got {err_ref:?}"
    );
    assert_eq!(
        state.request_count.load(Ordering::SeqCst),
        0,
        "blocked Referer must not send HTTP requests"
    );

    // 3) Redirect from safe URL to unsafe final_url path must be blocked
    let redirect_listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind redirect server");
    let redirect_addr = redirect_listener.local_addr().expect("redirect addr");
    let redirect_zip = zip_bytes;
    let redirect_task = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = redirect_listener.accept().await else {
                break;
            };
            let data = redirect_zip.clone();
            tokio::spawn(async move {
                let mut req_buf = Vec::with_capacity(1024);
                let mut chunk = [0u8; 512];
                let header_end = loop {
                    match socket.read(&mut chunk).await {
                        Ok(0) => return,
                        Ok(n) => {
                            req_buf.extend_from_slice(&chunk[..n]);
                            if let Some(pos) = req_buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                break pos + 4;
                            }
                        }
                        Err(_) => return,
                    }
                };
                let head = String::from_utf8_lossy(&req_buf[..header_end]);
                let first_line = head.lines().next().unwrap_or("");
                if first_line.contains("/safe-start.zip") {
                    let resp = format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://{redirect_addr}/porn/evil.zip\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                } else {
                    let resp = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-0/{}\r\nContent-Length: 1\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.write_all(&data[0..1]).await;
                }
                let _ = socket.shutdown().await;
            });
        }
    });

    let err_redir = preview_remote_zip_with_options(
        &format!("http://{redirect_addr}/safe-start.zip"),
        &BTreeMap::new(),
        true,
        &HttpClientOptions::default(),
    )
    .await
    .expect_err("redirect to unsafe final_url must be blocked");
    redirect_task.abort();
    assert!(
        matches!(err_redir, ZipPreviewError::ContentSafetyBlocked(_)),
        "expected ContentSafetyBlocked for unsafe redirect final_url, got {err_redir:?}"
    );
}

#[tokio::test]
async fn masquerading_zip_entry_filename_is_rejected_on_extraction() {
    let payload = b"not-a-real-video-binary";
    let zip_bytes =
        build_raw_single_entry_zip("clips/video.mp4.exe", payload, 0x0800, 0, None, &[], false);
    let state = ZipMockServerState::new(zip_bytes, true);
    let addr = spawn_zip_mock_server(state.clone()).await;
    let url = format!("http://{addr}/bundle.zip");

    let preview = preview_remote_zip_with_options(
        &url,
        &BTreeMap::new(),
        true,
        &HttpClientOptions::default(),
    )
    .await
    .expect("preview should list entries cleanly");
    assert_eq!(preview.entries.len(), 1);
    assert_eq!(preview.entries[0].safe_relative_path, "clips/video.mp4.exe");

    state.reset_counters();
    let tmp = tempdir().expect("tempdir");
    let out_path = tmp.path().join("video.mp4.exe");
    let err = download_remote_zip_entry_with_options(
        &url,
        &BTreeMap::new(),
        &preview.entries[0],
        &out_path,
        None,
        true,
        &HttpClientOptions::default(),
    )
    .await
    .expect_err("masquerading executable entry must be blocked on extraction");
    assert!(
        matches!(err, ZipPreviewError::ContentSafetyBlocked(_)),
        "expected ContentSafetyBlocked for video.mp4.exe, got {err:?}"
    );
    assert!(
        !out_path.exists(),
        "blocked entry must not be written to disk"
    );
    assert_eq!(
        state.request_count.load(Ordering::SeqCst),
        0,
        "masquerading check must reject before fetching payload"
    );

    // Also reject when dest_path itself has a masquerading double-extension filename
    let safe_zip =
        build_raw_single_entry_zip("docs/readme.txt", b"hello", 0x0800, 0, None, &[], false);
    let safe_addr = spawn_zip_mock_server(ZipMockServerState::new(safe_zip, true)).await;
    let safe_url = format!("http://{safe_addr}/safe.zip");
    let safe_preview = preview_remote_zip(&safe_url, &BTreeMap::new(), true)
        .await
        .expect("safe preview");
    let bad_dest = tmp.path().join("invoice.pdf.exe");
    let err_dest = download_remote_zip_entry_with_options(
        &safe_url,
        &BTreeMap::new(),
        &safe_preview.entries[0],
        &bad_dest,
        None,
        true,
        &HttpClientOptions::default(),
    )
    .await
    .expect_err("masquerading destination filename must be blocked");
    assert!(
        matches!(err_dest, ZipPreviewError::ContentSafetyBlocked(_)),
        "expected ContentSafetyBlocked for masquerading dest_path, got {err_dest:?}"
    );
    assert!(!bad_dest.exists());
}

#[tokio::test]
async fn preview_and_extract_route_through_local_http_proxy_and_redact_secrets() {
    let payload = b"proxied-zip-entry-payload-bytes-ok";
    let zip_bytes =
        build_raw_single_entry_zip("proxied/hello.txt", payload, 0x0800, 0, None, &[], false);

    let proxy_listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock proxy");
    let proxy_port = proxy_listener.local_addr().expect("proxy addr").port();
    let proxy_hits = Arc::new(AtomicU64::new(0));
    let proxy_hits_srv = Arc::clone(&proxy_hits);
    let data_arc = Arc::new(zip_bytes);

    // base64("alice:ZipProxyPass#7") == "YWxpY2U6WmlwUHJveHlQYXNzIzc="
    let expected_proxy_auth = "Basic YWxpY2U6WmlwUHJveHlQYXNzIzc=";

    let proxy_task = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = proxy_listener.accept().await else {
                break;
            };
            let data = Arc::clone(&data_arc);
            let hits = Arc::clone(&proxy_hits_srv);
            tokio::spawn(async move {
                let mut req_buf = Vec::with_capacity(2048);
                let mut chunk = [0u8; 1024];
                let header_end = loop {
                    match socket.read(&mut chunk).await {
                        Ok(0) => return,
                        Ok(n) => {
                            req_buf.extend_from_slice(&chunk[..n]);
                            if let Some(pos) = req_buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                break pos + 4;
                            }
                        }
                        Err(_) => return,
                    }
                };
                let head = String::from_utf8_lossy(&req_buf[..header_end]);
                let req_line = head.lines().next().unwrap_or("");
                let mut proxy_auth: Option<String> = None;
                let mut range_hdr: Option<String> = None;
                for line in head.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("proxy-authorization") {
                            proxy_auth = Some(v.trim().to_string());
                        } else if k.trim().eq_ignore_ascii_case("range") {
                            range_hdr = Some(v.trim().to_string());
                        }
                    }
                }

                if proxy_auth.as_deref() != Some(expected_proxy_auth)
                    || !req_line.contains("http://zip-proxy-test.example/archive.zip")
                {
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    let _ = socket.shutdown().await;
                    return;
                }

                hits.fetch_add(1, Ordering::SeqCst);
                let total = data.len();
                if let Some((start, end)) = range_hdr
                    .as_deref()
                    .and_then(|r| parse_range_header(r, total))
                {
                    let slice = &data[start..=end];
                    let resp = format!(
                        "HTTP/1.1 206 Partial Content\r\n\
                         Accept-Ranges: bytes\r\n\
                         Content-Range: bytes {start}-{end}/{total}\r\n\
                         Content-Length: {}\r\n\
                         Connection: close\r\n\r\n",
                        slice.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.write_all(slice).await;
                } else {
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                }
                let _ = socket.shutdown().await;
            });
        }
    });

    let client_opts = HttpClientOptions {
        proxy: Some(ProxyConfig {
            mode: ProxyMode::Manual,
            scheme: ProxyScheme::Http,
            host: "127.0.0.1".to_string(),
            port: proxy_port,
            username: Some("alice".to_string()),
            password: Some("ZipProxyPass#7".to_string()),
            no_proxy: Vec::new(),
        }),
        ..Default::default()
    };

    let target_url = "http://zip-proxy-test.example/archive.zip";
    let preview =
        preview_remote_zip_with_options(target_url, &BTreeMap::new(), false, &client_opts)
            .await
            .expect("preview via local HTTP proxy must succeed");
    assert_eq!(preview.entry_count, 1);
    assert_eq!(preview.entries[0].safe_relative_path, "proxied/hello.txt");
    assert!(
        proxy_hits.load(Ordering::SeqCst) >= 2,
        "expected proxy to receive preview Range requests"
    );

    let tmp = tempdir().expect("tempdir");
    let out_path = tmp.path().join("hello.txt");
    let written = download_remote_zip_entry_with_options(
        &preview.url,
        &BTreeMap::new(),
        &preview.entries[0],
        &out_path,
        None,
        false,
        &client_opts,
    )
    .await
    .expect("selective extract via local HTTP proxy must succeed");
    assert_eq!(written, payload.len() as u64);
    assert_eq!(std::fs::read(&out_path).expect("read"), payload);
    proxy_task.abort();

    // Unreachable SOCKS5 proxy error must redact credentials
    let dead_opts = HttpClientOptions {
        proxy: Some(ProxyConfig {
            mode: ProxyMode::Manual,
            scheme: ProxyScheme::Socks5,
            host: "127.0.0.1".to_string(),
            port: 1,
            username: Some("bob".to_string()),
            password: Some("NeverLeakZipSecret99".to_string()),
            no_proxy: Vec::new(),
        }),
        ..Default::default()
    };
    let err = preview_remote_zip_with_options(target_url, &BTreeMap::new(), false, &dead_opts)
        .await
        .expect_err("unreachable proxy must fail");
    let msg = err.to_string();
    assert!(
        !msg.contains("NeverLeakZipSecret99"),
        "error message leaked proxy secret: {msg}"
    );
}
