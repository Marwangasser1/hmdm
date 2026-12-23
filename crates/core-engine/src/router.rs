use crate::db::DownloadSourceKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineRoute {
    RustHttp,
    M3u8Dl,
    YtDlp,
    Torrent,
}

const PLATFORM_HOSTS: &[&str] = &[
    "youtube.com",
    "youtu.be",
    "facebook.com",
    "fb.watch",
    "tiktok.com",
    "instagram.com",
    "x.com",
    "twitter.com",
    "vimeo.com",
    "dailymotion.com",
    "twitch.tv",
    "reddit.com",
    "v.redd.it",
    "bilibili.com",
];

fn host_matches_domain(host: &str, domain: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    h == domain || h.ends_with(&format!(".{domain}"))
}

pub fn classify_download_route(
    url: &str,
    hint: Option<DownloadSourceKind>,
) -> (EngineRoute, DownloadSourceKind) {
    match hint {
        Some(DownloadSourceKind::Hls) => return (EngineRoute::M3u8Dl, DownloadSourceKind::Hls),
        Some(DownloadSourceKind::Dash) => return (EngineRoute::M3u8Dl, DownloadSourceKind::Dash),
        Some(DownloadSourceKind::Platform) => {
            return (EngineRoute::YtDlp, DownloadSourceKind::Platform);
        }
        Some(DownloadSourceKind::Torrent) => {
            return (EngineRoute::Torrent, DownloadSourceKind::Torrent);
        }
        Some(DownloadSourceKind::Direct) | None => {}
    }

    if url.trim().to_ascii_lowercase().starts_with("magnet:?") {
        return (EngineRoute::Torrent, DownloadSourceKind::Torrent);
    }

    if let Ok(parsed) = reqwest::Url::parse(url) {
        let lower_path = parsed.path().to_ascii_lowercase();
        if lower_path.ends_with(".torrent") {
            return (EngineRoute::Torrent, DownloadSourceKind::Torrent);
        }
        if lower_path.ends_with(".m3u8") || lower_path.contains(".m3u8/") {
            return (EngineRoute::M3u8Dl, DownloadSourceKind::Hls);
        }
        if lower_path.ends_with(".mpd") || lower_path.contains(".mpd/") {
            return (EngineRoute::M3u8Dl, DownloadSourceKind::Dash);
        }
        if let Some(host) = parsed.host_str() {
            if PLATFORM_HOSTS
                .iter()
                .any(|domain| host_matches_domain(host, domain))
            {
                return (EngineRoute::YtDlp, DownloadSourceKind::Platform);
            }
        }
    }

    (EngineRoute::RustHttp, DownloadSourceKind::Direct)
}
