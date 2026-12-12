# 03 — HMDM Master Plan & Final Approved Architecture (v2 — Post-Opus 5.5 Review)

هذا هو المخطط النهائي المعتمد لمشروع **HMDM** بعد المراجعة المعمارية الشاملة من **Claude Opus 5.5 (medium)** ([04-opus-review.md](./04-opus-review.md)).

---

## 1. Final Locked Technology Stack ("نربط إيه بإيه")

| المكون | الاختيار النهائي المعتمد | السبب |
| :--- | :--- | :--- |
| **التطبيق الرئيسي (Single Process)** | **`hmdm.exe`** (`Rust` + `Tauri v2` + `Svelte 5` + `Tailwind CSS`) | عملية واحدة تدير الـ Tray، النوافذ عند الطلب، الـ `tokio` runtime، والـ `core-engine` بدون تعقيد عمليات منفصلة |
| **محرك HTTP المباشر** | **Custom Rust Engine** على **`reqwest` + `rustls` + `rustls-platform-verifier`** | بدون `wreq`/BoringSSL (لتجنب تعقيد build CMake/NASM/LLVM)، وبدون `aria2c`؛ يدعم شهادات Windows المحلية (Kaspersky/ESET) |
| **محرك المنصات (YouTube/FB/TikTok)** | **`yt-dlp`** + **`Deno ≥ 2.3`** + **`FFmpeg`** (تحديث ذاتي يومي + عند الفشل) | `Deno` هو الـ Runtime الافتراضي لـ 2026 EJS؛ تفضيل onedir zip وتحديث مُدار عبر التطبيق بتحقق SHA-256 |
| **محرك الأفلام (`.m3u8` / `.mpd`)** | **`N_m3u8DL-RE`** (نسخة مثبّتة لكل إصدار) + **`FFmpeg`** | أسرع وأقوى محرك بث HLS/DASH مع تمرير `Referer` + `Cookie` + اختيار الصوت العربي والترجمة |
| **قاعدة البيانات** | **SQLite (WAL mode)** عبر **`rusqlite` (bundled)** + **`rusqlite_migration`** | تخزين المهام، الشرائح، المسارات، وتحديث الـ schema بأمان |
| **جسر المتصفح** | **`hmdm-nmh.exe`** (~500 KB Rust) ⇄ **Windows Named Pipe** (`\\.\pipe\hmdm-ipc-<SID>`) | قناة آمنة محصورة بالمستخدم الحالي (`DACL` + `PIPE_REJECT_REMOTE_CLIENTS` + `CREATE_BREAKAWAY_FROM_JOB`) |
| **إضافة المتصفح** | **كود واحد MV3** (`Chrome` + `Edge` في MVP، و`Firefox AMO` في v1.0) | منشورة على **Edge Add-ons** (مجانًا) و**Chrome Web Store** ($5) بدون أي إشارة لـ YouTube داخل الإضافة، مع مفتاح ثابت + `chrome.storage.session` |
| **المثبت والتحديثات** | **Tauri Per-User NSIS Installer + Tauri Updater** (منذ MVP v0.1) | يسجل `NativeMessagingHosts` ورابط المتجر في `HKCU` بدون صلاحيات Admin ويثبت التطبيق للجد بضغطة واحدة |

---

## 2. Final Decisions Summary: Keep / Remove / Add (نتائج المراجعة)

### أ) إيه اللي سبناه (Keep)
- الاعتماد على Sidecars المختصة (`yt-dlp`, `N_m3u8DL-RE`, `FFmpeg`) دون إعادة اختراعها.
- منع فك تشفير كوكيز Chrome من القرص تمامًا؛ الالتقاط يتم فقط من داخل المتصفح.
- `Native Messaging` + `Named Pipe` بدل منفذ HTTP مفتوح + ملف `hmdm-nmh.exe` منفصل صغير يوقظ التطبيق عند إغلاقه.
- حقن زر الفيديو في كل الـ `iframes` (`all_frames: true`) داخل Shadow DOM مع ربط `frameId`.
- التحقق من `ETag`/`Last-Modified`، تصنيف الأخطاء (`404/410` دائم، `403` يحتاج تحديث رابط)، والتهدئة الذكية عند `429/503`.
- عدم دعم DRM صراحةً + اعتبار **وضع كبار السن (Senior Mode)** منتجًا رئيسيًا وليس مجرد لون.

### ب) إيه اللي مسحناه أو أجّلناه (Remove / Defer)
- **تم الحذف نهائيًا:** `wreq` / BoringSSL، `aria2c`، `Bun` كـ JS runtime (مهجور في `yt-dlp`)، فصل الـ Daemon عن الواجهة، `MpCmdRun` (استُبدل بـ `IAttachmentExecute`/MOTW)، التحديث العشوائي في المكان `yt-dlp -U`، التحديث التلقائي لـ `N_m3u8DL-RE`، و`Site Grabber` + `MMS/FTP`.
- **تم التأجيل لما بعد MVP v0.1:**
  - `Dynamic Splitting` ← إلى **v0.2** (Static Segments تحقق ~95% من السرعة أولاً).
  - نوافذ `File Info` و`Progress Popup` و`Complete` الكلاسيكية ← إلى **v0.2** (باستخدام نافذة **Popup Host** واحدة قابلة لإعادة الاستخدام بدل فتح 5 WebViews).
  - `Refresh Expired Address`، و`Queues/Scheduler`، و`Speed Limiter`، و`Proxy/Auth`، و`Batch Wildcards`، و`Clipboard Monitor`، و`Firefox (AMO)`، و`Modern Theme` ← إلى **v1.0**.
  - `Floating Drop Target` و`ZIP Preview` ← إلى **v2.0** (أو حذف).
- **تم التثبيت بدون تردد:** `Svelte 5` للواجهة (إلغاء الحيرة مع React)، وسمات **Classic + Senior فقط** في الـ MVP، وحفظ تقدم SQLite كل `2–5 ثوانٍ` بعد `FlushFileBuffers` بدل كل 500ms.

### ج) إيه اللي ضفناه (Critical Additions & Blind Spots)
1. **حماية حتمية في MVP:**
   - منع **Argument Injection** (`--` قبل الرابط + السماح بـ `http`/`https` فقط + مصفوفة معاملات).
   - تنظيف أسماء الملفات العربية من أحرف **Bidi Spoofing** (`U+200E/F`, `U+202A–202E`, `U+2066–2069`) والرموز المحجوزة وتقييد المسار `< 240` حرف.
   - تشفير `headers_json` في SQLite بـ **Windows DPAPI (`CryptProtectData`)** أو مسحه فور الاكتمال وحجبه في اللوجات.
   - وضع علامة **Mark-of-the-Web (`IAttachmentExecute::Save` / `Zone.Identifier`)** على كل ملف مكتمل.
2. **ثبات الإضافة والـ Native Messaging:**
   - حفظ خريطة الطلبات داخل **`chrome.storage.session`** (لمنع ضياعها عند نوم Service Worker كل 30 ثانية).
   - استخدام `connectNative` مستمر مع `CREATE_BREAKAWAY_FROM_JOB` عند تشغيل `hmdm.exe`.
   - رسم الزر باستخدام **Popover API (`popover="manual"`)** + إعادة الربط في Fullscreen + أيقونة Badge في شريط المتصفح كبديل مضمون.
   - تصفية إعلانات قبل الفيلم (فحص طول `.m3u8` > 5 دقائق)، كشف **DRM** مبكرًا برسالة عربية واضحة، ودعم الترجمة الخارجية `.vtt`/`.srt` والصوت العربي في `N_m3u8DL-RE`.
   - نشر الإضافة في المتجر مبكرًا وتثبيتها تلقائيًا عبر `External Extension` Registry في المثبّت (مع إبقاء Unpacked للتطوير فقط).
3. **إضافات حاسمة لتجربة الراجل الكبير:**
   - **توافق الكوديك:** إعداد Senior الافتراضي `H.264 + AAC (720p MP4)` لضمان التشغيل على اللابتوبات القديمة والتلفزيون وWhatsApp.
   - **منع سكون الجهاز أثناء التحميل:** `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)`.
   - **فحص المساحة الحرة (`GetDiskFreeSpaceExW`):** `1.05×` للمباشر و**`2×` لـ HLS/DASH/yt-dlp** + منع تجاوز 4 GB على FAT32 + استخدام `FSCTL_SET_SPARSE` على NTFS.
   - **إدارة دورة حياة نوافذ WebView2:** Tray صامت (~8–15 MB)، وتدمير النافذة الرئيسية تلقائيًا بعد 60 ثانية من الإخفاء؛ ووضع Senior لا يفتح Popups على الديسكتوب بل يستخدم Badge المتصفح + إشعار Windows Toast بزر `"افتح الفيديو"`.
   - **معالج تشغيل أولي بالعربي** + **زر "نسخ تقرير تشخيصي"** للدعم عن بُعد + **المثبت والـ Auto-Updater داخل MVP v0.1**.

---

## 3. Proposed Monorepo Structure

```text
hmdm/
├── README.md
├── docs/
│   ├── 01-idm-complete-features.md
│   ├── 02-tech-stack-and-tools-research.md
│   ├── 03-master-plan-and-architecture.md
│   ├── 04-opus-review.md
│   └── architecture-diagram.html
├── apps/
│   └── desktop/                           # Tauri v2 (hmdm.exe) + Svelte 5 + Tailwind CSS
│       ├── src/                           # Classic UI + Senior Cards + Tray/Toast actions
│       └── src-tauri/                     # Tauri host, Tray, Named Pipe server, NSIS & Updater config
├── crates/
│   ├── core-engine/                       # Pure Rust: Smart Router, Job Manager, HTTP Engine (reqwest+rustls),
│   │                                      # Sidecar Job-Object Runner, Tools Manager, SQLite WAL + Migrations
│   └── nmh-bridge/                        # hmdm-nmh.exe (~500 KB): stdio JSON <-> Named Pipe + Job Breakaway
└── extensions/
    └── browser-mv3/                       # Single MV3 Extension (Chrome + Edge first; Firefox AMO in v1.0)
        ├── manifest.json                  # Fixed store public key + permissions
        ├── background.js                  # webRequest + cookies.getAll(partitionKey) + storage.session + NMH port
        └── content.js                     # all_frames Popover API Shadow DOM button
```

---

## 4. SQLite Database Schema (Final v2)

- `downloads`: `id`, `url`, `final_url`, `page_url`, `source_kind` (`direct | hls | dash | platform`), `title`, `filename`, `save_path`, `category_id`, `queue_id`, `priority`, `status`, `total_bytes`, `expected_size_estimated`, `downloaded_bytes`, `etag`, `last_modified`, `supports_range`, `headers_dpapi_blob`, `attempts`, `error_code`, `error_message`, `created_at`, `completed_at`.
- `segments`: `id`, `download_id`, `segment_index`, `start_byte`, `end_byte`, `downloaded_bytes`, `state`.
- `streams` (variants): `id`, `download_id`, `stream_type` (`video | audio | subtitle`), `label`, `language`, `resolution`, `bandwidth`, `url`, `selected`.
- `queues`: `id`, `name`, `max_concurrent`, `schedule_enabled`, `start_time`, `stop_time`, `post_action`.
- `categories`: `id`, `name`, `extensions_csv`, `default_dir`.
- `tool_versions`: `tool_name`, `version`, `sha256`, `install_path`, `installed_at`, `is_active`.
- `settings`: Key-Value JSON store with schema migrations via `rusqlite_migration`.

---

## 5. Smart Routing Decision Rules

1. **بث `.m3u8` أو `.mpd` ملتقط (بعد تصفية إعلانات ما قبل الفيديو):** ← `N_m3u8DL-RE` + `FFmpeg` (مع فحص DRM مسبقًا وتمرير الـ Headers + الصوت العربي + الترجمة).
2. **رابط صفحة على قائمة المنصات (`YouTube`, `Facebook`, `TikTok`, `Instagram`, `X`, `Vimeo`):** ← `yt-dlp` + `Deno` + `FFmpeg` (بإعداد `H.264 720p MP4` في وضع Senior).
3. **رابط ملف أو فيديو مباشر:** ← **Rust HTTP Engine** (مع `GET Range: bytes=0-` probe والاحتفاظ بالاتصال للشريحة الأولى).
4. **إذا واجه محرك Rust خطأ `403` أو تحدي Cloudflare:** ← محاولة تلقائية عبر `yt-dlp --impersonate` قبل التحويل إلى حالة `Needs Refresh`.

---

## 6. Final Phased Roadmap

| المرحلة | النطاق الأساسي | معيار الاكتمال (Exit Criterion) |
| :--- | :--- | :--- |
| **Phase 0 — Skeleton (~1 wk)** | تثبيت `rustup` + VS Build Tools؛ هيكل Tauri v2 + Svelte 5؛ CI على GitHub Actions + التقديم لـ SignPath؛ `Tools Manager` + `tools.json`؛ اختبار Round-trip بين الإضافة و`nmh` و`hmdm.exe` مع `CREATE_BREAKAWAY_FROM_JOB` | زر المتصفح يفتح/يكلم `hmdm.exe` ويبقى التطبيق حيًا بعد إغلاق المتصفح |
| **MVP v0.1 — "نسخة الجد" (Grandpa Release)** | إضافة Chrome/Edge (مع التقديم للمتاجر)، زر Popover + Badge، Sniffer + `storage.session`، كشف DRM وتصفية الإعلانات، Routing لـ `yt-dlp+Deno` (بـ H.264 720p) و`N_m3u8DL-RE` وRust Static Segments، Job Objects، حماية `--` وBidi وMOTW ومنع السكون وفحص المساحة، واجهة Senior + جدول Classic + Tray + Toasts، تحديث يومي لـ `yt-dlp` + Tauri Updater + **مثبت NSIS للمستخدم** + معالج عربي + زر تقرير تشخيصي | مستخدم غير تقني يحمّل فيديو YouTube وفيديو Facebook وحلقة فيلم HLS بضغطة واحدة، وتعمل جميعها على مشغل Windows الافتراضي |
| **v0.2 — Power Acceleration & Popups** | Dynamic In-Half Splitting + `FSCTL_SET_SPARSE`؛ نافذة **Popup Host** موحدة بشريط الأجزاء؛ نافذة `File Info` و`Complete`؛ التصنيفات التلقائية؛ التقاط تحميلات المتصفح مع التراجع للمتصفح؛ اختيار الصوت/الترجمة؛ اعتماد الإضافة على المتاجر | المستخدم الكلاسيكي يستغني عن IDM في التحميلات الفردية |
| **v1.0 — Full IDM Parity** | Queues & Scheduler + Post-Action (إغلاق/سكون الجهاز)؛ Speed Limiter (Token Bucket)؛ Refresh Expired Address؛ Proxy & Auth لكل المحركات؛ Batch Wildcards؛ Clipboard Monitor؛ دعم Firefox (AMO)؛ حزمة `winget`؛ المظهر الحديث (Modern Theme) | تغطية 90%+ من استخدام IDM اليومي |
| **v2.0 — Differentiators** | ميزة TLS impersonation اختيارية؛ HTTP/2 multiplexed segments؛ معاينة ZIP؛ تحميل كل روابط الصفحة؛ قواعد مخصصة لكل موقع؛ الوضع المحمول (Portable)؛ ARM64 | تفوق واضح ومزايا إضافية تتجاوز IDM |

---

## 7. Final Simplified Architecture Diagram (Mermaid)

```mermaid
flowchart TB
    classDef browser fill:#dbeafe,stroke:#2563eb,stroke-width:2px,color:#0f172a
    classDef bridge fill:#ede9fe,stroke:#7c3aed,stroke-width:2px,color:#0f172a
    classDef core fill:#fef3c7,stroke:#d97706,stroke-width:2px,color:#0f172a
    classDef engine fill:#d1fae5,stroke:#059669,stroke-width:2px,color:#0f172a
    classDef ui fill:#fce7f3,stroke:#db2777,stroke-width:2px,color:#0f172a
    classDef ext fill:#f1f5f9,stroke:#64748b,stroke-width:2px,color:#0f172a

    subgraph B["1. Browser (Chrome / Edge / Firefox v1.0)"]
        BTN["Video Button (Popover API) + Badge"]:::browser
        SW["Service Worker: Sniffer + storage.session"]:::browser
    end

    NMH["2. Bridge: hmdm-nmh.exe -> Named Pipe"]:::bridge

    subgraph APP["3. hmdm.exe (Single Rust + Tauri v2 Process)"]
        ROUTER["Smart Router + Job Manager"]:::core
        DB[("SQLite WAL + DPAPI Secrets")]:::core
        HTTP["Rust HTTP Engine (reqwest + rustls)"]:::engine
        UI["Tray + Classic UI / Senior Cards + Toasts"]:::ui
    end

    subgraph SIDE["4. Isolated Sidecars (Windows Job Object)"]
        HLS["N_m3u8DL-RE (HLS/DASH)"]:::engine
        YTD["yt-dlp + Deno (Platforms)"]:::engine
        FF["FFmpeg (Muxing & MP3)"]:::engine
    end

    GH["GitHub Releases (Signed SHA-256)"]:::ext
    DISK["Downloads Folder + Mark-of-the-Web"]:::ext

    BTN --> SW
    SW -->|"Native Messaging"| NMH
    NMH -->|"Wake + IPC"| ROUTER
    ROUTER <--> DB
    ROUTER <-->|"4-10 Hz Events"| UI
    ROUTER -->|"Direct Files"| HTTP
    ROUTER -->|"m3u8 / mpd"| HLS
    ROUTER -->|"YouTube / FB / Social"| YTD
    HLS --> FF
    YTD --> FF
    HTTP --> DISK
    FF --> DISK
    GH -.->|"Auto Tool & App Updates"| SIDE
```
