use std::ffi::c_void;
use std::path::Path;
use std::process::Stdio;

use thiserror::Error;
use tokio::process::{Child, Command};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

#[derive(Debug, Error)]
pub enum JobError {
    #[error("Windows Job Object error: {0}")]
    Windows(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// RAII wrapper around a Windows Job Object configured with `KILL_ON_JOB_CLOSE`.
/// Dropping this guard terminates every assigned child process automatically.
pub struct JobObjectGuard {
    handle_raw: isize,
}

// SAFETY: Win32 Job Object HANDLEs are process-wide kernel handles safe to transfer or drop on any thread.
unsafe impl Send for JobObjectGuard {}
// SAFETY: Methods only pass the immutable kernel HANDLE to thread-safe Win32 Job APIs.
unsafe impl Sync for JobObjectGuard {}

impl JobObjectGuard {
    pub fn new_kill_on_close() -> Result<Self, JobError> {
        // SAFETY: CreateJobObjectW and SetInformationJobObject operate on valid stack structs and owned handle.
        unsafe {
            let handle = CreateJobObjectW(None, None)
                .map_err(|e| JobError::Windows(format!("CreateJobObjectW failed: {e}")))?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if let Err(err) = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) {
                let _ = CloseHandle(handle);
                return Err(JobError::Windows(format!(
                    "SetInformationJobObject failed: {err}"
                )));
            }
            Ok(Self {
                handle_raw: handle.0 as isize,
            })
        }
    }

    pub fn assign_raw_handle(&self, process_handle: *mut c_void) -> Result<(), JobError> {
        if process_handle.is_null() {
            return Err(JobError::Windows("null process handle".to_string()));
        }
        // SAFETY: Both job handle and process handle are valid live kernel handles.
        unsafe {
            AssignProcessToJobObject(
                HANDLE(self.handle_raw as *mut c_void),
                HANDLE(process_handle),
            )
            .map_err(|e| JobError::Windows(format!("AssignProcessToJobObject failed: {e}")))
        }
    }
}

impl Drop for JobObjectGuard {
    fn drop(&mut self) {
        if self.handle_raw != 0 {
            // SAFETY: handle_raw is owned by this guard and closed exactly once on Drop.
            unsafe {
                let _ = CloseHandle(HANDLE(self.handle_raw as *mut c_void));
            }
            self.handle_raw = 0;
        }
    }
}

pub fn spawn_isolated_tokio(
    exe: &Path,
    args: &[String],
    envs: &[(&str, &str)],
    cwd: Option<&Path>,
) -> Result<(JobObjectGuard, Child), JobError> {
    let guard = JobObjectGuard::new_kill_on_close()?;
    let mut cmd = Command::new(exe);
    cmd.creation_flags(CREATE_NO_WINDOW.0)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    for (key, val) in envs {
        cmd.env(key, val);
    }
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }

    let mut child = cmd.spawn()?;
    if let Some(raw_handle) = child.raw_handle() {
        if let Err(err) = guard.assign_raw_handle(raw_handle) {
            let _ = child.start_kill();
            return Err(err);
        }
    } else {
        let _ = child.start_kill();
        return Err(JobError::Windows(
            "spawned child process handle unavailable".to_string(),
        ));
    }

    Ok((guard, child))
}
