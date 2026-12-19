# HMDM — Project Engineering Constitution

- **Product:** **HMDM** (*Hany Mansi Download Manager*) — Open-source Windows download manager using one unified IDM Classic UI with an optional 1-click instant download setting (`No Popups`) and Warm Daylight / Graphite Dark / Auto color themes.
- **Canonical Identifiers (Locked):**
  - App Binary & Tauri ID: `hmdm.exe` / `com.hmdm.app`
  - Native Messaging Host: `hmdm-nmh.exe` / `com.hmdm.host`
  - Windows Named Pipe: `\\.\pipe\hmdm-ipc-<SID>`
  - Tools & Data Root: `%LOCALAPPDATA%\HMDM\tools\<name>\<version>\`
  - Default Download Dir: `%USERPROFILE%\Downloads\HMDM` | Temp part suffix: `.hmdm.part`
  - Portable Mode: `portable.flag` beside `hmdm.exe` routes SQLite & tools to `<exe_dir>\data\`

## Locked Architecture & Stack (See `docs/adr/`)
- **Single App Process:** `hmdm.exe` (`Rust` + `Tauri v2` + `Svelte 5` + `Tailwind CSS` + `SQLite WAL` via `rusqlite` bundled + `rusqlite_migration` + `@fontsource/ibm-plex-sans-arabic`). Unified IDM Classic UI (`Warm Daylight` / `Graphite Dark` / `Auto` themes, `Comfortable`/`Compact` density, independent `EN LTR` / `AR RTL` switcher, collapsible bottom inspector, optional `Mini Window`).
- **Networking & BitTorrent:** Custom Rust HTTP engine on `reqwest` + `rustls` + `rustls-platform-verifier` + `ring` (`GET Range: bytes=0-` probe kept as Segment 1; Dynamic In-Half Splitting + `FSCTL_SET_SPARSE` NTFS writes + `site_connections` memory + `Refresh Link` 64 KB overlap check). Pure-Rust BitTorrent / Magnet via `librqbit` (`default-features = false, features = ["rust-tls"]`, file picker, stop seeding at 100% ON by default).
- **Sidecars:** App-managed versioned binaries in `%LOCALAPPDATA%\HMDM\tools` (or `<exe_dir>\data\tools` in Portable mode), `tools.json` SHA-256 verified before extract and before spawn: `yt-dlp` (onedir zip preferred, daily + on-failure update), `Deno >= 2.3`, `N_m3u8DL-RE` (pinned), `FFmpeg` + `ffprobe` (pinned, also powering Convert/Compress tools).
- **Browser Integration:** Single MV3 codebase (`Edge Add-ons`, `Firefox AMO`, `Opera Add-ons` at `$0`, plus bundled unpacked folder `%LOCALAPPDATA%\Programs\HMDM\extension\` for Chrome/Brave/Vivaldi). Generic store integration (no YouTube-specific code in extension), `all_frames: true`, Popover API (`popover="manual"`) button with inline quality menu via Native Messaging, `Alt+Click` bypass, JS-rendered page link grabber, WhatsApp/Telegram `blob:`/SW in-tab save, persistent `connectNative` port.

## Explicit Do-Not-Add List
- **NO** `wreq` / BoringSSL / `boring-sys`.
- **NO** `aria2c` (even as fallback) and **NO** open `localhost` HTTP RPC ports.
- **NO** `Bun` as `yt-dlp` JS runtime (deprecated upstream).
- **NO** separate background daemon process (one `hmdm.exe` only).
- **NO** on-disk Chrome/Edge cookie decryption (capture inside browser only).
- **NO** DRM circumvention/bypass (detect DRM early and show clear Arabic notice).
- **NO** `planning-with-files` or `spec-kit-workflow` in this repo (already planned; use `docs/v0.3-roadmap.md` + `docs/TASKS.md` + `.agents/MEMORY.md`).

## Mandatory Security & Windows Rules
1. **Anti-Injection:** Allow `http`/`https` URLs only (plus validated `magnet:?xt=urn:btih:...` on `EngineRoute::Torrent`); ALWAYS pass `--` before positional URLs to sidecars; build argument arrays (never shell strings); never accept save paths or CLI flags from the extension.
2. **Filename & Path Safety:** Strip Bidi control chars (`U+200E/F`, `U+202A–202E`, `U+2066–2069`), strip invalid Windows chars & reserved names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`), normalize NFC, decode RFC 5987, cap filename (~150 UTF-16) and full path `< 240` chars.
3. **Secrets, Social Safety & MOTW/AV:** Encrypt `headers_json`/cookies in SQLite via Windows DPAPI (`CryptProtectData`) or keep ephemeral & wipe on completion; redact secrets in logs; strip cookies/headers before `yt-dlp` on `ACCOUNT_LOCK_SITES` (Instagram/Facebook/Messenger/LinkedIn/Threads); apply Mark-of-the-Web (`Zone.Identifier`) to every completed file AND run async non-blocking Windows Defender scan (`MpCmdRun.exe -Scan -ScanType 3 -File <path>`, toggleable, graceful skip if missing).
4. **Process, Data & Crash Safety:** Wrap every sidecar job in a Windows Job Object (`KILL_ON_JOB_CLOSE` + `CREATE_NO_WINDOW`); spawn `hmdm.exe` from `hmdm-nmh.exe` with `CREATE_BREAKAWAY_FROM_JOB`; never delete `.hmdm.part` on error; call `FlushFileBuffers` before SQLite segment commits (every 2–5s) and re-read last 64 KB on resume/refresh; prevent system sleep (`SetThreadExecutionState`) while jobs run; pre-check disk space (`1.05x` direct, `2x` HLS/`yt-dlp`) and enforce FAT32 4 GB limit.
5. **1-Click Instant Download Default:** `yt-dlp` preset `-S "res:720,vcodec:h264,acodec:m4a" --merge-output-format mp4`; when `one_click_download` is enabled in Options, bypass desktop popups and notify via browser badge + Windows toast.

## Development Workflow
- **Active Skills:** Use `test-driven-development`, `systematic-debugging`, and `subagent-driven-development`.
- **TDD Rule:** Every bug fix and core logic module (sanitization, router, ad scoring, sidecar arg building, parser) starts with a failing test. Keep Golden Fixtures in `tests/fixtures/`.
- **Verification Gate:** Run `powershell -ExecutionPolicy Bypass -File scripts/verify.ps1` and confirm exit code `0` before declaring any task done.
- **Memory & Context:** Update `.agents/MEMORY.md` at milestone boundaries (keep `< 100` lines) and promote recurring Windows gotchas into tests or lint rules.
