use core_engine::torrent::{
    derive_torrent_subfolder, filter_selected_files, should_stop_seeding, TorrentError,
    TorrentFileItem, TorrentManager, TorrentSource,
};
use tempfile::tempdir;
use tokio::sync::{mpsc, watch};

/// Build a minimal valid BEP-3 single-file .torrent bencode payload.
/// Uses standard SHA-1 digest of the piece data (16 bytes: b"HMDM_TORRENT_OK!").
fn build_single_file_torrent_bytes() -> (Vec<u8>, &'static [u8], String) {
    let payload: &'static [u8] = b"HMDM_TORRENT_OK!";
    // Known SHA-1 of b"HMDM_TORRENT_OK!" computed with standard SHA-1:
    // Let's use a 16-byte all-zero payload whose SHA-1 is well-known, OR b"abc" (SHA-1: a9993e364706816aba3e25717850c26c9cd0d89d)!
    // Using b"abc" is a FIPS 180-4 test vector with guaranteed exact SHA-1!
    let _ = payload;
    let data: &'static [u8] = b"abc";
    let piece_sha1: [u8; 20] = [
        0xa9, 0x99, 0x3e, 0x36, 0x47, 0x06, 0x81, 0x6a, 0xba, 0x3e, 0x25, 0x71, 0x78, 0x50, 0xc2,
        0x6c, 0x9c, 0xd0, 0xd8, 0x9d,
    ];

    // Bencoded info dict (keys in strict lexicographical order: length, name, piece length, pieces):
    let mut info = Vec::new();
    info.extend_from_slice(b"d");
    info.extend_from_slice(b"6:lengthi3e");
    info.extend_from_slice(b"4:name10:sample.txt");
    info.extend_from_slice(b"12:piece lengthi16384e");
    info.extend_from_slice(b"6:pieces20:");
    info.extend_from_slice(&piece_sha1);
    info.extend_from_slice(b"e");

    // Full torrent dict: d4:info<info>e
    let mut torrent = Vec::new();
    torrent.extend_from_slice(b"d4:info");
    torrent.extend_from_slice(&info);
    torrent.extend_from_slice(b"e");

    // Expected info_hash is SHA-1(info). We compute via ring/pure-rust SHA-1?
    // Wait: let's compute exact SHA-1 of `info` with a tiny pure-Rust SHA-1 helper in test
    // so the test asserts the exact RFC 3174 SHA-1 hex string independently of librqbit!
    let expected_hash = sha1_hex(&info);
    (torrent, data, expected_hash)
}

/// Build a minimal valid BEP-3 multi-file .torrent bencode payload.
fn build_multi_file_torrent_bytes() -> (Vec<u8>, String) {
    // 2 files: sub/a.bin (2 bytes) + b.txt (1 byte) = 3 bytes total = b"abc"
    let piece_sha1: [u8; 20] = [
        0xa9, 0x99, 0x3e, 0x36, 0x47, 0x06, 0x81, 0x6a, 0xba, 0x3e, 0x25, 0x71, 0x78, 0x50, 0xc2,
        0x6c, 0x9c, 0xd0, 0xd8, 0x9d,
    ];

    // Keys in strict lexicographical order: files, name, piece length, pieces
    let mut info = Vec::new();
    info.extend_from_slice(b"d");
    info.extend_from_slice(b"5:filesl");
    info.extend_from_slice(b"d6:lengthi2e4:pathl3:sub5:a.binee");
    info.extend_from_slice(b"d6:lengthi1e4:pathl5:b.txtee");
    info.extend_from_slice(b"e");
    info.extend_from_slice(b"4:name11:bundle-pack");
    info.extend_from_slice(b"12:piece lengthi16384e");
    info.extend_from_slice(b"6:pieces20:");
    info.extend_from_slice(&piece_sha1);
    info.extend_from_slice(b"e");

    let mut torrent = Vec::new();
    torrent.extend_from_slice(b"d4:info");
    torrent.extend_from_slice(&info);
    torrent.extend_from_slice(b"e");

    let expected_hash = sha1_hex(&info);
    (torrent, expected_hash)
}

/// Independent pure-Rust RFC 3174 SHA-1 used only by tests to verify info_hash.
fn sha1_hex(data: &[u8]) -> String {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    format!("{h0:08x}{h1:08x}{h2:08x}{h3:08x}{h4:08x}")
}

#[test]
fn test_sha1_helper_matches_fips_vector() {
    assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
}

#[test]
fn filter_selected_files_handles_all_subset_dedup_and_out_of_range() {
    let files = vec![
        TorrentFileItem {
            index: 0,
            path: "a.mp4".to_string(),
            length: 100,
        },
        TorrentFileItem {
            index: 1,
            path: "b.srt".to_string(),
            length: 10,
        },
        TorrentFileItem {
            index: 2,
            path: "c.mp4".to_string(),
            length: 200,
        },
    ];

    assert_eq!(filter_selected_files(&files, None), vec![0, 1, 2]);
    assert_eq!(
        filter_selected_files(&files, Some(&[0, 2, 2, 99])),
        vec![0, 2]
    );
    assert!(filter_selected_files(&files, Some(&[])).is_empty());
}

#[test]
fn should_stop_seeding_truth_table() {
    assert!(should_stop_seeding(true, true));
    assert!(!should_stop_seeding(true, false));
    assert!(!should_stop_seeding(false, true));
    assert!(!should_stop_seeding(false, false));
}

#[tokio::test]
async fn probe_torrent_rejects_invalid_magnet_uris_before_network() {
    let dir = tempdir().expect("tempdir");
    let mgr = TorrentManager::new(dir.path().to_path_buf());

    for bad in [
        "",
        "-evil-flag",
        "https://example.com/file.torrent",
        "magnet:?dn=missing_hash",
        "magnet:?xt=urn:btih:tooshort",
        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567 with space",
    ] {
        let err = mgr
            .probe_torrent(TorrentSource::Magnet(bad.to_string()))
            .await;
        assert!(
            matches!(err, Err(TorrentError::Security(_))),
            "expected Security error for {bad:?}, got {err:?}"
        );
    }
}

#[tokio::test]
async fn probe_torrent_offline_single_file_bytes_returns_exact_metadata() {
    let dir = tempdir().expect("tempdir");
    let mgr = TorrentManager::new(dir.path().to_path_buf());
    let (bytes, _data, expected_hash) = build_single_file_torrent_bytes();

    let info = mgr
        .probe_torrent(TorrentSource::FileBytes(bytes))
        .await
        .expect("probe single-file torrent");

    assert_eq!(info.name, "sample.txt");
    assert_eq!(info.info_hash, expected_hash);
    assert_eq!(info.total_bytes, 3);
    assert_eq!(
        info.files,
        vec![TorrentFileItem {
            index: 0,
            path: "sample.txt".to_string(),
            length: 3,
        }]
    );
}

#[tokio::test]
async fn probe_torrent_offline_multi_file_path_returns_exact_files() {
    let dir = tempdir().expect("tempdir");
    let torrent_path = dir.path().join("bundle.torrent");
    let (bytes, expected_hash) = build_multi_file_torrent_bytes();
    std::fs::write(&torrent_path, &bytes).expect("write torrent fixture");

    let mgr = TorrentManager::new(dir.path().to_path_buf());
    let info = mgr
        .probe_torrent(TorrentSource::FilePath(torrent_path))
        .await
        .expect("probe multi-file torrent");

    assert_eq!(info.name, "bundle-pack");
    assert_eq!(info.info_hash, expected_hash);
    assert_eq!(info.total_bytes, 3);
    assert_eq!(
        info.files,
        vec![
            TorrentFileItem {
                index: 0,
                path: "sub/a.bin".to_string(),
                length: 2,
            },
            TorrentFileItem {
                index: 1,
                path: "b.txt".to_string(),
                length: 1,
            },
        ]
    );
}

#[tokio::test]
async fn start_torrent_auto_stops_seeding_at_100_percent_offline() {
    let dir = tempdir().expect("tempdir");
    let save_dir = dir.path().join("out");
    std::fs::create_dir_all(&save_dir).expect("mkdir out");

    let (bytes, data, expected_hash) = build_single_file_torrent_bytes();
    let source = TorrentSource::FileBytes(bytes);
    let isolated_dir = save_dir.join(derive_torrent_subfolder(&source));
    std::fs::create_dir_all(&isolated_dir).expect("mkdir isolated dir");
    // Pre-populate the exact verified payload inside the isolated subfolder so librqbit completes offline at 100%.
    std::fs::write(isolated_dir.join("sample.txt"), data).expect("write verified payload");

    let mgr = TorrentManager::new(dir.path().to_path_buf());
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (_cancel_tx, cancel_rx) = watch::channel(false);

    let probe = mgr
        .start_torrent(42, source, save_dir.clone(), None, true, tx, cancel_rx)
        .await
        .expect("start_torrent should complete offline and auto-stop seeding");

    assert_eq!(probe.info_hash, expected_hash);
    assert_eq!(probe.output_dir.as_deref(), Some(isolated_dir.as_path()));
    assert_ne!(probe.output_dir.as_deref(), Some(save_dir.as_path()));

    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }
    let last = events.last().expect("at least one progress event");
    assert_eq!(last.download_id, 42);
    assert_eq!(last.info_hash, expected_hash);
    assert!(last.finished);
    assert!(last.stopped_seeding);

    // Pausing an already-paused torrent should succeed or cleanly handle, and deleting removes it.
    mgr.delete_download(42, false)
        .await
        .expect("delete tracked torrent");
    assert!(matches!(
        mgr.pause_download(42).await,
        Err(TorrentError::NotFound(42))
    ));
}

#[tokio::test]
async fn start_torrent_respects_stop_seeding_false_and_cancellation() {
    let dir = tempdir().expect("tempdir");
    let save_dir = dir.path().join("seed_out");
    std::fs::create_dir_all(&save_dir).expect("mkdir seed_out");

    let (bytes, data, _expected_hash) = build_single_file_torrent_bytes();
    let source = TorrentSource::FileBytes(bytes.clone());
    let isolated_dir = save_dir.join(derive_torrent_subfolder(&source));
    std::fs::create_dir_all(&isolated_dir).expect("mkdir isolated dir");
    std::fs::write(isolated_dir.join("sample.txt"), data).expect("write verified payload");

    let mgr = TorrentManager::new(dir.path().to_path_buf());
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (_cancel_tx, cancel_rx) = watch::channel(false);

    mgr.start_torrent(
        77,
        TorrentSource::FileBytes(bytes.clone()),
        save_dir.clone(),
        None,
        false,
        tx,
        cancel_rx,
    )
    .await
    .expect("complete without auto-stop seeding");

    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }
    let last = events.last().expect("progress event");
    assert!(last.finished);
    assert!(!last.stopped_seeding);

    mgr.pause_download(77).await.expect("manual pause");
    mgr.delete_download(77, false)
        .await
        .expect("delete torrent");

    // Pre-cancelled watch channel immediately returns Paused.
    let (tx2, _rx2) = mpsc::unbounded_channel();
    let (_cancel_tx2, cancel_rx2) = watch::channel(true);
    let err = mgr
        .start_torrent(
            78,
            TorrentSource::FileBytes(bytes),
            save_dir,
            None,
            true,
            tx2,
            cancel_rx2,
        )
        .await;
    assert!(matches!(err, Err(TorrentError::Paused)));
}
