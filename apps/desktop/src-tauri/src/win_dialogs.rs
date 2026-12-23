use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use serde::Serialize;
use windows::core::{HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_FILE_NOT_FOUND};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, FOS_FILEMUSTEXIST,
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};

const DRIVE_FIXED: u32 = 3;
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_VALUE_NAME: &str = "HMDM";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DriveSpaceInfo {
    pub letter: String,
    pub root: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

fn to_wide_null(raw: &str) -> Vec<u16> {
    raw.encode_utf16().chain(std::iter::once(0)).collect()
}

fn path_to_wide_null(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn pick_folder_native(
    initial_dir: Option<&Path>,
    title: &str,
) -> Result<Option<PathBuf>, String> {
    let init_owned = initial_dir.map(Path::to_path_buf);
    let title_owned = title.to_string();

    // Run COM STA folder picker on a dedicated thread so it never clashes with Tauri/Tokio thread apartments.
    std::thread::spawn(move || -> Result<Option<PathBuf>, String> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if hr.is_err() {
                return Err(format!("CoInitializeEx failed: {hr:?}"));
            }

            let res = (|| -> Result<Option<PathBuf>, String> {
                let dialog: IFileOpenDialog =
                    CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                        .map_err(|e| format!("CoCreateInstance(FileOpenDialog) failed: {e}"))?;

                let current_opts = dialog
                    .GetOptions()
                    .map_err(|e| format!("GetOptions failed: {e}"))?;
                dialog
                    .SetOptions(current_opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
                    .map_err(|e| format!("SetOptions failed: {e}"))?;

                if !title_owned.trim().is_empty() {
                    let wide_title = to_wide_null(&title_owned);
                    let _ = dialog.SetTitle(PCWSTR(wide_title.as_ptr()));
                }

                if let Some(ref start_dir) = init_owned {
                    let existing = if start_dir.is_dir() {
                        Some(start_dir.as_path())
                    } else {
                        start_dir.parent().filter(|p| p.is_dir())
                    };
                    if let Some(valid_dir) = existing {
                        let wide_dir = path_to_wide_null(valid_dir);
                        if let Ok(folder_item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                            PCWSTR(wide_dir.as_ptr()),
                            None,
                        ) {
                            let _ = dialog.SetFolder(&folder_item);
                        }
                    }
                }

                if let Err(err) = dialog.Show(None) {
                    if err.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                        return Ok(None);
                    }
                    return Err(format!("Folder dialog failed: {err}"));
                }

                let item = dialog
                    .GetResult()
                    .map_err(|e| format!("GetResult failed: {e}"))?;
                let display_ptr: PWSTR = item
                    .GetDisplayName(SIGDN_FILESYSPATH)
                    .map_err(|e| format!("GetDisplayName failed: {e}"))?;

                let path_res = display_ptr
                    .to_string()
                    .map(PathBuf::from)
                    .map_err(|e| format!("UTF-16 conversion failed: {e}"));
                CoTaskMemFree(Some(display_ptr.0.cast()));
                path_res.map(Some)
            })();

            CoUninitialize();
            res
        }
    })
    .join()
    .map_err(|_| "Folder picker thread panicked".to_string())?
}

pub fn pick_torrent_file_native(
    initial_dir: Option<&Path>,
    title: &str,
) -> Result<Option<PathBuf>, String> {
    let init_owned = initial_dir.map(Path::to_path_buf);
    let title_owned = title.to_string();

    // Run COM STA file picker on a dedicated thread so it never clashes with Tauri/Tokio apartments.
    std::thread::spawn(move || -> Result<Option<PathBuf>, String> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if hr.is_err() {
                return Err(format!("CoInitializeEx failed: {hr:?}"));
            }

            let res = (|| -> Result<Option<PathBuf>, String> {
                let dialog: IFileOpenDialog =
                    CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                        .map_err(|e| format!("CoCreateInstance(FileOpenDialog) failed: {e}"))?;

                let current_opts = dialog
                    .GetOptions()
                    .map_err(|e| format!("GetOptions failed: {e}"))?;
                dialog
                    .SetOptions(current_opts | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)
                    .map_err(|e| format!("SetOptions failed: {e}"))?;

                let torrent_name = to_wide_null("BitTorrent Files (*.torrent)");
                let torrent_spec = to_wide_null("*.torrent");
                let all_name = to_wide_null("All Files (*.*)");
                let all_spec = to_wide_null("*.*");
                let filters = [
                    COMDLG_FILTERSPEC {
                        pszName: PCWSTR(torrent_name.as_ptr()),
                        pszSpec: PCWSTR(torrent_spec.as_ptr()),
                    },
                    COMDLG_FILTERSPEC {
                        pszName: PCWSTR(all_name.as_ptr()),
                        pszSpec: PCWSTR(all_spec.as_ptr()),
                    },
                ];
                let _ = dialog.SetFileTypes(&filters);
                let _ = dialog.SetFileTypeIndex(1);

                if !title_owned.trim().is_empty() {
                    let wide_title = to_wide_null(&title_owned);
                    let _ = dialog.SetTitle(PCWSTR(wide_title.as_ptr()));
                }

                if let Some(ref start_dir) = init_owned {
                    let existing = if start_dir.is_dir() {
                        Some(start_dir.as_path())
                    } else {
                        start_dir.parent().filter(|p| p.is_dir())
                    };
                    if let Some(valid_dir) = existing {
                        let wide_dir = path_to_wide_null(valid_dir);
                        if let Ok(folder_item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                            PCWSTR(wide_dir.as_ptr()),
                            None,
                        ) {
                            let _ = dialog.SetFolder(&folder_item);
                        }
                    }
                }

                if let Err(err) = dialog.Show(None) {
                    if err.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                        return Ok(None);
                    }
                    return Err(format!("Torrent file dialog failed: {err}"));
                }

                let item = dialog
                    .GetResult()
                    .map_err(|e| format!("GetResult failed: {e}"))?;
                let display_ptr: PWSTR = item
                    .GetDisplayName(SIGDN_FILESYSPATH)
                    .map_err(|e| format!("GetDisplayName failed: {e}"))?;

                let path_res = display_ptr
                    .to_string()
                    .map(PathBuf::from)
                    .map_err(|e| format!("UTF-16 conversion failed: {e}"));
                CoTaskMemFree(Some(display_ptr.0.cast()));
                path_res.map(Some)
            })();

            CoUninitialize();
            res
        }
    })
    .join()
    .map_err(|_| "Torrent file picker thread panicked".to_string())?
}

pub fn list_drive_spaces() -> Vec<DriveSpaceInfo> {
    let mut buf = vec![0u16; 512];
    // SAFETY: buf is a writable UTF-16 buffer for GetLogicalDriveStringsW.
    let len = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    if len == 0 || len > buf.len() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let slice = &buf[..len];
    for entry in slice.split(|&ch| ch == 0) {
        if entry.is_empty() {
            continue;
        }
        let root_str = String::from_utf16_lossy(entry);
        let wide_root = to_wide_null(&root_str);
        // SAFETY: wide_root is null-terminated UTF-16.
        let drive_type = unsafe { GetDriveTypeW(PCWSTR(wide_root.as_ptr())) };
        if drive_type != DRIVE_FIXED {
            continue;
        }

        let mut free_bytes = 0u64;
        let mut total_bytes = 0u64;
        // SAFETY: wide_root is null-terminated and output pointers are valid u64 locations.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(wide_root.as_ptr()),
                Some(&mut free_bytes),
                Some(&mut total_bytes),
                None,
            )
            .is_ok()
        };
        if ok {
            let letter = root_str
                .chars()
                .next()
                .map(|c| c.to_ascii_uppercase().to_string())
                .unwrap_or_else(|| root_str.clone());
            out.push(DriveSpaceInfo {
                letter,
                root: root_str,
                free_bytes,
                total_bytes,
            });
        }
    }
    out
}

pub fn get_autostart_enabled() -> bool {
    let subkey = to_wide_null(RUN_SUBKEY);
    let val_name = to_wide_null(AUTOSTART_VALUE_NAME);
    let mut hkey = HKEY::default();

    // SAFETY: valid registry key/value pointers and handle cleanup via RegCloseKey.
    unsafe {
        let open_err = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        );
        if open_err.is_err() {
            return false;
        }
        let mut size = 0u32;
        let q_err = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        q_err.is_ok() && size > 0
    }
}

pub fn set_autostart_enabled(enabled: bool, exe_path: &Path) -> Result<(), String> {
    let subkey = to_wide_null(RUN_SUBKEY);
    let val_name = to_wide_null(AUTOSTART_VALUE_NAME);
    let mut hkey = HKEY::default();

    // SAFETY: valid HKCU Run key handle, properly closed before returning.
    unsafe {
        let open_err = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_WRITE,
            &mut hkey,
        );
        if open_err.is_err() {
            return Err(format!("RegOpenKeyExW failed: {open_err:?}"));
        }

        let res = if enabled {
            let cmd = format!("\"{}\" --minimized", exe_path.display());
            let wide_cmd = to_wide_null(&cmd);
            let bytes = std::slice::from_raw_parts(
                wide_cmd.as_ptr().cast::<u8>(),
                wide_cmd.len() * std::mem::size_of::<u16>(),
            );
            let set_err = RegSetValueExW(hkey, PCWSTR(val_name.as_ptr()), 0, REG_SZ, Some(bytes));
            if set_err.is_err() {
                Err(format!("RegSetValueExW failed: {set_err:?}"))
            } else {
                Ok(())
            }
        } else {
            let del_err = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
            if del_err.is_ok() || del_err == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW failed: {del_err:?}"))
            }
        };

        let _ = RegCloseKey(hkey);
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_drive_spaces_finds_at_least_c_drive_with_valid_sizes() {
        let drives = list_drive_spaces();
        assert!(
            !drives.is_empty(),
            "expected at least one fixed Windows drive"
        );
        let has_c = drives.iter().any(|d| d.letter == "C");
        assert!(has_c, "expected drive C in {drives:?}");
        for d in &drives {
            assert!(d.total_bytes > 0);
            assert!(d.free_bytes <= d.total_bytes);
        }
    }
}
