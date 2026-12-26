use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use librqbit::api::TorrentIdOrHash;
use librqbit::dht::Id20;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ByteBufOwned, ConnectionOptions,
    DhtSessionConfig, ManagedTorrent, Session, SessionOptions, ValidatedTorrentMetaV1Info,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{mpsc, watch, Mutex as AsyncMutex};

use crate::proxy::redact_proxy_secrets;
use crate::sanitize::sanitize_filename;
use crate::security::{validate_magnet_uri, SecurityError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TorrentSource {
    Magnet(String),
    FilePath(PathBuf),
    FileBytes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TorrentFileItem {
    pub index: usize,
    pub path: String,
    pub length: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TorrentProbeInfo {
    pub name: String,
    pub info_hash: String,
    pub total_bytes: u64,
    pub files: Vec<TorrentFileItem>,
    #[serde(default)]
    pub output_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TorrentProgressEvent {
    pub download_id: i64,
    pub info_hash: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub download_speed_bps: f64,
    pub upload_speed_bps: f64,
    pub peers_live: usize,
    pub finished: bool,
    pub stopped_seeding: bool,
}

#[derive(Debug, Error)]
pub enum TorrentError {
    #[error("Invalid torrent source: {0}")]
    InvalidSource(String),
    #[error("Security validation failed: {0}")]
    Security(#[from] SecurityError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("BitTorrent session initialization failed: {0}")]
    SessionInit(String),
    #[error("BitTorrent engine error: {0}")]
    Engine(String),
    #[error("Active torrent not found for download id {0}")]
    NotFound(i64),
    #[error("Torrent download paused")]
    Paused,
}

/// Filters `selected_indices` against the valid file indices in `files`,
/// deduplicating while preserving caller order. Returns all indices when `selected_indices` is `None`.
pub fn filter_selected_files(
    files: &[TorrentFileItem],
    selected_indices: Option<&[usize]>,
) -> Vec<usize> {
    let valid: HashSet<usize> = files.iter().map(|f| f.index).collect();
    match selected_indices {
        None => files.iter().map(|f| f.index).collect(),
        Some(requested) => {
            let mut seen = HashSet::new();
            let mut out = Vec::new();
            for &idx in requested {
                if valid.contains(&idx) && seen.insert(idx) {
                    out.push(idx);
                }
            }
            out
        }
    }
}

/// Returns `true` when the torrent reached 100% completion and auto-stop seeding is enabled.
pub fn should_stop_seeding(finished: bool, stop_seeding_at_100: bool) -> bool {
    finished && stop_seeding_at_100
}

fn probe_info_from_validated(
    info_hash: Id20,
    info: &ValidatedTorrentMetaV1Info<ByteBufOwned>,
) -> TorrentProbeInfo {
    let hash_hex = info_hash.as_string().to_ascii_lowercase();
    let files: Vec<TorrentFileItem> = info
        .iter_file_details()
        .enumerate()
        .map(|(index, fd)| TorrentFileItem {
            index,
            path: fd.filename.to_vec().join("/"),
            length: fd.len,
        })
        .collect();
    let total_bytes = info.lengths().total_length();
    let name = info
        .name()
        .map(|n| n.into_owned())
        .or_else(|| files.first().map(|f| f.path.clone()))
        .unwrap_or_else(|| hash_hex.clone());

    TorrentProbeInfo {
        name,
        info_hash: hash_hex,
        total_bytes,
        files,
        output_dir: None,
    }
}

pub fn derive_torrent_subfolder(source: &TorrentSource) -> String {
    let raw_label = match source {
        TorrentSource::Magnet(uri) => {
            let query = uri.split_once('?').map(|(_, q)| q).unwrap_or(uri.as_str());
            let dn = query.split('&').find_map(|pair| {
                let (k, v) = pair.split_once('=')?;
                if k.eq_ignore_ascii_case("dn") {
                    Some(
                        percent_encoding::percent_decode_str(v)
                            .decode_utf8_lossy()
                            .replace('+', " "),
                    )
                } else {
                    None
                }
            });
            dn.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
                let hash_part = query
                    .split('&')
                    .find_map(|pair| {
                        let (k, v) = pair.split_once('=')?;
                        if k.eq_ignore_ascii_case("xt") {
                            let dec = percent_encoding::percent_decode_str(v).decode_utf8_lossy();
                            dec.split(':').next_back().map(ToString::to_string)
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| "magnet".to_string());
                let short: String = hash_part.chars().take(12).collect();
                format!("torrent-{short}")
            })
        }
        TorrentSource::FilePath(path) => path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("torrent")
            .to_string(),
        TorrentSource::FileBytes(bytes) => {
            let digest = crate::tools::sha256_hex(bytes);
            format!("torrent-{}", &digest[..12])
        }
    };
    let clean = sanitize_filename(raw_label.trim());
    let clean = clean.trim_matches(['.', ' ']).to_string();
    if clean.is_empty() {
        "torrent".to_string()
    } else {
        clean
    }
}

async fn prepare_add_torrent(source: TorrentSource) -> Result<AddTorrent<'static>, TorrentError> {
    match source {
        TorrentSource::Magnet(uri) => {
            let validated = validate_magnet_uri(&uri)?;
            Ok(AddTorrent::from_url(validated))
        }
        TorrentSource::FilePath(path) => {
            let bytes = tokio::fs::read(&path).await?;
            if bytes.is_empty() {
                return Err(TorrentError::InvalidSource(format!(
                    "empty torrent file: {}",
                    path.display()
                )));
            }
            Ok(AddTorrent::from_bytes(bytes))
        }
        TorrentSource::FileBytes(bytes) => {
            if bytes.is_empty() {
                return Err(TorrentError::InvalidSource(
                    "empty torrent payload".to_string(),
                ));
            }
            Ok(AddTorrent::from_bytes(bytes))
        }
    }
}

/// Builds `librqbit` `SessionOptions` with optional SOCKS5 proxy routing.
pub fn build_session_options(proxy_url: Option<String>) -> SessionOptions {
    let connect = proxy_url
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|url| ConnectionOptions {
            proxy_url: Some(url),
            ..Default::default()
        });
    SessionOptions {
        dht: Some(DhtSessionConfig {
            port: Some(0),
            ..Default::default()
        }),
        persistence: None,
        fastresume: true,
        connect,
        ..Default::default()
    }
}

struct SessionSlot {
    session: Option<Arc<Session>>,
    applied_proxy_url: Option<String>,
}

pub struct TorrentManager {
    default_output_dir: PathBuf,
    desired_proxy_url: Mutex<Option<String>>,
    session: AsyncMutex<SessionSlot>,
    active: Mutex<HashMap<i64, Arc<ManagedTorrent>>>,
}

impl TorrentManager {
    pub fn new(default_output_dir: PathBuf) -> Self {
        Self::new_with_proxy(default_output_dir, None)
    }

    pub fn new_with_proxy(default_output_dir: PathBuf, proxy_url: Option<String>) -> Self {
        let clean = proxy_url
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Self {
            default_output_dir,
            desired_proxy_url: Mutex::new(clean),
            session: AsyncMutex::new(SessionSlot {
                session: None,
                applied_proxy_url: None,
            }),
            active: Mutex::new(HashMap::new()),
        }
    }

    /// Updates the desired SOCKS5 proxy URL for BitTorrent sessions.
    ///
    /// If no active torrents are running, the next session operation lazily re-initializes
    /// the underlying `librqbit` session with the updated proxy configuration.
    pub fn set_proxy_url(&self, proxy_url: Option<String>) {
        let clean = proxy_url
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let mut guard = self
            .desired_proxy_url
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = clean;
    }

    pub fn proxy_url(&self) -> Option<String> {
        self.desired_proxy_url
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    async fn get_or_init_session(&self) -> Result<Arc<Session>, TorrentError> {
        let mut slot = self.session.lock().await;
        let desired = self.proxy_url();

        if let Some(existing) = slot.session.as_ref() {
            if slot.applied_proxy_url == desired {
                return Ok(Arc::clone(existing));
            }
            let has_active = {
                let guard = self
                    .active
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                !guard.is_empty()
            };
            if has_active {
                // Keep existing session alive while torrents are active to avoid breaking handles.
                return Ok(Arc::clone(existing));
            }
            slot.session = None;
        }

        tokio::fs::create_dir_all(&self.default_output_dir).await?;
        let opts = build_session_options(desired.clone());
        let session = Session::new_with_opts(self.default_output_dir.clone(), opts)
            .await
            .map_err(|e| {
                TorrentError::SessionInit(redact_proxy_secrets(&format!("{e:#}"), None))
            })?;
        slot.applied_proxy_url = desired;
        slot.session = Some(Arc::clone(&session));
        Ok(session)
    }

    pub async fn probe_torrent(
        &self,
        source: TorrentSource,
    ) -> Result<TorrentProbeInfo, TorrentError> {
        let add_torrent = prepare_add_torrent(source).await?;
        let session = self.get_or_init_session().await?;
        let resp = session
            .add_torrent(
                add_torrent,
                Some(AddTorrentOptions {
                    list_only: true,
                    ..Default::default()
                }),
            )
            .await
            .map_err(|e| TorrentError::Engine(redact_proxy_secrets(&format!("{e:#}"), None)))?;

        match resp {
            AddTorrentResponse::ListOnly(list) => {
                Ok(probe_info_from_validated(list.info_hash, &list.info))
            }
            AddTorrentResponse::Added(_, handle)
            | AddTorrentResponse::AlreadyManaged(_, handle) => {
                let hash = handle.info_hash();
                handle
                    .with_metadata(|m| probe_info_from_validated(hash, &m.info))
                    .map_err(|e| {
                        TorrentError::Engine(redact_proxy_secrets(&format!("{e:#}"), None))
                    })
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_torrent(
        &self,
        download_id: i64,
        source: TorrentSource,
        save_dir: PathBuf,
        selected_indices: Option<Vec<usize>>,
        stop_seeding_at_100: bool,
        progress_tx: mpsc::UnboundedSender<TorrentProgressEvent>,
        mut cancel_rx: watch::Receiver<bool>,
    ) -> Result<TorrentProbeInfo, TorrentError> {
        if let Some(ref indices) = selected_indices {
            if indices.is_empty() {
                return Err(TorrentError::InvalidSource(
                    "no torrent files selected".to_string(),
                ));
            }
        }
        let subfolder_name = derive_torrent_subfolder(&source);
        let add_torrent = prepare_add_torrent(source).await?;
        if *cancel_rx.borrow() {
            return Err(TorrentError::Paused);
        }

        tokio::fs::create_dir_all(&save_dir).await?;
        let isolated_dir = save_dir.join(subfolder_name);
        let already_exists = isolated_dir.exists();
        tokio::fs::create_dir_all(&isolated_dir).await?;
        let session = self.get_or_init_session().await?;

        // C2: Isolate every torrent inside its own dedicated subfolder and avoid clobbering
        // pre-existing unrelated user files when the folder is newly created.
        let opts = AddTorrentOptions {
            output_folder: Some(isolated_dir.to_string_lossy().into_owned()),
            only_files: selected_indices,
            overwrite: already_exists,
            paused: false,
            ..Default::default()
        };

        let resp = session
            .add_torrent(add_torrent, Some(opts))
            .await
            .map_err(|e| TorrentError::Engine(redact_proxy_secrets(&format!("{e:#}"), None)))?;

        let handle = match resp {
            AddTorrentResponse::Added(_, h) => h,
            AddTorrentResponse::AlreadyManaged(_, h) => {
                if h.is_paused() {
                    let _ = session.unpause(&h).await;
                }
                h
            }
            AddTorrentResponse::ListOnly(_) => {
                return Err(TorrentError::Engine(
                    "unexpected list_only response when starting torrent".to_string(),
                ));
            }
        };

        {
            let mut guard = self
                .active
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.insert(download_id, handle.clone());
        }

        let info_hash = handle.info_hash().as_string().to_ascii_lowercase();
        let mut probe_info = handle
            .with_metadata(|meta| probe_info_from_validated(handle.info_hash(), &meta.info))
            .unwrap_or_else(|_| TorrentProbeInfo {
                name: handle.name().unwrap_or_else(|| info_hash.clone()),
                info_hash: info_hash.clone(),
                total_bytes: handle.stats().total_bytes,
                files: Vec::new(),
                output_dir: None,
            });
        probe_info.output_dir = Some(isolated_dir);

        let mut ticker = tokio::time::interval(Duration::from_millis(500));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut cancel_open = true;

        loop {
            tokio::select! {
                changed = cancel_rx.changed(), if cancel_open => {
                    match changed {
                        Ok(()) => {
                            if *cancel_rx.borrow() {
                                let _ = session.pause(&handle).await;
                                return Err(TorrentError::Paused);
                            }
                        }
                        Err(_) => {
                            cancel_open = false;
                        }
                    }
                }
                _ = ticker.tick() => {
                    if *cancel_rx.borrow() {
                        let _ = session.pause(&handle).await;
                        return Err(TorrentError::Paused);
                    }

                    let stats = handle.stats();
                    if let Some(err_msg) = stats.error {
                        return Err(TorrentError::Engine(err_msg));
                    }

                    let (download_speed_bps, upload_speed_bps, peers_live) = match &stats.live {
                        Some(live) => (
                            live.download_speed.mbps * 1024.0 * 1024.0,
                            live.upload_speed.mbps * 1024.0 * 1024.0,
                            live.snapshot.peer_stats.live as usize,
                        ),
                        None => (0.0, 0.0, 0),
                    };

                    if should_stop_seeding(stats.finished, stop_seeding_at_100) {
                        let _ = session.pause(&handle).await;
                        let _ = progress_tx.send(TorrentProgressEvent {
                            download_id,
                            info_hash: info_hash.clone(),
                            downloaded_bytes: stats.progress_bytes,
                            total_bytes: stats.total_bytes,
                            download_speed_bps: 0.0,
                            upload_speed_bps: 0.0,
                            peers_live: 0,
                            finished: true,
                            stopped_seeding: true,
                        });
                        return Ok(probe_info);
                    }

                    let _ = progress_tx.send(TorrentProgressEvent {
                        download_id,
                        info_hash: info_hash.clone(),
                        downloaded_bytes: stats.progress_bytes,
                        total_bytes: stats.total_bytes,
                        download_speed_bps,
                        upload_speed_bps,
                        peers_live,
                        finished: stats.finished,
                        stopped_seeding: false,
                    });

                    if stats.finished {
                        return Ok(probe_info);
                    }
                }
            }
        }
    }

    pub async fn pause_download(&self, download_id: i64) -> Result<(), TorrentError> {
        let handle = {
            let guard = self
                .active
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard
                .get(&download_id)
                .cloned()
                .ok_or(TorrentError::NotFound(download_id))?
        };
        let session = {
            let slot = self.session.lock().await;
            slot.session
                .as_ref()
                .cloned()
                .ok_or(TorrentError::NotFound(download_id))?
        };
        if handle.is_paused() {
            return Ok(());
        }
        session
            .pause(&handle)
            .await
            .map_err(|e| TorrentError::Engine(redact_proxy_secrets(&format!("{e:#}"), None)))
    }

    pub async fn delete_download(
        &self,
        download_id: i64,
        delete_files: bool,
    ) -> Result<(), TorrentError> {
        let handle = {
            let mut guard = self
                .active
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard
                .remove(&download_id)
                .ok_or(TorrentError::NotFound(download_id))?
        };
        let session = {
            let slot = self.session.lock().await;
            slot.session
                .as_ref()
                .cloned()
                .ok_or(TorrentError::NotFound(download_id))?
        };
        session
            .delete(TorrentIdOrHash::Id(handle.id()), delete_files)
            .await
            .map_err(|e| TorrentError::Engine(redact_proxy_secrets(&format!("{e:#}"), None)))
    }
}
