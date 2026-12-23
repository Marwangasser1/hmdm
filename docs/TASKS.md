# HMDM — Execution Checklist (`docs/TASKS.md`)

> اتبع القاعدة: كل موديول منطقي يبدأ بـ **Test بيفشل (`test-driven-development`)**، وأي مشكلة Windows/IPC تتبع **`systematic-debugging`**، وقبل قفل أي مهمة نشغّل **`scripts/verify.ps1`**.

---

## Phase 0 — Skeleton & IPC Round-Trip (~1 Week)
- [x] **0.1 Toolchain Setup:** تثبيت `rustup` (MSVC target `1.100.1`) + تفعيل VS 2019 C++ Build Tools (`14.29.30133`) وWindows SDK (`10.0.19041.0`); التحقق من `cargo` و`bun` و`node`.
- [x] **0.2 Monorepo Workspace:** إنشاء `Cargo.toml` workspace (`crates/core-engine`, `crates/nmh-bridge`, `apps/desktop/src-tauri`) + `apps/desktop` (Tauri v2 + Svelte 5 + Tailwind CSS v4) مع حماية التدمير بعد 60s ومنع التكرار.
- [x] **0.3 `tools.json` & Tools Manager (TDD):** كتابة محمل أدوات (`yt-dlp` onedir zip, `Deno >= 2.3`, `N_m3u8DL-RE`, `FFmpeg`) إلى `%LOCALAPPDATA%\HMDM\tools\<name>\<version>\` مع `reqwest` + `rustls-platform-verifier` + التحقق من SHA-256 قبل فك الضغط وقبل التشغيل.
- [x] **0.4 Named Pipe & `hmdm-nmh.exe` (TDD):** بناء جسر `stdio <-> \\.\pipe\hmdm-ipc-<SID>` بـ `FILE_FLAG_FIRST_PIPE_INSTANCE` + `PIPE_REJECT_REMOTE_CLIENTS` + `CREATE_BREAKAWAY_FROM_JOB` واختبار `breakaway_e2e` الحقيقي لإيقاظ التطبيق وبقائه حيًا بعد غلق Job Object.
- [ ] **0.5 CI & Signing Prep:**
  - [x] إعداد GitHub Actions ([ci.yml](../.github/workflows/ci.yml) على `windows-latest` يشغّل `verify.ps1` + بناء `hmdm` و`nmh-bridge`).
  - [ ] خطوة يدوية خارجية: تسجيل حساب المطور المجاني على **Edge Add-ons** و**Firefox AMO** و**Opera Add-ons** ورفع حزم `v0.3.0` الجاهزة (`dist/hmdm-edge-extension-v0.3.0.zip`, `dist/hmdm-firefox-extension-v0.3.0.zip`, `dist/hmdm-opera-extension-v0.3.0.zip`) حسب دليل [STORE-SUBMISSION-FREE.md](./STORE-SUBMISSION-FREE.md) لتثبيت `Edge Extension ID`، بجانب التقديم على **SignPath Foundation**.
- [x] **Exit Check:** اجتياز اختبار `breakaway_e2e` واختبار الإيقاظ الحي (`hmdm-nmh.exe` يوقظ `hmdm.exe` ويستقبل رد `Ack` ويبقى `hmdm.exe` حيًا بعد انتهاء `hmdm-nmh.exe`)؛ وجاهز للتجربة اليدوية في Chrome/Edge عبر `scripts/register-nmh-dev.ps1`.

---

## MVP v0.1 — "نسخة الجد" (Grandpa Release)
- [x] **1.1 Security & Sanitization Library (TDD + Golden Fixtures in `tests/fixtures/`):**
  - [x] فلتر URLs (`http`/`https` فقط)، بناء مصفوفة معاملات بـ `--` قبل الرابط (اختبارات حقن مثل `--exec=calc.exe`).
  - [x] تنظيف الأسماء العربية: حذف أحرف Bidi (`U+200E/F`, `U+202A–202E`, `U+2066–2069`), فك RFC 5987, تطبيع NFC، حظر الأسماء المحجوزة (`CON`, `NUL`...), قصر الاسم `<= 150` والمسار الكامل `< 240`.
  - [x] تشفير `headers_json` بـ Windows **DPAPI** (`CryptProtectData`) وحجب الكوكيز من اللوجات.
  - [x] دالة **Mark-of-the-Web** عبر `:Zone.Identifier` (`ZoneId=3` + تنظيف `HostUrl`/`ReferrerUrl`).
- [x] **1.2 SQLite WAL + Migrations:** إعداد `rusqlite` (`bundled`) + `rusqlite_migration` لجداول `downloads`, `segments`, `streams`, `tool_versions`, `settings`, `categories`, `queues` مع تشفير DPAPI ومسح الأسرار عند الاكتمال وربطها بتطبيق سطح المكتب.
- [x] **1.3 Sidecar Runners & Windows Job Objects:**
  - [x] تغليف كل Job بـ `KILL_ON_JOB_CLOSE` + `CREATE_NO_WINDOW` (`job_object.rs`).
  - [x] **`yt-dlp` + `Deno`:** صيغ متعددة (`FormatPreset`: MP4 720p/1080p/Best/480p، MKV/WebM، صوت فقط MP3/M4A/Opus)، تمرير `cookies.txt` مؤقت فقط عند age-gate، سياسة التحديث اليومي وعند الفشل (stable -> nightly)، تحليل `--newline --progress-template` JSON + كشف DRM (Golden fixtures).
  - [x] **`N_m3u8DL-RE` + `FFmpeg`:** تمرير Headers والترجمة `.vtt`/`.srt` وتفضيل الصوت العربي (`--select-audio` / `--select-subtitle`)، واختبارات Golden fixtures لمخرجات CLI.
- [x] **1.4 Custom Rust HTTP Engine (v0.1 Static Segments):**
  - [x] فحص بـ `GET Range: bytes=0-` (الاحتفاظ بالاتصال كـ Segment 1)، `reqwest` + `rustls-platform-verifier` + `ring`.
  - [x] `N` شرائح ثابتة + `FlushFileBuffers` قبل Commit SQLite (كل 2–5s) + إعادة تحميل آخر 64 KB عند Resume + تحقق `ETag`/`Last-Modified` + Backoff على `429/503`.
  - [x] فحص المساحة الحرة (`GetDiskFreeSpaceExW`: `1.05x` مباشر، `2x` HLS/`yt-dlp`) + منع `> 4 GB` على FAT32 + `SetThreadExecutionState` لمنع السكون.
- [x] **1.5 MV3 Browser Extension (Chrome + Edge):**
  - [x] `storage.session` ring buffer لـ `tabId`/`frameId` + `webRequest.onBeforeSendHeaders` (`extraHeaders`) + `cookies.getAll(partitionKey)`.
  - [x] `content.js` (`all_frames: true`): زر Shadow DOM + Popover API (`popover="manual"`) + إعادة الربط في Fullscreen + ربط `<video src="blob:">` + **Toolbar Badge** كبديل دائم.
  - [x] تصفية إعلانات pre-roll (`.m3u8` > 5 دقائق يفوز) + كشف **DRM** برسالة عربية واضحة + كشف الترجمات `.vtt`/`.srt`.
- [x] **1.6 Desktop UI (Svelte 5 + Tailwind) & Installer:**
  - [x] **Tray + Lifecycle:** `prevent_exit()`, تدمير النافذة المخفية بعد 60s, ضغط الأحداث `4–10 Hz` عبر `Channel` (`200ms` / 5 Hz).
  - [x] **Unified IDM Classic Workspace:** شريط أدوات IDM بأيقونات SVG، شجرة التصنيفات، جدول التحميلات بشريط الأجزاء المقسّم، ثيمات **Warm Daylight / Graphite Dark / Auto**، ومحول لغة `EN (LTR)` / `العربية (RTL)`.
  - [x] **1-Click Instant Download Setting:** خيار إعدادات للتحميل الفوري بضغطة واحدة بدون نوافذ (مع إشعار Windows Toast `"افتح الفيديو"` وزر **"نسخ تقرير تشخيصي"**).
  - [x] **NSIS Per-User Installer Hooks (`hooks.nsh`):** تسجيل `HKCU` Native Messaging + قالب External Extension + Autostart `--minimized` بدون Admin *(توقيع `Tauri Updater` يُفعّل مع مفاتيح النشر في `0.5`)*.
- [x] **Exit Check:** الجد يحمل فيديو YouTube وفيديو Facebook وحلقة HLS بضغطة واحدة، والملفات تعمل بالصوت والصورة على مشغل Windows الافتراضي.

---

## v0.2 — Power Acceleration & IDM Popups
- [x] **2.1 Dynamic In-Half Splitting + `FSCTL_SET_SPARSE`** في محرك Rust (open-ended ranges).
- [x] **2.2 Popup Host & Classic Dialogs:** نافذة `Download File Info` (مع حجم `"تقريبي"` لـ HLS)، نافذة `Progress Popup Host` موحدة بشريط الأجزاء الملون (وخيار حد أقصى 3 نوافذ)، ونافذة `Download Complete`.
- [x] **2.3 Auto-Categorization & Naming:** مجلدات `Video`, `Compressed`, `Documents`, `Music`, `Programs` + تفادي تكرار الأسماء `(1)`, `(2)`.
- [x] **2.4 Browser Download Interception:** `chrome.downloads.onCreated` (تجاهل `< 1–2 MB` و`blob:`/`data:` وPOST-form؛ التراجع للمتصفح عند فشل 5s).
- **2.5 Multi-Audio / Subtitle Picker & Edge Store:**
  - [x] Multi-Audio / Subtitle Picker في الوضع القياسي.
  - [ ] اعتماد ونشر الإضافة رسميًا على **Edge Add-ons**.

---

## v1.0 — Full IDM Parity (90%+)
- [x] **3.1 Queues & Scheduler:** طوابير متعددة + حد التزامن + جدولة زمنية + Shutdown / Sleep / Hibernate / Exit عند الانتهاء.
- [x] **3.2 Speed Limiter:** Token-bucket limiter عام ولكل مهمة.
- [x] **3.3 Refresh Expired Address:** إعادة فتح `page_url` والتقاط رابط/manifest جديد لاستكمال `.hmdm.part`.
- [ ] **3.4 Proxy & Auth:** HTTP / HTTPS / SOCKS5 + Auth لكل المحركات.
- **3.5 Batch, Themes & Distribution:**
  - [x] Batch Wildcards (`[01-20]`) + Modern Light/Dark Theme.
  - [ ] Smart Clipboard Monitor + Firefox (AMO) + `winget` Manifest.

---

## v2.0 — Differentiators
- [ ] **4.1 Optional TLS Impersonation Flag** (feature-gated) + HTTP/2 multiplexed segments.
- **4.2 ZIP Preview & Site Grabber:**
  - [x] **"تحميل كل روابط الصفحة"** (بديل Site Grabber).
  - [ ] ZIP Central Directory Preview.
- **4.3 Custom Rules, Portable Mode & ARM64:**
  - [x] Portable Mode (`portable.flag`).
  - [ ] Per-site Custom Rules + Windows ARM64 Build.
