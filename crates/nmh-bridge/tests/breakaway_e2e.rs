use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_engine::ipc::{read_frame, resolve_pipe_name, write_frame, IpcRequest, IpcResponse};
use core_engine::pipe::{send_pipe_request, PipeServer};
use tokio::sync::Notify;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Threading::{
    OpenProcess, TerminateProcess, CREATE_NO_WINDOW, PROCESS_TERMINATE,
};

fn run_mock_app() {
    let pipe_name = resolve_pipe_name().expect("mock_app resolve_pipe_name");
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    rt.block_on(async move {
        let shutdown = Arc::new(Notify::new());
        let shutdown_trigger = Arc::clone(&shutdown);
        let pid = std::process::id();

        let server = PipeServer::start(pipe_name, move |req| match req {
            IpcRequest::Ping => IpcResponse::Pong,
            IpcRequest::ShowMain => {
                shutdown_trigger.notify_one();
                IpcResponse::Pong
            }
            IpcRequest::Hello { source, .. } => IpcResponse::Ack {
                app: "HMDM-MOCK".to_string(),
                version: "0.1.0".to_string(),
                message: format!("pid={pid}|source={source}"),
            },
            IpcRequest::EnqueueDownload { .. } => IpcResponse::Error {
                message: "unused in e2e mock".to_string(),
            },
        })
        .expect("mock_app start PipeServer");

        tokio::select! {
            _ = shutdown.notified() => {
                // Allow PipeServer handler to flush the Pong frame before exiting.
                tokio::time::sleep(Duration::from_millis(60)).await;
            }
            _ = tokio::time::sleep(Duration::from_secs(30)) => {}
        }

        server.stop();
    });
}

fn force_kill_pid(pid: u32) {
    // SAFETY: OpenProcess/TerminateProcess/CloseHandle on valid PID when cleaning up test child.
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            if !handle.is_invalid() {
                let _ = TerminateProcess(handle, 0);
                let _ = CloseHandle(handle);
            }
        }
    }
}

fn parse_pid_from_message(msg: &str) -> u32 {
    for part in msg.split('|') {
        if let Some(val) = part.strip_prefix("pid=") {
            if let Ok(pid) = val.parse::<u32>() {
                return pid;
            }
        }
    }
    panic!("Ack message missing 'pid=' field: {msg}");
}

fn run_e2e_test() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pipe_name = format!(r"\\.\pipe\hmdm-ipc-e2e-{}-{nanos}", std::process::id());
    let current_exe = std::env::current_exe().expect("current_exe");
    let nmh_exe = env!("CARGO_BIN_EXE_hmdm-nmh");

    // SAFETY: CreateJobObjectW and SetInformationJobObject configure a valid owned Job handle.
    let job = unsafe {
        let j = CreateJobObjectW(None, None).expect("CreateJobObjectW");
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        SetInformationJobObject(
            j,
            JobObjectExtendedLimitInformation,
            (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .expect("SetInformationJobObject");
        j
    };

    let mut nmh_child = Command::new(nmh_exe)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .env("HMDM_PIPE_NAME", &pipe_name)
        .env("HMDM_APP_EXE", &current_exe)
        .env("HMDM_E2E_ROLE", "mock_app")
        .spawn()
        .expect("spawn hmdm-nmh.exe");

    // Assign hmdm-nmh.exe into the simulated browser Job Object BEFORE writing stdin so it
    // spawns mock_app from inside the job.
    // SAFETY: nmh_child raw handle is a valid live process handle.
    unsafe {
        let child_handle = HANDLE(nmh_child.as_raw_handle());
        AssignProcessToJobObject(job, child_handle).expect("AssignProcessToJobObject");
    }

    let mut nmh_stdin = nmh_child.stdin.take().expect("nmh stdin");
    let mut nmh_stdout = nmh_child.stdout.take().expect("nmh stdout");

    let req = IpcRequest::Hello {
        source: "breakaway-e2e".to_string(),
        tab_url: Some("https://example.com/فيديو".to_string()),
    };
    write_frame(&mut nmh_stdin, &req).expect("write Hello frame to hmdm-nmh");
    nmh_stdin.flush().expect("flush stdin");

    let resp: IpcResponse = read_frame(&mut nmh_stdout)
        .expect("read Ack frame from hmdm-nmh")
        .expect("non-empty Ack frame");

    let mock_pid = match resp {
        IpcResponse::Ack { app, message, .. } => {
            assert_eq!(app, "HMDM-MOCK");
            parse_pid_from_message(&message)
        }
        other => panic!("unexpected response from hmdm-nmh: {other:?}"),
    };

    // Simulate closing the browser: closing the Job handle terminates hmdm-nmh.exe via KILL_ON_JOB_CLOSE.
    drop(nmh_stdin);
    // SAFETY: job is a valid owned Job Object handle closed exactly once.
    unsafe {
        CloseHandle(job).expect("CloseHandle(job)");
    }

    let wait_start = Instant::now();
    let mut nmh_exited = false;
    while wait_start.elapsed() < Duration::from_secs(5) {
        if let Ok(Some(_)) = nmh_child.try_wait() {
            nmh_exited = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    if !nmh_exited {
        let _ = nmh_child.kill();
        force_kill_pid(mock_pid);
        panic!("hmdm-nmh.exe did not terminate after Job Object closed");
    }

    // Give Windows a moment to settle process termination, then prove mock_app survived!
    std::thread::sleep(Duration::from_millis(150));

    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        rt.block_on(async {
            let pong = send_pipe_request(&pipe_name, &IpcRequest::Ping)
                .await
                .expect("woken app must survive browser Job Object closure and answer Ping");
            assert_eq!(pong, IpcResponse::Pong);

            let shutdown_reply = send_pipe_request(&pipe_name, &IpcRequest::ShowMain)
                .await
                .expect("ShowMain graceful shutdown");
            assert_eq!(shutdown_reply, IpcResponse::Pong);
        });
    }));

    if let Err(err) = result {
        force_kill_pid(mock_pid);
        std::panic::resume_unwind(err);
    }

    println!("breakaway_e2e PASSED: mock_app pid={mock_pid} survived browser Job Object closure");
}

fn main() {
    if std::env::var("HMDM_E2E_ROLE").as_deref() == Ok("mock_app") {
        run_mock_app();
    } else {
        run_e2e_test();
    }
}
