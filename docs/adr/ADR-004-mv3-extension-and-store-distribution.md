# ADR-004: MV3 Extension Capture & Store-Based Distribution

- **Status:** Accepted (2026-12-11, post-Opus 5.5 review)

## Context
Chrome App-Bound Encryption (`v20`) blocks external apps from decrypting cookies on disk. Meanwhile, Chrome MV3 kills idle service workers after ~30s, and Developer Mode unpacked extensions trigger persistent Chrome warnings and are fragile for elderly users.

## Decision
1. **Never decrypt cookies on disk.** Capture headers/cookies exclusively inside the MV3 extension using `chrome.webRequest.onBeforeSendHeaders` (`extraHeaders`) with `chrome.cookies.getAll({ url, partitionKey })` fallback.
2. Persist captured request ring buffers (`tabId`/`frameId`) in **`chrome.storage.session`** so service worker restarts never lose active player URLs (`<video src="blob:">` correlation included).
3. Render the in-page button via **Shadow DOM + Popover API (`popover="manual"`)** (`all_frames: true`, re-attach on `fullscreenchange`) plus **always provide a toolbar icon badge fallback**.
4. **Edge Add-ons Store Primary Distribution (Skip Paid Chrome Web Store):** Publish a generic *"HMDM Browser Integration"* (containing **zero YouTube-specific code or wording**) on **Microsoft Edge Add-ons (free)** (`dist/hmdm-edge-extension-v0.1.0.zip`, see `docs/EDGE-STORE-SUBMISSION.md`) so the store extension ID can be locked in `allowed_origins` (`com.hmdm.host.json`). The MVP per-user NSIS installer writes the documented Edge external-extension registry key (`HKCU\Software\Microsoft\Edge\Extensions\<EDGE_EXT_ID>`), while `com.hmdm.host` also registers Chromium/Chrome HKCU NativeMessagingHosts for unpacked dev or Edge usage. Firefox AMO comes in v1.0.

## Consequences
- Safe against Chrome v20 encryption, survives MV3 worker sleep, and prevents developer-mode breakage on Grandpa's PC.
