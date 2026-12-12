# ADR-005: Managed Sidecars, Security Hardening & Senior Defaults

- **Status:** Accepted (2026-12-11, post-Opus 5.5 review)

## Context
YouTube 2026 EJS requires an external JS runtime; Arabic movie sites rely on HLS/DASH with pre-roll ad streams, external `.vtt`/`.srt` subtitles, and sometimes DRM; older laptops struggle with VP9/AV1 codecs, sleeping mid-download, and SmartScreen/AV warnings.

## Decision
1. **Sidecars & Tools Manager:** Install versioned tools under `%LOCALAPPDATA%\HMDM\tools\<name>\<version>\` verified via signed `tools.json` SHA-256 (before extraction and before every spawn):
   - **`yt-dlp` + `Deno >= 2.3`** (NO `Bun`; prefer `yt-dlp` onedir zip over onefile; app-managed updates every 24h and on extraction failure with nightly fallback, never in-place `yt-dlp -U`).
   - **`N_m3u8DL-RE` + `FFmpeg`/`ffprobe`** pinned per app release.
2. **Windows Process Isolation:** Every sidecar job runs inside a **Windows Job Object (`KILL_ON_JOB_CLOSE`)** with `CREATE_NO_WINDOW`.
3. **Security & OS Hygiene in MVP:**
   - Strictly validate `http`/`https`, pass `--` before URLs, never build shell strings.
   - Strip Unicode Bidi control chars, sanitize filenames/reserved Windows names, cap full paths `< 240` chars.
   - Encrypt stored headers/cookies with **Windows DPAPI** or wipe on completion; never log raw cookies.
   - Apply **Mark-of-the-Web (`IAttachmentExecute::Save`)** instead of `MpCmdRun`.
   - Call `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` while jobs are active.
   - Pre-check disk space (`1.05x` direct, `2x` HLS/`yt-dlp`) and enforce FAT32 4 GB limit.
4. **Senior Defaults & Delivery in MVP:** Ship **per-user NSIS installer** + **Tauri auto-updater** + Arabic first-run wizard + **`H.264 + AAC 720p MP4`** preset + **"Copy Diagnostic Report"** button in v0.1.

## Consequences
- Eliminates YouTube EJS failures, silent orphan processes, sleeping-mid-movie bugs, and unplayable AV1 files on older hardware.
