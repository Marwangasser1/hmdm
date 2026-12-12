# ADR-003: Secure Browser-to-App IPC via `hmdm-nmh.exe` + Windows Named Pipe

- **Status:** Accepted (2026-12-11, post-Opus 5.5 review)

## Context
Opening an unauthenticated localhost HTTP server exposes the downloader to CSRF/malicious web pages and port conflicts. At the same time, the browser must be able to wake `hmdm.exe` if closed, and closing the browser must NOT kill active downloads.

## Decision
1. Keep **`hmdm-nmh.exe`** (~500 KB Rust binary) separate from `hmdm.exe` (prevents profile-lock errors during app updates and stays tiny/stable).
2. Browser extension uses **one persistent `chrome.runtime.connectNative("com.hmdm.host")` port** with exponential-backoff reconnect (keeps MV3 service worker responsive and avoids per-request process spawn AV overhead).
3. `hmdm-nmh.exe` communicates with `hmdm.exe` over **Windows Named Pipe `\\.\pipe\hmdm-ipc-<SID>`** hardened with `FILE_FLAG_FIRST_PIPE_INSTANCE`, `PIPE_REJECT_REMOTE_CLIENTS`, and current-user SID DACL.
4. When `hmdm.exe` is not running, `hmdm-nmh.exe` launches it with **`CREATE_BREAKAWAY_FROM_JOB`** (fallback `ShellExecute`) so browser Job Object kill-on-close does not terminate `hmdm.exe`.

## Consequences
- Zero open TCP ports, browser-closed download survival, and clean app updates without locked binaries.
