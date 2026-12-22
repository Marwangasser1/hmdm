use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};

use thiserror::Error;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED, HANDLE, WIN32_ERROR,
};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetVolumeInformationW, GetVolumePathNameW,
};
use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
use windows::Win32::System::IO::DeviceIoControl;

use crate::db::DownloadSourceKind;

pub const FAT32_MAX_FILE_BYTES: u64 = 4_294_967_295;
pub const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;

#[derive(Debug, Error)]
pub enum PreflightError {
    #[error(
        "Insufficient free disk space at {path}: need {required_bytes} bytes, only {available_bytes} bytes free"
    )]
    InsufficientDiskSpace {
        available_bytes: u64,
        required_bytes: u64,
        path: PathBuf,
    },
    #[error("File size ({size_bytes} bytes) exceeds 4 GB FAT32 volume limit at {path}")]
    Fat32FileTooLarge { size_bytes: u64, path: PathBuf },
    #[error("Windows preflight check failed: {0}")]
    WindowsApi(String),
}

pub fn required_space_bytes(expected_bytes: u64, kind: DownloadSourceKind) -> u64 {
    match kind {
        DownloadSourceKind::Direct | DownloadSourceKind::Torrent => {
            expected_bytes.saturating_mul(105).div_ceil(100)
        }
        DownloadSourceKind::Hls | DownloadSourceKind::Dash | DownloadSourceKind::Platform => {
            expected_bytes.saturating_mul(2)
        }
    }
}

/// Marks `file` as an NTFS sparse file (`FSCTL_SET_SPARSE`) so positional writes to high offsets
/// do not stall while Windows zero-fills gigabytes of intermediate disk space.
///
/// Returns `Ok(true)` when the volume accepted the sparse flag, `Ok(false)` gracefully on
/// filesystems that do not support sparse files (e.g., FAT32 / exFAT returning
/// `ERROR_INVALID_FUNCTION` or `ERROR_NOT_SUPPORTED`), or `Err` for other OS failures.
pub fn enable_ntfs_sparse(file: &std::fs::File) -> std::io::Result<bool> {
    let handle = HANDLE(file.as_raw_handle());
    let mut bytes_returned = 0u32;
    // SAFETY: `handle` is a live Win32 file handle borrowed from `file`, and `bytes_returned`
    // is a valid mutable u32. `FSCTL_SET_SPARSE` requires no input/output buffers.
    let res = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_SET_SPARSE,
            None,
            0,
            None,
            0,
            Some(&mut bytes_returned),
            None,
        )
    };
    match res {
        Ok(()) => Ok(true),
        Err(err) => {
            if matches!(
                WIN32_ERROR::from_error(&err),
                Some(ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED)
            ) {
                return Ok(false);
            }
            Err(std::io::Error::from_raw_os_error(err.code().0))
        }
    }
}

fn to_wide_null(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn resolve_existing_ancestor(path: &Path) -> PathBuf {
    let mut cur = path.to_path_buf();
    loop {
        if cur.exists() {
            return cur;
        }
        if !cur.pop() {
            return path.to_path_buf();
        }
    }
}

pub fn free_disk_space_bytes(target_dir: &Path) -> Result<u64, PreflightError> {
    let existing = resolve_existing_ancestor(target_dir);
    let wide = to_wide_null(&existing);
    let mut free_available = 0u64;
    // SAFETY: wide points to a valid null-terminated UTF-16 path and free_available is an initialized u64.
    unsafe {
        GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free_available), None, None).map_err(
            |e| {
                PreflightError::WindowsApi(format!(
                    "GetDiskFreeSpaceExW failed for {}: {e}",
                    existing.display()
                ))
            },
        )?;
    }
    Ok(free_available)
}

pub fn volume_filesystem_name(target_dir: &Path) -> Result<String, PreflightError> {
    let existing = resolve_existing_ancestor(target_dir);
    let wide = to_wide_null(&existing);
    let mut volume_root = vec![0u16; 261];
    // SAFETY: wide is valid null-terminated UTF-16 and volume_root is a writable 261-element UTF-16 buffer.
    unsafe {
        GetVolumePathNameW(PCWSTR(wide.as_ptr()), &mut volume_root).map_err(|e| {
            PreflightError::WindowsApi(format!(
                "GetVolumePathNameW failed for {}: {e}",
                existing.display()
            ))
        })?;
    }

    let mut fs_name_buf = [0u16; 64];
    // SAFETY: volume_root is null-terminated by GetVolumePathNameW and fs_name_buf is writable.
    unsafe {
        GetVolumeInformationW(
            PCWSTR(volume_root.as_ptr()),
            None,
            None,
            None,
            None,
            Some(&mut fs_name_buf),
        )
        .map_err(|e| {
            PreflightError::WindowsApi(format!(
                "GetVolumeInformationW failed for {}: {e}",
                existing.display()
            ))
        })?;
    }

    let end = fs_name_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(fs_name_buf.len());
    Ok(String::from_utf16_lossy(&fs_name_buf[..end]))
}

pub fn check_fat32_limit(
    fs_name: &str,
    expected_bytes: u64,
    path: &Path,
) -> Result<(), PreflightError> {
    if fs_name.eq_ignore_ascii_case("FAT32") && expected_bytes > FAT32_MAX_FILE_BYTES {
        return Err(PreflightError::Fat32FileTooLarge {
            size_bytes: expected_bytes,
            path: path.to_path_buf(),
        });
    }
    Ok(())
}

pub fn check_disk_preflight(
    target_dir: &Path,
    expected_bytes: Option<u64>,
    kind: DownloadSourceKind,
) -> Result<(), PreflightError> {
    let available_bytes = free_disk_space_bytes(target_dir)?;
    let Some(expected) = expected_bytes else {
        return Ok(());
    };

    if matches!(kind, DownloadSourceKind::Direct) || expected > FAT32_MAX_FILE_BYTES {
        let fs_name = volume_filesystem_name(target_dir)?;
        check_fat32_limit(&fs_name, expected, target_dir)?;
    }

    let required_bytes = required_space_bytes(expected, kind);
    if available_bytes < required_bytes {
        return Err(PreflightError::InsufficientDiskSpace {
            available_bytes,
            required_bytes,
            path: target_dir.to_path_buf(),
        });
    }
    Ok(())
}

struct SleepCommand {
    inhibit: bool,
    ack: mpsc::SyncSender<Result<(), String>>,
}

struct SleepStateInner {
    ref_count: usize,
    worker_tx: mpsc::Sender<SleepCommand>,
}

/// Manages refcounted `SetThreadExecutionState` calls from a single dedicated OS thread
/// because Win32 `SetThreadExecutionState` tracks state per calling thread.
#[derive(Clone)]
pub struct SleepCoordinator {
    state: Arc<Mutex<SleepStateInner>>,
    active_count: Arc<AtomicUsize>,
}

impl SleepCoordinator {
    pub fn new() -> Result<Self, PreflightError> {
        let (tx, rx) = mpsc::channel::<SleepCommand>();
        std::thread::Builder::new()
            .name("hmdm-sleep-inhibitor".to_string())
            .spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    let flags = if cmd.inhibit {
                        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
                    } else {
                        ES_CONTINUOUS
                    };
                    // SAFETY: SetThreadExecutionState is safe on this dedicated owned OS thread.
                    let prev = unsafe { SetThreadExecutionState(flags) };
                    let res = if prev.0 == 0 {
                        Err("SetThreadExecutionState returned NULL".to_string())
                    } else {
                        Ok(())
                    };
                    let _ = cmd.ack.send(res);
                }
            })
            .map_err(|e| PreflightError::WindowsApi(format!("sleep thread spawn failed: {e}")))?;

        Ok(Self {
            state: Arc::new(Mutex::new(SleepStateInner {
                ref_count: 0,
                worker_tx: tx,
            })),
            active_count: Arc::new(AtomicUsize::new(0)),
        })
    }

    pub fn active_count(&self) -> usize {
        self.active_count.load(Ordering::SeqCst)
    }

    pub fn acquire(&self) -> Result<SleepInhibitorGuard, PreflightError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| PreflightError::WindowsApi("sleep coordinator mutex poisoned".into()))?;
        if guard.ref_count == 0 {
            let (ack_tx, ack_rx) = mpsc::sync_channel(1);
            guard
                .worker_tx
                .send(SleepCommand {
                    inhibit: true,
                    ack: ack_tx,
                })
                .map_err(|e| PreflightError::WindowsApi(format!("sleep worker gone: {e}")))?;
            ack_rx
                .recv()
                .map_err(|e| PreflightError::WindowsApi(format!("sleep ack failed: {e}")))?
                .map_err(PreflightError::WindowsApi)?;
        }
        guard.ref_count += 1;
        self.active_count.store(guard.ref_count, Ordering::SeqCst);
        Ok(SleepInhibitorGuard {
            coordinator: self.clone(),
        })
    }

    fn release(&self) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        if guard.ref_count == 0 {
            return;
        }
        guard.ref_count -= 1;
        self.active_count.store(guard.ref_count, Ordering::SeqCst);
        if guard.ref_count == 0 {
            let (ack_tx, ack_rx) = mpsc::sync_channel(1);
            if guard
                .worker_tx
                .send(SleepCommand {
                    inhibit: false,
                    ack: ack_tx,
                })
                .is_ok()
            {
                let _ = ack_rx.recv();
            }
        }
    }
}

fn global_sleep_coordinator() -> Result<&'static SleepCoordinator, PreflightError> {
    static GLOBAL: OnceLock<SleepCoordinator> = OnceLock::new();
    if let Some(c) = GLOBAL.get() {
        return Ok(c);
    }
    let created = SleepCoordinator::new()?;
    Ok(GLOBAL.get_or_init(|| created))
}

pub fn active_sleep_inhibitor_count() -> usize {
    global_sleep_coordinator()
        .map(SleepCoordinator::active_count)
        .unwrap_or(0)
}

pub struct SleepInhibitorGuard {
    coordinator: SleepCoordinator,
}

impl SleepInhibitorGuard {
    pub fn acquire() -> Result<Self, PreflightError> {
        global_sleep_coordinator()?.acquire()
    }
}

impl Drop for SleepInhibitorGuard {
    fn drop(&mut self) {
        self.coordinator.release();
    }
}

/// Clears the NTFS sparse file flag (`FILE_SET_SPARSE_BUFFER { SetSparse: 0 }`) after completion
/// so completed downloads stop carrying sparse metadata overhead on Windows.
pub fn disable_ntfs_sparse(file: &std::fs::File) -> std::io::Result<bool> {
    let handle = HANDLE(file.as_raw_handle());
    let flag: [u8; 1] = [0u8];
    let mut bytes_returned = 0u32;
    // SAFETY: `handle` is borrowed from a live `File`; `flag` is a valid 1-byte `FILE_SET_SPARSE_BUFFER`.
    let res = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_SET_SPARSE,
            Some(flag.as_ptr().cast()),
            flag.len() as u32,
            None,
            0,
            Some(&mut bytes_returned),
            None,
        )
    };
    match res {
        Ok(()) => Ok(true),
        Err(err) => {
            if matches!(
                WIN32_ERROR::from_error(&err),
                Some(ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED | ERROR_INVALID_PARAMETER)
            ) {
                return Ok(false);
            }
            Err(std::io::Error::from_raw_os_error(err.code().0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn enable_and_disable_ntfs_sparse_graceful() {
        let mut f = NamedTempFile::new().expect("temp file");
        f.write_all(b"hello sparse").expect("write");
        f.flush().expect("flush");
        let enabled = enable_ntfs_sparse(f.as_file()).expect("enable sparse");
        let disabled = disable_ntfs_sparse(f.as_file()).expect("disable sparse");
        // On NTFS both should succeed cleanly; on non-NTFS both return Ok(false).
        assert_eq!(enabled, disabled);
    }
}
