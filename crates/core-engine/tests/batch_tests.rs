use std::collections::BTreeMap;
use std::net::SocketAddr;

use core_engine::batch::{
    detect_numeric_sequence, expand_batch_pattern, parse_url_list, smart_probe_padding, BatchError,
    MAX_BATCH_URLS,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[test]
fn detect_numeric_sequence_handles_padded_unpadded_query_and_invalid() {
    let padded = detect_numeric_sequence("https://site.com/lec-001.mp4").expect("detect padded");
    assert_eq!(padded.prefix, "https://site.com/lec-");
    assert_eq!(padded.suffix, ".mp4");
    assert_eq!(padded.start, 1);
    assert_eq!(padded.pad_width, 3);
    assert_eq!(padded.sample_pattern, "https://site.com/lec-[001-010].mp4");

    let unpadded =
        detect_numeric_sequence("https://site.com/2025/ep-7.mkv?token=abc").expect("detect query");
    assert_eq!(unpadded.prefix, "https://site.com/2025/ep-");
    assert_eq!(unpadded.suffix, ".mkv?token=abc");
    assert_eq!(unpadded.start, 7);
    assert_eq!(unpadded.pad_width, 1);
    assert_eq!(
        unpadded.sample_pattern,
        "https://site.com/2025/ep-[7-16].mkv?token=abc"
    );

    assert!(detect_numeric_sequence("https://site.com/archive.zip").is_none());
    assert!(detect_numeric_sequence("https://site.com/no-digits.mp4").is_none());
    assert!(detect_numeric_sequence("ftp://site.com/lec-001.mp4").is_none());

    let split = detect_numeric_sequence("https://site.com/archive.001").expect("split archive");
    assert_eq!(split.prefix, "https://site.com/archive.");
    assert_eq!(split.suffix, "");
    assert_eq!(split.pad_width, 3);
    assert_eq!(split.sample_pattern, "https://site.com/archive.[001-010]");
}

#[test]
fn expand_batch_pattern_numeric_padded_step_alpha_and_cartesian() {
    let padded = expand_batch_pattern("https://site.com/lec-[001-100].mp4").expect("001-100");
    assert_eq!(padded.len(), 100);
    assert_eq!(padded[0], "https://site.com/lec-001.mp4");
    assert_eq!(padded[8], "https://site.com/lec-009.mp4");
    assert_eq!(padded[9], "https://site.com/lec-010.mp4");
    assert_eq!(padded[99], "https://site.com/lec-100.mp4");

    let unpadded = expand_batch_pattern("https://site.com/lec-[1-10].mp4").expect("1-10");
    assert_eq!(unpadded.len(), 10);
    assert_eq!(unpadded[0], "https://site.com/lec-1.mp4");
    assert_eq!(unpadded[9], "https://site.com/lec-10.mp4");

    let stepped = expand_batch_pattern("https://site.com/lec-[01-10:2].mp4").expect("step 2");
    assert_eq!(
        stepped,
        vec![
            "https://site.com/lec-01.mp4",
            "https://site.com/lec-03.mp4",
            "https://site.com/lec-05.mp4",
            "https://site.com/lec-07.mp4",
            "https://site.com/lec-09.mp4",
        ]
    );

    let alpha = expand_batch_pattern("https://site.com/part-[a-e].rar").expect("alpha");
    assert_eq!(
        alpha,
        vec![
            "https://site.com/part-a.rar",
            "https://site.com/part-b.rar",
            "https://site.com/part-c.rar",
            "https://site.com/part-d.rar",
            "https://site.com/part-e.rar",
        ]
    );

    let alpha_upper = expand_batch_pattern("https://site.com/vol-[A-E:2].zip").expect("alpha step");
    assert_eq!(
        alpha_upper,
        vec![
            "https://site.com/vol-A.zip",
            "https://site.com/vol-C.zip",
            "https://site.com/vol-E.zip",
        ]
    );

    let multi = expand_batch_pattern("https://site.com/s[01-02]/ep[1-3].mp4").expect("cartesian");
    assert_eq!(
        multi,
        vec![
            "https://site.com/s01/ep1.mp4",
            "https://site.com/s01/ep2.mp4",
            "https://site.com/s01/ep3.mp4",
            "https://site.com/s02/ep1.mp4",
            "https://site.com/s02/ep2.mp4",
            "https://site.com/s02/ep3.mp4",
        ]
    );
}

#[test]
fn expand_batch_pattern_enforces_cap_and_rejects_invalid() {
    let at_cap = expand_batch_pattern("https://site.com/f-[1-1000].bin").expect("1000 allowed");
    assert_eq!(at_cap.len(), MAX_BATCH_URLS);

    let over_cap = expand_batch_pattern("https://site.com/f-[1-1001].bin");
    assert!(matches!(over_cap, Err(BatchError::TooManyUrls { .. })));

    let multi_over_cap = expand_batch_pattern("https://site.com/s[1-50]/e[1-25].bin");
    assert!(matches!(
        multi_over_cap,
        Err(BatchError::TooManyUrls { .. })
    ));

    assert!(expand_batch_pattern("https://site.com/f-[10-1].bin").is_err());
    assert!(expand_batch_pattern("https://site.com/f-[1-5:0].bin").is_err());
    assert!(expand_batch_pattern("https://site.com/f-[a-Z].bin").is_err());
    assert!(expand_batch_pattern("https://site.com/f-[1-5.bin").is_err());
    assert!(expand_batch_pattern("ftp://site.com/f-[1-2].bin").is_err());
}

#[test]
fn parse_url_list_validates_dedups_and_accepts_magnets() {
    let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=test";
    let raw = format!(
        "
        # Comment line
        https://example.com/a.mp4
        ftp://example.com/nope.mp4
        https://example.com/a.mp4
        {magnet}
        javascript:alert(1)
        -evil-flag
        http://example.com/b.zip
        {magnet}
        "
    );

    let parsed = parse_url_list(&raw);
    assert_eq!(
        parsed,
        vec![
            "https://example.com/a.mp4".to_string(),
            magnet.to_string(),
            "http://example.com/b.zip".to_string(),
        ]
    );
}

async fn spawn_padding_probe_server(reject_head_with_405: bool) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind probe listener");
    let addr = listener.local_addr().expect("local addr");

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let n = match socket.read(&mut buf).await {
                    Ok(n) if n > 0 => n,
                    _ => return,
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let path = parts.next().unwrap_or("");

                let resp = if reject_head_with_405 && method == "HEAD" {
                    "HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_string()
                } else if path == "/lec-001.mp4" {
                    if method == "GET" {
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-0/10\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx"
                            .to_string()
                    } else {
                        "HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\n"
                            .to_string()
                    }
                } else {
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_string()
                };

                let _ = socket.write_all(resp.as_bytes()).await;
            });
        }
    });

    addr
}

#[tokio::test]
async fn smart_probe_padding_auto_detects_three_digit_padding_via_head() {
    let addr = spawn_padding_probe_server(false).await;
    let template = format!("http://{addr}/lec-*.mp4");
    let result = smart_probe_padding(&template, &BTreeMap::new())
        .await
        .expect("probe 001");

    assert_eq!(result.pad_width, 3);
    assert_eq!(result.status_code, 200);
    assert_eq!(result.sample_url, format!("http://{addr}/lec-001.mp4"));
    assert_eq!(
        result.matched_pattern,
        format!("http://{addr}/lec-[001-010].mp4")
    );
}

#[tokio::test]
async fn smart_probe_padding_falls_back_to_range_get_on_405() {
    let addr = spawn_padding_probe_server(true).await;
    let template = format!("http://{addr}/lec-*.mp4");
    let result = smart_probe_padding(&template, &BTreeMap::new())
        .await
        .expect("probe 001 via GET fallback");

    assert_eq!(result.pad_width, 3);
    assert_eq!(result.status_code, 206);
    assert_eq!(result.sample_url, format!("http://{addr}/lec-001.mp4"));
    assert_eq!(
        result.matched_pattern,
        format!("http://{addr}/lec-[001-010].mp4")
    );
}
