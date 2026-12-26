# HMDM `$0` Store Submission & Code Signing Playbook

This guide covers **100% free (`$0`) distribution** for HMDM `v0.3.0`:
- **Microsoft Edge Add-ons** (`$0`)
- **Firefox Add-ons / AMO** (`$0`)
- **Opera Add-ons** (`$0`)
- **Chrome / Brave / Vivaldi** (`$0` bundled unpacked folder — optional `$5` Chrome Web Store fee deferred)
- **SignPath Foundation** (`$0` OSS Windows code signing, pre-wired in [`.github/workflows/release.yml`](../.github/workflows/release.yml))

> **Prerequisite:** Package all store ZIPs first via `./scripts/pack-extensions.ps1` (or build the Edge bundle locally via `./scripts/pack-edge-extension.ps1`).  
> **Privacy Policy URL:** `https://github.com/Marwangasser1/hmdm/blob/main/PRIVACY.md`  
> **Policy Check (ADR-004):** Ensure zero references to restricted video platforms inside `extensions/browser-mv3/`.

---

## 1. Microsoft Edge Add-ons (`$0`)

- **Portal:** `https://partner.microsoft.com/dashboard/microsoftedge`
- **ZIP to upload:** `dist/hmdm-edge-extension-v0.3.0.zip` *(manifest at archive root)*
- **Store logo (300x300 PNG):** `dist/edge-store-logo-300x300.png`
- **Category:** `Productivity`
- **Pricing:** Free (`$0`)

### English Listing (Default)
- **Name:** `HMDM Browser Integration`
- **Short description:**
  `Connects Microsoft Edge downloads and web media streams securely to the HMDM desktop manager on Windows.`
- **Detailed description:**
  ```text
  HMDM Browser Integration links Microsoft Edge with HMDM (Hany Mansi Download Manager), a free, open-source local Windows download manager.

  Features:
  - Detects standard web video/audio streams and direct downloadable files on the active tab.
  - Floating download button with an inline quality selector powered locally over Native Messaging, plus Alt+Click bypass when you want the browser's built-in downloader.
  - Right-click "Download All Links on Page with HMDM" captures live JS-rendered DOM links into the Site Grabber wizard.
  - Clean popup UI with English (LTR) and Arabic (RTL) support plus Warm Daylight / Graphite Dark / Auto themes.
  - Direct in-tab save support for encrypted blob/Service Worker downloads in messaging web apps.
  - Strictly local communication via Windows Native Messaging (com.hmdm.host) with zero telemetry and zero remote servers.
  - Clearly identifies DRM-protected media streams as unsupported rather than attempting bypass.

  Note: Requires the open-source HMDM Windows desktop application installed locally by the user.
  ```

### Arabic Listing (Optional Secondary Listing)
- **Name:** `تكامل متصفح HMDM`
- **Short description:**
  `يربط تحميلات المتصفح وتدفقات الوسائط ببرنامج HMDM المحلي على ويندوز بضغطة واحدة بدون أي تتبع.`
- **Detailed description:**
  ```text
  تربط إضافة HMDM المتصفح ببرنامج HMDM (هاني منسي داونلود مانجر) المجاني والمفتوح المصدر لإدارة التحميلات محليًا على ويندوز.

  المزايا:
  - اكتشاف روابط التحميل المباشرة وتدفقات الفيديو والصوت في التبويب النشط.
  - زر تحميل عائم مع قائمة جودة مدمجة عبر Native Messaging المحلي، مع دعم Alt+Click لتخطي الالتقاط مؤقتًا.
  - أمر "تحميل كل الروابط في الصفحة عبر HMDM" لقراءة الروابط الناتجة عن JavaScript داخل معالج Site Grabber.
  - واجهة تدعم العربية (RTL) والإنجليزية (LTR) مع سمات Warm Daylight وGraphite Dark وAuto.
  - تواصل محلي 100% عبر جسر com.hmdm.host بدون أي تحليلات أو خوادم خارجية.
  - لا يتجاوز أي حماية DRM ويُظهر إشعارًا عربيًا واضحًا عند اكتشاف محتوى محمي.
  ```

### Permission Justifications (Copy/Paste for Partner Center)
| Permission | Justification |
| :--- | :--- |
| `nativeMessaging` | Used exclusively to communicate with the user's locally installed `com.hmdm.host` Windows Native Messaging bridge (`hmdm-nmh.exe`). No remote API or localhost HTTP RPC port is used. |
| `storage` | Stores volatile per-tab detected media metadata in `chrome.storage.session` (cleared on tab close/navigation) and local UI preferences (language, theme) in `chrome.storage.local`. |
| `tabs` | Reads the active tab URL and title only when the user opens the popup, probes media quality, or initiates a download, so saved files get accurate names and `Referer` context. |
| `webRequest` | Observes HTTP response `Content-Type` and request `Referer`/`Origin` metadata locally inside the browser to detect downloadable files and streams on the active tab. Nothing is transmitted externally. |
| `cookies` | Reads session cookies strictly at the moment the user initiates a download from a site they are authenticated to, forwarding them locally via Native Messaging to `hmdm.exe`. Protected social platforms (`ACCOUNT_LOCK_SITES`) strip cookies before `yt-dlp`. |
| `downloads` | Coordinates optional download interception and supports the `Alt+Click` bypass and browser-fallback downloads (e.g., single-use `404`/`410` links). |
| `contextMenus` | Registers right-click entries for sending links and JS-rendered page link lists ("Download All Links on Page with HMDM") to the desktop app. |
| `<all_urls>` | Required because users download files and media from arbitrary websites they visit. Inspection runs locally inside the browser only; zero browsing history or telemetry leaves the device. |

### Edge Certification Notes
```text
Companion extension for the open-source Windows desktop app HMDM (Hany Mansi Download Manager, com.hmdm.app / com.hmdm.host).
Without the desktop app installed, opening any http/https page verifies the popup UI, EN/AR language toggle, theme toggle, Alt+Click rule logic, and passive stream detection with no errors.
With HMDM installed locally, clicking Download sends structured messages solely over Windows Native Messaging (com.hmdm.host) -> per-user Named Pipe \\.\pipe\hmdm-ipc-<SID>.
Zero analytics, telemetry, remote code, or DRM circumvention are included.
```

### Screenshots Checklist (Edge Add-ons)
- [ ] `1280x800` (or `640x400`) PNG — Toolbar popup showing detected stream + quality dropdown (Light theme, EN)
- [ ] `1280x800` PNG — Toolbar popup in Arabic RTL (`Graphite Dark` theme)
- [ ] `1280x800` PNG — Floating in-page download button with inline quality menu
- [ ] `1280x800` PNG — HMDM desktop main window + bottom inspector + 60s speed chart
- [ ] `300x300` PNG — Store logo (`dist/edge-store-logo-300x300.png`)
- [ ] Optional promotional tile (`440x280` PNG)

### Official Edge Extension ID (Wired)
- Official Edge Add-ons CRX ID: `pcbbdckhbnfgaafjppoladnldnlbfebd`
- Already added to `allowed_origins` and the Edge external-extension auto-install key inside `apps/desktop/src-tauri/nsis/hooks.nsh`, `apps/desktop/src-tauri/src/browser_repair.rs`, and `scripts/install-local.ps1` / `scripts/register-nmh-dev.ps1`:
  ```nsi
  WriteRegStr HKCU "Software\Microsoft\Edge\Extensions\pcbbdckhbnfgaafjppoladnldnlbfebd" "update_url" "https://edge.microsoft.com/extensionwebstorebase/v1/crx"
  ```

---

## 2. Firefox Add-ons / AMO (`$0`)

- **Portal:** `https://addons.mozilla.org/developers/`
- **ZIP to upload:** `dist/hmdm-firefox-extension-v0.3.0.zip` *(manifest at archive root)*
- **Gecko Extension ID:** `hmdm@hanymansi.dev`
- **NMH Manifest Path (Windows):** `%LOCALAPPDATA%\HMDM\com.hmdm.host.firefox.json` *(uses `allowed_extensions: ["hmdm@hanymansi.dev"]`)*
- **HKCU Registry Key:** `HKCU:\Software\Mozilla\NativeMessagingHosts\com.hmdm.host`
- **Category:** `Download Management`
- **Pricing:** Free (`$0`)

### Submission Steps
1. Sign in to AMO Developer Hub and select **Submit a New Add-on** -> **On this site**.
2. Upload `dist/hmdm-firefox-extension-v0.3.0.zip`.
3. Confirm the Gecko ID matches `hmdm@hanymansi.dev`.
4. Paste the EN/AR summary, permission justifications from Section 1, and link `PRIVACY.md`.
5. Since all extension code is unminified plain JS, no source-bundle upload is strictly required; still link the public GitHub tag for transparency.

### AMO Reviewer Notes (Copy/Paste)
```text
This WebExtension is a companion bridge for the open-source Windows desktop application HMDM (Hany Mansi Download Manager, https://github.com/Marwangasser1/hmdm).

Local Native Messaging Host:
- Host ID: com.hmdm.host
- Binary: hmdm-nmh.exe (installed per-user under %LOCALAPPDATA%\Programs\HMDM\)
- Firefox manifest: %LOCALAPPDATA%\HMDM\com.hmdm.host.firefox.json with allowed_extensions: ["hmdm@hanymansi.dev"]
- Registry key: HKCU\Software\Mozilla\NativeMessagingHosts\com.hmdm.host
- IPC: Browser Native Messaging stdio <-> hmdm-nmh.exe <-> per-user Windows Named Pipe (\\.\pipe\hmdm-ipc-<SID>) <-> hmdm.exe.

Privacy & Policy Notes:
- Zero remote code execution, zero telemetry/analytics, and zero remote servers operated by HMDM.
- Cookies are read strictly when the user clicks Download and never sent outside the local Windows device; protected social domains strip cookies before invoking yt-dlp.
- Zero DRM bypass or circumvention.
- Without the desktop host installed, the popup, theme/language toggles, and passive detection work cleanly without uncaught errors.
```

---

## 3. Opera Add-ons (`$0`)

- **Portal:** `https://addons.opera.com/developer/`
- **ZIP to upload:** `dist/hmdm-opera-extension-v0.3.0.zip` *(manifest at archive root)*
- **NMH Registry Key:** `HKCU:\Software\Opera Software\Opera Stable\NativeMessagingHosts\com.hmdm.host`
- **Category:** `Productivity` / `Downloads`
- **Pricing:** Free (`$0`)

### Submission Steps
1. Sign in to the Opera Add-ons developer portal (`$0` registration).
2. Click **Upload new extension** and submit `dist/hmdm-opera-extension-v0.3.0.zip`.
3. Provide the English (and optional Arabic) listing text from Section 1, screenshots (**preferred `612x408`**, max `800x600`, vs `1280x800` for Edge/Firefox), icon assets, and `https://github.com/Marwangasser1/hmdm/blob/main/PRIVACY.md` URL.
4. In the **Notes to reviewer** field, explain that `com.hmdm.host` is a local-only Windows Native Messaging bridge registered in `HKCU\Software\Opera Software\Opera Stable\NativeMessagingHosts\com.hmdm.host` and that zero data leaves the user's PC.
5. Note: Opera uses the Chromium `com.hmdm.host.json` manifest. Once Opera issues a published Extension ID, add `"chrome-extension://<OPERA_EXT_ID>/"` to `allowed_origins`.

---

## 4. Chrome / Brave / Vivaldi (`$0` Bundled Unpacked)

Until you optionally choose to pay the one-time `$5` Chrome Web Store developer fee, HMDM supports Chrome, Brave, and Vivaldi at **`$0`**:

- **Auto-updated unpacked folder:** `%LOCALAPPDATA%\Programs\HMDM\extension\`
  - Refreshed automatically on every run of `scripts/install-local.ps1` (and the installer).
- **2-Step User Setup:**
  1. Open `chrome://extensions`, `brave://extensions`, or `vivaldi://extensions`, and turn on **Developer mode**.
  2. Click **Load unpacked** and select `%LOCALAPPDATA%\Programs\HMDM\extension\` *(use the "Open Extension Folder" button inside HMDM Options -> Browser Integration)*.
- **Native Messaging Registry Keys (auto-registered by `scripts/register-nmh-dev.ps1`):**
  - Chrome: `HKCU:\Software\Google\Chrome\NativeMessagingHosts\com.hmdm.host`
  - Brave: `HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.hmdm.host`
  - Vivaldi: `HKCU:\Software\Vivaldi\NativeMessagingHosts\com.hmdm.host`
  - Edge: `HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\com.hmdm.host`
  - Opera: `HKCU:\Software\Opera Software\Opera Stable\NativeMessagingHosts\com.hmdm.host`
  - Firefox: `HKCU:\Software\Mozilla\NativeMessagingHosts\com.hmdm.host`

---

## 5. SignPath Foundation — Free OSS Windows Code Signing (`$0`)

Once the HMDM GitHub repository is **Public**, SignPath Foundation offers free Authenticode code signing for eligible open-source projects to reduce Windows SmartScreen warnings.

### Setup Steps
1. The GitHub repository (`https://github.com/Marwangasser1/hmdm`) is **Public** with an OSI-approved **MIT License** (`LICENSE`), clean commit history, and a published **Code Signing Policy** in `README.md`.
2. Apply at `https://signpath.org/apply` (OSS Foundation program) with your repository URL, project description, and build workflow (`.github/workflows/release.yml`).
3. After approval, log in to `https://app.signpath.io/`, create/confirm:
   - Organization (`Organization ID` UUID)
   - Project (`Project Slug`, e.g., `hmdm`)
   - Signing Policy (`Signing Policy Slug`, e.g., `release-signing`)
   - Artifact Configuration matching the `.exe` files uploaded in the `hmdm-unsigned-windows` workflow artifact
   - GitHub Actions trusted CI integration + API token for the CI user
4. In GitHub (**Settings -> Secrets and variables -> Actions**), add these exact entries (already wired into [`.github/workflows/release.yml`](../.github/workflows/release.yml)):

| Type | Name | Value |
| :--- | :--- | :--- |
| **Variable** | `SIGNPATH_ENABLED` | `true` *(leave unset or `false` until SignPath approves)* |
| **Secret** | `SIGNPATH_API_TOKEN` | Token issued by SignPath for your CI user |
| **Variable** | `SIGNPATH_ORGANIZATION_ID` | Your SignPath Organization UUID |
| **Variable** | `SIGNPATH_PROJECT_SLUG` | Your SignPath Project slug |
| **Variable** | `SIGNPATH_SIGNING_POLICY_SLUG` | Your SignPath Signing Policy slug |

5. Push a version tag (`git tag v0.3.0; git push origin v0.3.0`). GitHub Actions will automatically build the NSIS installer, extension ZIPs, Portable ZIP, sign the Windows executables via SignPath, regenerate `dist/SHA256SUMS.txt`, and publish the GitHub Release.
6. Verify locally with `Get-AuthenticodeSignature dist\*.exe` and compare hashes against `dist\SHA256SUMS.txt`.
