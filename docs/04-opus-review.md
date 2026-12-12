> **Naming Note:** Following this review, the project was officially named **HMDM (Hany Mansi Download Manager / هاني منسي داونلود مانجر)**; references to HyperDM/hyperdm below reflect the original draft name at review time.

# 04 — Architecture & Plan Review by Claude Opus 5.5 (Medium)

- **Reviewer:** Claude Opus 5.5 (`claude-opus-5-5-medium`) on **Antigravity 2**
- **Review Date:** 2026-12-11
- **Review Thread:** [Review HyperDM Architecture and Master Plan](t3-thread://v2/84de6068-c9ce-41c5-bac4-fa5117ceeca2/thread:delegated-task:command%3Amcp%3A1cc8a38d-c183-497d-9ee1-f4763897526d%3Adelegate-task%3A0506c39e-31cd-4088-be2c-549c4e029ace)

---

**Bottom line:** The plan is aimed well. Using sidecar engines, Native Messaging, no on-disk cookie decryption and an explicit no-DRM stance are the right big calls. Its weaknesses are elsewhere:
- **Over-scoped MVP:** full IDM multi-window fidelity, `wreq`, Refresh Address and three skins are all in P0.
- **Wrong priority for packaging:** the installer sits in Phase 3, but the elderly user can't use anything until it exists.
- **Blind spots that hurt in the field:**
  - Extension distribution.
  - The MV3 service worker losing state.
  - Command injection into sidecars.
  - Process-tree cleanup.
  - The NTFS zero-fill stall.
  - Codec compatibility for an old laptop.
  - Sleep during downloads.
  - SmartScreen.

---

## 1. Critical / Must-Get-Right Decisions (إيه المهم جدًا)

### 1.1 Rust + Tauri v2 vs C#/WPF vs Go (Q1)

**Verdict: keep Rust + Tauri v2, but drop `wreq` from the plan entirely for MVP and v1.0.**

- **`wreq` friction is real, and it buys nothing here.**
  - `wreq` uses BoringSSL (`boring-sys`). On Windows MSVC that means CMake, NASM and LLVM/libclang for bindgen, plus slow, fragile CI builds.
  - Its benefit is TLS fingerprinting (JA3/JA4), and that only matters for the Rust direct engine.
  - HLS goes through `N_m3u8DL-RE`, which uses .NET `HttpClient`. YouTube and Facebook go through `yt-dlp`. So impersonating Chrome in one of three engines doesn't fix the Cloudflare case where it actually matters.
  - The official `yt-dlp.exe` already includes `curl_cffi`, so `--impersonate chrome` is available for free if a direct link sits behind Cloudflare. **[verify against the current build]**
- **Use `reqwest` and pick the TLS backend carefully.** Use `rustls` with **`rustls-platform-verifier`** (or `native-tls`, which is Schannel).
  - Do **not** use bare `webpki-roots`.
  - Egyptian home PCs often run Kaspersky or ESET HTTPS scanning, which adds a root certificate to the Windows store. With `webpki-roots`, every HTTPS download would fail with a certificate error on exactly those machines.
  - Use the `ring` crypto provider (or a current `aws-lc-rs`, which ships prebuilt NASM objects) to avoid CMake.
- **The honest case for C#/WPF:**
  - It's ready on this machine, and `N_m3u8DL-RE` is C# anyway.
  - `HttpClient`/`SocketsHttpHandler` is excellent and uses the Windows certificate store and proxy settings.
  - Most importantly, **every IDM popup is just another HWND in the same process at a few MB**, which suits IDM's popup-per-download style.
  - Costs: an idle floor around 40–60 MB, no NativeAOT for WPF, a smaller pool of open-source contributors, and Arabic/RTL styling done in XAML rather than CSS.
  - **If exact IDM multi-popup behaviour at low RAM is the top goal, WPF wins.**
- **Why Tauri still wins overall:** about 10–15 MB in tray-only mode with zero webviews, one codebase for the Classic skin and the Senior cards, top-class Arabic shaping and zoom in Chromium, and a far more attractive open-source GitHub project.
- **Go/Wails:** no advantage over Tauri, and its desktop layer is less mature. Skip it.
- **Process model:** the docs contradict themselves. One place has a separate "HyperDM Daemon"; another has the pipe server inside `src-tauri`. Decide now: **one process, `hyperdm.exe`.** It's the Tauri app, owns the tray and the tokio runtime, and runs `core-engine` as a library. A separate daemon only adds lifecycle bugs.
- **Toolchain:** install `rustup` (stable, MSVC target) and VS 2022 Build Tools with the "Desktop development with C++" workload. `bun` is fine for the frontend. That's all you need once `wreq` is gone.

### 1.2 Direct HTTP engine in the MVP (Q2)

**Verdict: write a custom Rust engine from day one, staged. Do not use `aria2c`, not even as a fallback.**

**Why not `aria2c`:**
- No release since 1.37.0 (2023).
- Its RPC is a localhost HTTP port, which contradicts your own "no open port" security stance.
- It has a history of Unicode and long-path problems on Windows.
- It's one more unsigned sidecar for antivirus engines to flag.
- You'd write the integration twice: once for `aria2`, once for your own engine.

**Why custom is cheap:** a static-segment downloader with resume in `tokio` is about 1–1.5k lines of code. Dynamic splitting adds maybe 300.

**How to stage it:**
- **v0.1:** a `GET` probe, `N` static segments, per-segment resume, retry with backoff, and a connection cap on `429`/`503`.
- **v0.2:** dynamic splitting.
  - Request open-ended ranges (`bytes=start-`).
  - Each worker re-reads its shared `end` boundary after every chunk.
  - A worker that runs out of work takes the largest remaining range, splits it in half and shrinks the owner's `end`. The owner stops when it reaches the boundary.
  - Correction to doc 01: on HTTP/1.1 you **cannot** reuse the TCP connection after abandoning a body, so the claim that the split happens "without closing TCP" is a myth. Only HTTP/2 can do that, by resetting the stream. It's harmless; just don't design around it.
- **Probe with a `GET`, not `HEAD`:** send `GET` with `Range: bytes=0-` and **keep that connection as segment 1**.
  - `HEAD` often returns `405` or a wrong length.
  - Single-use or IP-bound movie-host tokens die after the probe, and the real download then gets a `403`. IDM does exactly this.

**Windows pre-allocation gotcha:**
- With `set_len()` followed by a write at a high offset, NTFS **synchronously zero-fills** everything up to the write position.
- On a 4 GB file, the first write from segment 4 can stall for seconds, and longer on an HDD.
- Fix: mark the `.part` file sparse with `FSCTL_SET_SPARSE` before `set_len`.
- FAT32 and exFAT USB drives don't support sparse files, and FAT32 has a 4 GB file limit. Check the volume with `GetVolumeInformationW` and refuse files over 4 GB with a clear Arabic message.

### 1.3 Tauri WebView2 RAM and popup latency (Q3)

**Real numbers:**
- **Tray only, zero webviews:** about 8–15 MB. Below 20 MB is achievable **only** in this state.
- **First webview:** WebView2 starts its browser, GPU and utility processes plus a renderer, about 80–150 MB in total.
- **Each extra window:** another renderer at about 30–60 MB.
- So five IDM-style progress popups cost about 250 MB. That's ugly next to IDM.
- **Cold-start latency:** about 300–800 ms on a decent machine and 1–2 s or more on an old laptop with an HDD, which describes Grandpa's machine.
- **Warm latency** (when any webview is already alive): about 100–200 ms.

**Strategy:**
1. Keep the app alive with zero windows: in Tauri v2, call `prevent_exit()` on `ExitRequested`.
2. Treat the main window as a lifecycle hybrid: hide it on close, then **destroy it after about 60 s hidden**.
3. Don't open a popup per download by default. Use **one reusable "popup host" window** that shows the active progress (tabs or a stack). Per-download popups become an option in Classic mode with a cap of 3.
4. Add a setting with two choices:
   - **Lean (default):** cold popups.
   - **Instant:** keep one hidden 1×1 webview warm, costing about 80 MB.
5. **Senior mode needs no desktop popups at all.** Progress shows in the browser (button state and extension badge), and completion is a Windows toast with an `"افتح الفيديو"` (open video) action. This sidesteps the problem for the user who matters most.
6. Throttle progress events to 4–10 Hz per download and batch them over a Tauri `Channel`. Never emit per segment per chunk.

### 1.4 `yt-dlp` EJS runtime and updates (Q4)

**Verdict: use Deno, downloaded by the app on first run.**

From the `yt-dlp` docs (web-checked):
- **Deno ≥ 2.3** is the default, enabled out of the box, and sandboxed.
- **Node ≥ 22** and **QuickJS** must be opted into with `--js-runtimes`.
- **Bun is deprecated** by the `yt-dlp` project. Remove it from the docs.
- The standalone `yt-dlp.exe` already bundles the EJS solver scripts.

QuickJS is under 1 MB, but it's slower at solving challenges and isn't the default. A tiny binary isn't worth a slow or broken YouTube for Grandpa.

**Distribution:**
- Keep the installer small. A **Tools Manager** downloads `deno.exe` (not `denort`), `yt-dlp.exe`, `ffmpeg`/`ffprobe` and `N_m3u8DL-RE` into `%LOCALAPPDATA%\HyperDM\tools\<name>\<version>\`.
- Pin each tool in a **`tools.json` manifest shipped inside your signed releases**, listing URL and SHA-256.
- Prefer `yt-dlp`'s onedir zip build (`yt-dlp_win.zip`) over the PyInstaller onefile exe, if it fits your update flow. **[verify the current asset name and whether `-U` supports it]**
  - The onefile build unpacks to `%TEMP%` on every run, which costs 1–3 s of startup and is a classic antivirus trigger.
- **Don't rely on `yt-dlp -U` in place.** Do updates yourself:
  - Read the GitHub releases API.
  - Verify against `yt-dlp`'s published `SHA2-256SUMS` (optionally the GPG `.sig`).
  - Download into a new version folder and switch atomically, only when no `yt-dlp` job is running.
  - Check every 24 h, **and also when an extraction fails**. Most YouTube breakages are fixed in a nightly within hours, so offer a "stable → nightly on failure" fallback.
- Only `yt-dlp` (and Deno occasionally) needs a fast update channel. **`N_m3u8DL-RE` and `ffmpeg` ship pinned with app releases.**

### 1.5 MV3 header and cookie capture, and Native Messaging (Q5)

**Cookie capture:**
- With `extraHeaders` plus host permissions (`<all_urls>`), `onBeforeSendHeaders` does expose `Cookie`, `Referer` and `Origin`. Observing without blocking is fully allowed in MV3.
- What you see is what the network stack had at that moment. A few headers are never visible: `Host`, connection headers, HTTP/2 pseudo-headers, `Proxy-Authorization`.
- **Rule:** prefer the captured `Cookie` header, because it's exactly what the server accepted. Fall back to `chrome.cookies.getAll({url, partitionKey})`.
  - The fallback includes `HttpOnly` cookies.
  - It needs the `partitionKey` (Chrome 119+) for partitioned cookies inside cross-site player iframes.
  - If third-party cookies were blocked in that iframe, an empty `Cookie` header is correct; the server didn't get one either.

**The killer bug in the current plan:** the MV3 service worker is killed after about 30 s idle. **The in-memory `tabId/frameId → captured requests` map disappears.**
- Persist it to `chrome.storage.session`: a ring buffer per tab, cleared on `tabs.onRemoved` and on navigation.
- Register all listeners at the top level of the worker.

**Native Messaging:**
- Use **one persistent `connectNative` port** with exponential-backoff reconnect.
  - An open native port keeps the service worker alive on modern Chrome.
  - The alternative, `sendNativeMessage` per request, spawns a process every time, costing 50–150 ms plus an antivirus scan.
- Size limit: host→browser messages are capped at 1 MB. Keep replies small.
- **Job objects:** Firefox (and possibly Chrome **[verify]**) puts the native host in a Job Object with kill-on-close. When `hyperdm-nmh.exe` auto-launches `hyperdm.exe`, start it with `CREATE_BREAKAWAY_FROM_JOB` (falling back to `ShellExecute`). Otherwise **closing the browser kills your download manager.** Test this on day one.
- **`allowed_origins` must list every ID:** the dev/unpacked key ID, the Chrome Web Store ID and the **Edge Add-ons ID, which is different**. Create the store listing first, then copy its public key into `manifest.json` so the dev ID matches the store ID.
- **Firefox** uses `allowed_extensions` instead and a different registry path.

**Distribution, the biggest unaddressed risk for the elderly user:**
- A "Load unpacked" extension in Developer Mode is fragile:
  - Chrome on Windows keeps showing a developer-mode warning, with no switch to turn it off (confirmed).
  - Safety Check flags it.
  - Moving or deleting the folder silently removes the extension.
  - Chrome 137+ removed `--load-extension` for branded builds.
- Off-store `.crx` files and policy force-install are largely blocked on non-domain-joined Windows. **[verify for Edge]** Don't build on registry policy hacks; they also show "Managed by your organization", which frightens users.
- **The sanctioned path:**
  - Publish a generic "HyperDM Browser Integration" to **Edge Add-ons (free)** and the **Chrome Web Store ($5)**.
  - The extension contains **no YouTube-specific logic or wording.** It sends the page or media URL to the app, and the app decides. Explicit YouTube downloading violates Chrome Web Store policy; IDM's own integration survives this way.
  - The installer then writes the documented "external extension" registry entry (`...\Google\Chrome\Extensions\<id>` with `update_url` pointing at the store). The browser offers to enable it on the next launch.
  - Firefox: AMO unlisted signing is free and gives a signed XPI you can host yourself.
- **Unpacked is for development only.**

### 1.6 Defender / SmartScreen (Q6)

**Risks:**
- An unsigned exe downloaded from GitHub carries Mark-of-the-Web, so SmartScreen shows "Windows protected your PC". **Grandpa will not click "More info → Run anyway."**
- Behaviour heuristics: an unsigned process that downloads executables into `%LOCALAPPDATA%`, spawns hidden children, writes `HKCU` Run and `NativeMessagingHosts` keys, and self-updates looks exactly like a dropper.
- PyInstaller onefile `yt-dlp` is a frequent third-party antivirus false positive. `N_m3u8DL-RE` gets flagged occasionally.

**Mitigations, in priority order:**
1. **Sign your own binaries** (`hyperdm.exe`, `hyperdm-nmh.exe`, the installer).
   - Apply to **SignPath Foundation** (free signing for open-source projects) or buy a **Certum Open Source** certificate.
   - Azure Trusted Signing may not accept an individual based in Egypt. **[verify]**
   - Since 2024, EV certificates no longer bypass SmartScreen instantly; reputation still builds over time.
2. Distribute via **`winget`** as well. `winget` downloads don't carry Mark-of-the-Web, so no SmartScreen prompt.
3. Download sidecars only from official GitHub release URLs, check the SHA-256 against your signed manifest, store them in versioned folders (never `%TEMP%`), and avoid onefile builds.
4. Submit false positives to the Microsoft Defender portal proactively before each release.
5. **Replace the `MpCmdRun` post-download scan** (details in §3). Real-time protection already scans on write and on open, so the explicit scan is redundant and noisy.

---

## 2. What to Keep (إيه اللي نسيبه)

- **Sidecars:** `yt-dlp` for platforms, `N_m3u8DL-RE` for HLS/DASH, `ffmpeg` for muxing. Don't reimplement any of them.
- **Never decrypting the browser's on-disk cookies.** Capture inside the browser only. This is the most important correct decision in the docs; App-Bound Encryption makes the alternative a dead end.
- **Native Messaging + Named Pipe instead of a localhost HTTP port.** Correct, and it rules out CSRF from web pages. Harden it:
  - Use `FILE_FLAG_FIRST_PIPE_INSTANCE` and `PIPE_REJECT_REMOTE_CLIENTS`.
  - Put the user's SID in the pipe name.
  - Restrict access to the current user (DACL).
- **A small, separate `hyperdm-nmh.exe`.** Keep it separate: there's one per browser profile and it would lock the main exe during updates. It should almost never change.
- **NMH auto-launches the app if it isn't running**, with the job-breakaway fix from §1.5.
- **`all_frames: true` + Shadow DOM button + `frameId` correlation.** Correct for Arabic movie sites, which put the player in iframes.
- **SQLite in WAL mode via `rusqlite` (bundled).**
- **ETag/Last-Modified validation on resume.** Classify errors: 404/410 are permanent, 403 means "refresh needed" and is not a failure, network errors are transient.
- **Adaptive backoff on 429/503.**
- **An explicit no-DRM stance, plus Senior mode as a primary product rather than a skin.**
- **Cuts:** drop Site Grabber (replace with "download all links on this page" in v2) and drop MMS/FTP.
- **Auto-categorization with `(1)`/`(2)` collision handling.**
- **v1.0 items:** Queues/Scheduler/post-action, speed limiter (token bucket), proxy, batch wildcards, clipboard monitor.

---

## 3. What to Remove, Cut or Defer (إيه اللي نمسحه أو نأجله)

| Item | Action | Why |
|---|---|---|
| `wreq` / BoringSSL / TLS impersonation | **Remove** (revisit in v2 as an optional feature flag) | Build pain for no measurable gain; `yt-dlp --impersonate` covers the edge case |
| `aria2c` | **Remove** | See §1.2 |
| Bun as a JS runtime | **Remove** | Deprecated by `yt-dlp` |
| QuickJS | **Optional fallback only** | Opt-in in `yt-dlp` and slower |
| Dynamic splitting in P0 | **Move to v0.2** | Static segments are 95% of the speed; ship first |
| Refresh Expired Address in P0 | **Move to v1.0** | Hard matching logic; for HLS it means re-capturing the manifest, not swapping a URL |
| Full IDM multi-window set in MVP (Info + Progress-per-download + Complete) | **MVP:** main window + tray + toasts. **v0.2:** Info, Progress host and Complete | RAM and latency (§1.3); Grandpa never sees them |
| Three themes (Classic + Modern Light/Dark + Senior) | **MVP: Classic + Senior only** | Theme work is a time sink |
| "Svelte 5 **or** React" | **Decide: Svelte 5** | Ambiguity in a plan is debt |
| Separate "Daemon" process | **Remove** | Single `hyperdm.exe` |
| `MpCmdRun` AV scan (P1) | **Replace** with Mark-of-the-Web / `IAttachmentExecute` | Real-time protection already scans on write/open |
| `yt-dlp -U` in place | **Replace** with app-managed versioned updates | Avoids races and file locks; checksums verified |
| Auto-updating `N_m3u8DL-RE` | **Remove** | Pin it; ship with app releases |
| Installer in Phase 3 | **Move into MVP** | Grandpa can't run `register-nmh.ps1`. The Tauri per-user NSIS installer registers the HKCU native host without admin |
| Floating Drop Target, ZIP Preview | **v2 or drop** | Low value |
| Firefox in MVP | **v1.0** (AMO-signed) | Chrome/Edge first |
| Saving SQLite progress every 500 ms | **Every 2–5 s, after a flush** | See crash-safety item in §4 |
| `settings` as a wide table | **Key/value or one JSON row, plus schema migrations (`rusqlite_migration`)** | Schema will churn |

---

## 4. What to Add: Blind Spots & Edge Cases (إيه اللي نضيفه)

**Security (Must be in MVP):**
1. **Argument injection into sidecars:** Always pass `--` before the positional URL; allow only `http`/`https`; build the argument array (never a shell string); never let the extension supply save paths or extra arguments.
2. **Bidi spoofing in Arabic titles:** Strip `U+200E`/`U+200F`, `U+202A–202E`, and `U+2066–2069` so reversed filenames like `فيلم‮4pm.exe` cannot masquerade as `.mp4`.
3. **Cookies in SQLite are session secrets:** Encrypt `headers_json` with DPAPI (`CryptProtectData`), or keep cookies in memory / short-TTL table and wipe on completion; redact them in logs.
4. **Mark-of-the-Web on every completed file:** Use `IAttachmentExecute::Save` (or write `Zone.Identifier` with `ZoneId=3`, `HostUrl`, `ReferrerUrl`) — keeps SmartScreen/Protected View working, triggers registered AV, replaces `MpCmdRun`.

**Extension and site handling:**
5. **Persist service-worker state** in `chrome.storage.session` (§1.5).
6. **Ad streams:** Score captured `.m3u8` manifests by total duration (> ~5 min wins), resolution, and host. Senior mode auto-picks the best; Classic mode shows the list.
7. **Click-hijack overlays & z-index war:** Render the button with the **Popover API** (`popover="manual"`), re-attach inside `document.fullscreenElement` in fullscreen, and **always offer the toolbar icon badge** ("1 فيديو") as fallback.
8. **`<video src="blob:">`:** Design correlation explicitly around `frameId` (plus child frames) + timing from the network sniffer.
9. **Subtitles loaded separately as `.vtt`/`.srt`:** Sniff and offer/mux them when found.
10. **Multi-audio HLS/DASH:** Senior default selects Arabic audio if present (else default); pass `--select-audio` / `--select-subtitle` explicitly to `N_m3u8DL-RE`.
11. **Size estimation for HLS/DASH:** `BANDWIDTH × duration` or average of a few segment HEADs; label as `"تقريبي"`.
12. **Detect DRM early** (`SAMPLE-AES`, Widevine `KEYFORMAT`, MPD `ContentProtection`) and show a clear Arabic explanation instead of a cryptic failure. (Plain `AES-128` HLS is fine.)
13. **Browser download interception edge cases:** Don't intercept `blob:`/`data:`, POST-form downloads, single-use tokens, or files below ~1–2 MB; if HyperDM fails within ~5 s, restart the download in the browser.
14. **`yt-dlp` cookies:** Pass via a temporary Netscape `cookies.txt` (user-only ACL, deleted immediately). Don't send YouTube account cookies by default; retry with them only on `"Sign in to confirm"` or age-gate errors.

**Grandpa-critical defaults:**
15. **Codec compatibility:** Senior preset: `-S "res:720,vcodec:h264,acodec:m4a" --merge-output-format mp4` (plays on old laptops, default Windows player, TVs, and WhatsApp). Classic mode can use `"best"`.
16. **Prevent sleep during downloads:** `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` while any job is active.
17. **First-run wizard in Arabic** with big font, defaulting to Senior mode, `Videos\HyperDM` save folder, and auto-start on login.
18. **App self-update (Tauri updater plugin with signature verification) in the MVP.**
19. **"Copy diagnostic report" button** (redacted logs, tool versions, last error) for remote support.
20. **Arabic-Indic vs Western digits setting** (`ar-EG` gives `٠١٢`).

**Engine robustness:**
21. **Process-tree cleanup:** Wrap each job in a Windows **Job Object (`KILL_ON_JOB_CLOSE`)** + app-wide job, spawn with `CREATE_NO_WINDOW`. Pause for sidecars = kill & resume (`yt-dlp` `.part`; test `N_m3u8DL-RE` temp folder resume). Never use `NtSuspendProcess`.
22. **Crash safety & write ordering:** Commit segment offsets to SQLite **only after** `FlushFileBuffers` on `.part` (every 2–5 s); re-download the last ~64 KB of each segment on resume.
23. **Disk-space pre-check (`GetDiskFreeSpaceExW`):** Direct needs `1.05×` size; HLS/DASH/`yt-dlp` need **`~2×`** (segments + muxed output on same volume); enforce FAT32 4 GB limit.
24. **Filenames:** Strip `<>:"/\|?*`, control chars, trailing dots/spaces, reserved Windows names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`), normalize NFC, decode RFC 5987 `filename*=UTF-8''…`, cap filename ~150 UTF-16 units & full path `< 240` chars, optionally strip site spam suffixes.
25. **File Info probe races:** Idempotency key for double-clicks, cancel stale probes on start, store both original URL and final post-redirect URL, treat HTTP 200 to a Range request as single-connection non-resumable.
26. **Checksums & integrity:** Verify archive SHA-256 before extracting; verify extracted exe SHA-256 before spawning; pin hashes in signed `tools.json` where upstream omits them.
27. **Parsing sidecar output:** `yt-dlp --newline --progress-template` JSON; pin `N_m3u8DL-RE` version, disable ANSI color, keep fixture tests.
28. **Database schema additions:** `final_url`, `source_kind`, `attempts`, `priority`, `expected_size_estimated`; `streams`/`variants` table; `tool_versions` table.

---

## 5. Three Things to Fix Before Writing Any Code

1. Drop `wreq` and use `reqwest` with `rustls` + `rustls-platform-verifier`.
2. Decide on store publishing for the extension now, and create the Edge/Chrome store listings first to lock the extension IDs.
3. Move the per-user NSIS installer, Tauri auto-updater, Job Objects, `--` argument hardening, and the Senior H.264 720p codec preset into the MVP.
