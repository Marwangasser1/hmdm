use std::io;
use std::path::{Path, PathBuf};

use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, STILL_ACTIVE};
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::JobObjects::IsProcessInJob;
use windows::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, GetProcessId, TerminateProcess, CREATE_BREAKAWAY_FROM_JOB,
    CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION,
    STARTUPINFOW,
};
use windows::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SEE_MASK_NO_CONSOLE, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Debug)]
pub struct SpawnedChild {
    pub pid: u32,
    pub escaped_job: bool,
    handle: HANDLE,
}

impl SpawnedChild {
    pub fn is_alive(&self) -> bool {
        if self.handle.is_invalid() {
            return false;
        }
        let mut code = 0u32;
        // SAFETY: self.handle is an owned valid process handle until Drop.
        unsafe {
            GetExitCodeProcess(self.handle, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32
        }
    }

    pub fn terminate(self) {
        if !self.handle.is_invalid() {
            // SAFETY: handle is an owned process handle.
            unsafe {
                let _ = TerminateProcess(self.handle, 0);
            }
        }
    }
}

impl Drop for SpawnedChild {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            // SAFETY: handle is owned by SpawnedChild and closed once on Drop.
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

pub fn resolve_app_exe(current_nmh_exe: &Path) -> PathBuf {
    #[cfg(debug_assertions)]
    if let Some(override_path) = std::env::var_os("HMDM_APP_EXE") {
        if !override_path.is_empty() {
            return PathBuf::from(override_path);
        }
    }
    current_nmh_exe
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("hmdm.exe")
}

fn quote_win_arg(arg: &str) -> String {
    if arg.is_empty() || arg.contains([' ', '\t', '"']) {
        let escaped = arg.replace('"', "\\\"");
        format!("\"{escaped}\"")
    } else {
        arg.to_string()
    }
}

fn build_command_line(exe: &Path, args: &[&str]) -> String {
    let mut parts = vec![format!("\"{}\"", exe.display())];
    for a in args {
        parts.push(quote_win_arg(a));
    }
    parts.join(" ")
}

fn process_escaped_job(handle: HANDLE) -> bool {
    let mut in_job = BOOL(0);
    // SAFETY: handle is valid; IsProcessInJob queries current job membership.
    let ok = unsafe { IsProcessInJob(handle, None, &mut in_job).is_ok() };
    ok && !in_job.as_bool()
}

fn try_create_process(
    exe: &Path,
    args: &[&str],
    flags: PROCESS_CREATION_FLAGS,
) -> io::Result<SpawnedChild> {
    let cmd_line = build_command_line(exe, args);
    let mut cmd_utf16: Vec<u16> = cmd_line.encode_utf16().chain(std::iter::once(0)).collect();
    let app_wide = HSTRING::from(exe.as_os_str());
    let si = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();

    // SAFETY: buffers are null-terminated UTF-16 and handles are closed/owned cleanly.
    unsafe {
        CreateProcessW(
            &app_wide,
            PWSTR(cmd_utf16.as_mut_ptr()),
            None,
            None,
            false,
            flags,
            None,
            None,
            &si,
            &mut pi,
        )
        .map_err(|e| io::Error::from_raw_os_error(e.code().0))?;

        let _ = CloseHandle(pi.hThread);
    }

    let escaped_job = process_escaped_job(pi.hProcess);
    Ok(SpawnedChild {
        pid: pi.dwProcessId,
        escaped_job,
        handle: pi.hProcess,
    })
}

fn try_shell_execute(exe: &Path, args: &[&str]) -> io::Result<SpawnedChild> {
    let joined_args = args
        .iter()
        .map(|a| quote_win_arg(a))
        .collect::<Vec<_>>()
        .join(" ");
    let verb = HSTRING::from("open");
    let file = HSTRING::from(exe.as_os_str());
    let params = HSTRING::from(joined_args);

    // SAFETY: Initializes COM for ShellExecuteExW and cleans up COM on exit.
    unsafe {
        let com_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NO_CONSOLE,
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: if params.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(params.as_ptr())
            },
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };

        let res = ShellExecuteExW(&mut sei);
        if com_hr.is_ok() {
            CoUninitialize();
        }
        res.map_err(|e| io::Error::from_raw_os_error(e.code().0))?;

        let pid = if sei.hProcess.is_invalid() {
            0
        } else {
            GetProcessId(sei.hProcess)
        };
        let escaped_job = !sei.hProcess.is_invalid() && process_escaped_job(sei.hProcess);
        Ok(SpawnedChild {
            pid,
            escaped_job,
            handle: sei.hProcess,
        })
    }
}

pub fn spawn_detached_breakaway(exe: &Path, args: &[&str]) -> io::Result<SpawnedChild> {
    let breakaway_flags = CREATE_BREAKAWAY_FROM_JOB | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW;
    if let Ok(child) = try_create_process(exe, args, breakaway_flags) {
        return Ok(child);
    }
    if let Ok(child) = try_shell_execute(exe, args) {
        return Ok(child);
    }
    try_create_process(exe, args, CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_app_exe_uses_sibling_hmdm_exe() {
        let nmh = Path::new(r"C:\Users\Test\AppData\Local\Programs\HMDM\hmdm-nmh.exe");
        std::env::remove_var("HMDM_APP_EXE");
        assert_eq!(
            resolve_app_exe(nmh),
            PathBuf::from(r"C:\Users\Test\AppData\Local\Programs\HMDM\hmdm.exe")
        );
    }

    #[test]
    fn spawn_detached_breakaway_starts_live_process_and_breaks_job_when_allowed() {
        let ping = Path::new(r"C:\Windows\System32\PING.EXE");
        let child = spawn_detached_breakaway(ping, &["-n", "15", "127.0.0.1"])
            .expect("spawn_detached_breakaway must succeed");
        assert!(child.pid > 0);
        assert!(child.is_alive(), "spawned process must be alive");
        child.terminate();
    }
}
