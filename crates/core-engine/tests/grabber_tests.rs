use std::collections::BTreeMap;
use std::net::SocketAddr;

use core_engine::grabber::{
    classify_link_category, crawl_site_links, extract_links_from_html, filter_grabbed_links,
    GrabberError, GrabberRequest,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

#[test]
fn classify_link_category_covers_all_buckets() {
    assert_eq!(classify_link_category("mp4"), "video");
    assert_eq!(classify_link_category(".MKV"), "video");
    assert_eq!(classify_link_category("mp3"), "music");
    assert_eq!(classify_link_category("pdf"), "documents");
    assert_eq!(classify_link_category("zip"), "compressed");
    assert_eq!(classify_link_category("exe"), "programs");
    assert_eq!(classify_link_category("png"), "images");
    assert_eq!(classify_link_category("unknownext"), "other");
    assert_eq!(classify_link_category(""), "other");
}

#[test]
fn extract_links_from_html_resolves_relative_dedups_and_filters_schemes() {
    let html = r##"
        <html>
          <head>
            <script>var ignored = '<a href="/fake.mp4">nope</a>';</script>
          </head>
          <body>
            <!-- <a href="/commented.mp4">comment</a> -->
            <a href="/files/lecture-01.mp4#t=10"><span>Lecture</span> 1</a>
            <a href="docs/notes.pdf">Course Notes</a>
            <a href="/files/lecture-01.mp4">Duplicate Lecture 1</a>
            <a href="#top">Back to top</a>
            <a href="javascript:void(0)">JS Link</a>
            <a href="mailto:test@example.com">Email</a>
            <img src="../images/banner.png" alt="Banner">
            <img data-src="https://cdn.example.com/lazy/poster.webp" alt="Poster">
            <video src="media/intro.webm"></video>
            <audio src="/audio/track.mp3"></audio>
            <source src="/video/clip.mkv">
          </body>
        </html>
    "##;

    let links = extract_links_from_html("https://example.com/course/index.html", html);
    let urls: Vec<&str> = links.iter().map(|l| l.url.as_str()).collect();

    assert_eq!(
        urls,
        vec![
            "https://example.com/files/lecture-01.mp4",
            "https://example.com/course/docs/notes.pdf",
            "https://example.com/images/banner.png",
            "https://cdn.example.com/lazy/poster.webp",
            "https://example.com/course/media/intro.webm",
            "https://example.com/audio/track.mp3",
            "https://example.com/video/clip.mkv",
        ]
    );

    assert_eq!(links[0].filename, "lecture-01.mp4");
    assert_eq!(links[0].extension, "mp4");
    assert_eq!(links[0].link_text, "Lecture 1");
    assert_eq!(links[0].category, "video");
    assert_eq!(links[0].source_tag, "a");

    assert_eq!(links[1].category, "documents");
    assert_eq!(links[2].source_tag, "img");
    assert_eq!(links[2].category, "images");
    assert_eq!(links[3].source_tag, "img");
    assert_eq!(links[4].source_tag, "video");
    assert_eq!(links[5].source_tag, "audio");
    assert_eq!(links[5].category, "music");
    assert_eq!(links[6].source_tag, "source");
}

#[test]
fn filter_grabbed_links_matches_case_insensitively_or_keeps_all() {
    let html = r#"
        <a href="/a.mp4">A</a>
        <a href="/b.PDF">B</a>
        <a href="/c.zip">C</a>
    "#;
    let links = extract_links_from_html("https://example.com/", html);

    let all = filter_grabbed_links(links.clone(), &[]);
    assert_eq!(all.len(), 3);

    let filtered = filter_grabbed_links(links, &[".MP4".to_string(), "pdf".to_string()]);
    let urls: Vec<&str> = filtered.iter().map(|l| l.url.as_str()).collect();
    assert_eq!(
        urls,
        vec!["https://example.com/a.mp4", "https://example.com/b.PDF"]
    );
}

async fn spawn_crawl_test_server() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind crawl listener");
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
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");

                let (status, content_type, body) = match path {
                    "/" => (
                        "200 OK",
                        "text/html; charset=utf-8",
                        r#"<html><body>
                            <a href="/files/root.mp4">Root Video</a>
                            <a href="/files/guide.pdf">Guide</a>
                            <a href="/pages/week1.html">Week 1</a>
                        </body></html>"#,
                    ),
                    "/pages/week1.html" => (
                        "200 OK",
                        "text/html; charset=utf-8",
                        r#"<html><body>
                            <a href="/files/root.mp4">Dup Root</a>
                            <a href="/files/week1.mp4">Week 1 Video</a>
                            <a href="/pages/week2.html">Week 2</a>
                        </body></html>"#,
                    ),
                    "/pages/week2.html" => (
                        "200 OK",
                        "text/html; charset=utf-8",
                        r#"<html><body>
                            <a href="/files/week2.mp4">Week 2 Video</a>
                        </body></html>"#,
                    ),
                    _ => ("404 Not Found", "text/plain", "not found"),
                };

                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            });
        }
    });

    addr
}

#[tokio::test]
async fn crawl_site_links_respects_depth_and_extension_filter() {
    let addr = spawn_crawl_test_server().await;
    let root_url = format!("http://{addr}/");
    let (_tx, rx) = watch::channel(false);

    // Depth 0: only root page
    let depth0 = crawl_site_links(
        GrabberRequest {
            root_url: root_url.clone(),
            max_depth: 0,
            max_pages: 10,
            allowed_extensions: vec!["mp4".to_string()],
            same_origin_only: true,
            headers: BTreeMap::new(),
        },
        rx.clone(),
    )
    .await
    .expect("depth 0 crawl");
    let urls0: Vec<&str> = depth0.iter().map(|l| l.url.as_str()).collect();
    assert_eq!(urls0, vec![format!("http://{addr}/files/root.mp4")]);

    // Depth 1: root + week1.html (deduped, without week2.mp4)
    let depth1 = crawl_site_links(
        GrabberRequest {
            root_url: root_url.clone(),
            max_depth: 1,
            max_pages: 10,
            allowed_extensions: vec!["mp4".to_string()],
            same_origin_only: true,
            headers: BTreeMap::new(),
        },
        rx.clone(),
    )
    .await
    .expect("depth 1 crawl");
    let urls1: Vec<&str> = depth1.iter().map(|l| l.url.as_str()).collect();
    assert_eq!(
        urls1,
        vec![
            format!("http://{addr}/files/root.mp4"),
            format!("http://{addr}/files/week1.mp4"),
        ]
    );

    // Depth 2: includes week2.mp4 as well
    let depth2 = crawl_site_links(
        GrabberRequest {
            root_url: root_url.clone(),
            max_depth: 2,
            max_pages: 10,
            allowed_extensions: vec!["mp4".to_string()],
            same_origin_only: true,
            headers: BTreeMap::new(),
        },
        rx,
    )
    .await
    .expect("depth 2 crawl");
    let urls2: Vec<&str> = depth2.iter().map(|l| l.url.as_str()).collect();
    assert_eq!(
        urls2,
        vec![
            format!("http://{addr}/files/root.mp4"),
            format!("http://{addr}/files/week1.mp4"),
            format!("http://{addr}/files/week2.mp4"),
        ]
    );
}

#[tokio::test]
async fn crawl_site_links_stops_when_cancelled() {
    let addr = spawn_crawl_test_server().await;
    let (_tx, rx) = watch::channel(true);

    let err = crawl_site_links(
        GrabberRequest {
            root_url: format!("http://{addr}/"),
            max_depth: 1,
            max_pages: 10,
            allowed_extensions: vec![],
            same_origin_only: true,
            headers: BTreeMap::new(),
        },
        rx,
    )
    .await;

    assert!(matches!(err, Err(GrabberError::Cancelled)));
}
