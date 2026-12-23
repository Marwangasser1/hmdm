# ADR-006 — v0.3 Security Hardening, BitTorrent, Portable Mode & `$0` Distribution

- **Status:** Accepted (`v0.3.0`)
- **Date:** 2026-12-19

## Context
During the v0.3 competitor audit (Prism, Zajil, AB Download Manager, XDM, Motrix), three high-impact risks and two major capability gaps emerged:
1. Social platforms (`instagram.com`, `facebook.com`, `linkedin.com`, etc.) can lock user accounts if browser cookies are passed to `yt-dlp`.
2. Multi-GB downloads can be lost on link expiry or write errors unless `.hmdm.part` files are preserved with `FSCTL_SET_SPARSE` NTFS positional writes and `Refresh Link` overlap verification.
3. Users requested optional Windows Defender scanning in addition to Mark-of-the-Web, pure-Rust BitTorrent/Magnet support with stop-seeding defaults, a USB-ready Portable mode, and zero-cost (`$0`) browser/store distribution.

## Decisions
1. **Additive Windows Defender Scan (`MpCmdRun.exe`):** Keep mandatory Mark-of-the-Web (`Zone.Identifier`) on every completed file AND run an asynchronous, non-blocking, toggleable `MpCmdRun.exe -Scan -ScanType 3 -File <path>` scan inside a Windows Job Object (`CREATE_NO_WINDOW`, argument array only, 120s timeout). Gracefully skip if Defender CLI is absent or disabled.
2. **Social Account Protection (`ACCOUNT_LOCK_SITES`):** Strip `--cookies` and `Cookie` headers before invoking `yt-dlp` on `instagram.com`, `facebook.com`, `fb.watch`, `fb.com`, `messenger.com`, `linkedin.com`, and `threads.net`.
3. **Pure-Rust BitTorrent (`librqbit`):** Use `librqbit` `9.1` with `default-features = false, features = ["rust-tls"]` (no embedded HTTP RPC server, no `aria2c`). Enable per-file selection and default `stop_seeding_at_100 = true` (immediately pause swarm on completion).
4. **Data Preservation (`FSCTL_SET_SPARSE` + No Delete on Error):** Enable NTFS sparse allocation on `.hmdm.part` when creating known-size files (gracefully ignored on non-NTFS). Never delete `.hmdm.part` on network/HTTP/validator errors; support `Refresh Link` with 64 KB byte-overlap verification.
5. **Portable Mode (`portable.flag`):** When `portable.flag` sits beside `hmdm.exe`, store SQLite DB and managed tools under `<exe_dir>\data\`.
6. **Zero-Cost (`$0`) Distribution:** Publish via Microsoft Edge Add-ons (`$0`), Firefox AMO (`$0`), Opera Add-ons (`$0`), and a bundled auto-updated unpacked extension folder (`%LOCALAPPDATA%\Programs\HMDM\extension\`) for Chrome/Brave/Vivaldi until optional Chrome Web Store registration (`$5`). Prepare SignPath Foundation workflow (`SIGNPATH_ENABLED`) for free OSS Windows code signing once the repo is Public.

## Consequences
- Slightly larger binary due to `librqbit`, mitigated by keeping `default-features = false` and disabling its HTTP API server.
- Full compliance with `ADR-004`: zero YouTube-specific code inside browser extension bundles.
- Safer default posture for social media users and large-file downloads.
