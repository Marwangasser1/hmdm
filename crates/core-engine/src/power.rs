use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::BOOLEAN;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PostAction {
    #[default]
    None,
    OpenFile,
    OpenFolder,
    Lock,
    Sleep,
    Hibernate,
    Shutdown,
}

impl PostAction {
    pub fn from_str_opt(raw: Option<&str>) -> Self {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("open_file") => Self::OpenFile,
            Some("open_folder") => Self::OpenFolder,
            Some("lock") => Self::Lock,
            Some("sleep") => Self::Sleep,
            Some("hibernate") => Self::Hibernate,
            Some("shutdown") => Self::Shutdown,
            _ => Self::None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::OpenFile => "open_file",
            Self::OpenFolder => "open_folder",
            Self::Lock => "lock",
            Self::Sleep => "sleep",
            Self::Hibernate => "hibernate",
            Self::Shutdown => "shutdown",
        }
    }
}

/// Executes a Windows system power action (`Lock`, `Sleep`, `Hibernate`, `Shutdown`).
/// Non-system actions (`None`, `OpenFile`, `OpenFolder`) are no-ops here and return `Ok(())`.
pub fn execute_system_power_action(
    action: PostAction,
    shutdown_delay_secs: u32,
) -> Result<(), String> {
    match action {
        PostAction::None | PostAction::OpenFile | PostAction::OpenFolder => Ok(()),
        PostAction::Lock => {
            // SAFETY: Win32 LockWorkStation takes no pointers and locks the interactive session.
            unsafe { LockWorkStation() }.map_err(|e| format!("LockWorkStation failed: {e}"))
        }
        PostAction::Sleep => {
            // SAFETY: SetSuspendState(0, 0, 0) requests a clean system sleep transition.
            let ok = unsafe { SetSuspendState(BOOLEAN(0), BOOLEAN(0), BOOLEAN(0)) };
            if ok.0 != 0 {
                Ok(())
            } else {
                Err("SetSuspendState(sleep) returned false".to_string())
            }
        }
        PostAction::Hibernate => {
            // SAFETY: SetSuspendState(1, 0, 0) requests a clean system hibernate transition.
            let ok = unsafe { SetSuspendState(BOOLEAN(1), BOOLEAN(0), BOOLEAN(0)) };
            if ok.0 != 0 {
                Ok(())
            } else {
                Err("SetSuspendState(hibernate) returned false".to_string())
            }
        }
        PostAction::Shutdown => {
            let delay = shutdown_delay_secs.to_string();
            let status = Command::new("shutdown.exe")
                .creation_flags(CREATE_NO_WINDOW.0)
                .args(["/s", "/t", &delay, "/c", "HMDM downloads finished"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|e| format!("failed to launch shutdown.exe: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("shutdown.exe exited with status {status}"))
            }
        }
    }
}

/// Aborts a pending Windows shutdown scheduled by [`execute_system_power_action`].
pub fn abort_scheduled_shutdown() -> Result<(), String> {
    let status = Command::new("shutdown.exe")
        .creation_flags(CREATE_NO_WINDOW.0)
        .args(["/a"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("failed to launch shutdown.exe /a: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("shutdown.exe /a exited with status {status}"))
    }
}
