<p align="center">
  <img src="apps/desktop/src-tauri/icons/icon.png" width="200" alt="HMDM — Hany Mansi Download Manager" />
</p>

<h1 align="center">HMDM — هاني منسي لإدارة التحميل<br/><sub>Hany Mansi Download Manager</sub></h1>

<p align="center">
  مدير تحميلات مجاني ومفتوح المصدر لنظام Windows (الإصدار المنشور <code>v0.3.0</code> + تحديثات <code>main</code> القادمة) يعمل <strong>عملية واحدة فقط (<code>hmdm.exe</code>)</strong> بدون خوادم خارجية أو تتبع، ويجمع بين واجهة IDM الكلاسيكية الحديثة وأحدث محركات التحميل المفتوحة المصدر مع درع أمان محتوى إلزامي ودعم كامل للعربية (<code>RTL</code>) والإنجليزية (<code>LTR</code>).
</p>

> **ملحوظة قانونية وتقنية:** المشروع مخصص لتحميل الملفات والفيديوهات المتاحة للمستخدم فقط؛ **ولا يدعم أو يتجاوز** أي محتوى محمي بتشفير **DRM** (مثل Netflix أو Shahid VIP أو WatchIt)، ويكشف الحماية مبكرًا ليُظهر رسالة عربية واضحة.

---

## التحميل والتثبيت (Windows) / Download & Install

> **تنبيه مهم:** زر **`Code → Download ZIP`** في GitHub يحمّل **الكود المصدري للمطورين فقط** وليس البرنامج الجاهز للتشغيل. لتجربة البرنامج مباشرة، حمّل من روابط **Releases** الرسمية بالأسفل:

| النسخة | رابط التحميل المباشر (`v0.3.0`) | الوصف |
| :--- | :--- | :--- |
| **المثبّت الرسمي (الموصى به / Recommended Installer)** | [HMDM_0.3.0_x64-setup.exe](https://github.com/Marwangasser1/hmdm/releases/download/v0.3.0/HMDM_0.3.0_x64-setup.exe) | يثبّت بدون صلاحيات مدير (Admin)، ينشئ اختصارات سطح المكتب وقائمة ابدأ تلقائيًا، ويربط تكامل المتصفحات. |
| **النسخة المحمولة (Portable ZIP)** | [HMDM-v0.3.0-windows-x64-portable.zip](https://github.com/Marwangasser1/hmdm/releases/download/v0.3.0/HMDM-v0.3.0-windows-x64-portable.zip) | فك الضغط وشغّل `hmdm.exe` مباشرة بدون تثبيت (يحفظ البيانات بجانب البرنامج). |
| **كل الإصدارات / All Releases** | [GitHub Releases (`latest`)](https://github.com/Marwangasser1/hmdm/releases/latest) | صفحة الإصدار الرسمي وملف البصمات `SHA256SUMS.txt`. |

**ملاحظة Windows SmartScreen:** لأن البرنامج مفتوح المصدر ومجاني بالكامل ولم يُفعَّل بعد توقيع الكود المجاني، قد تظهر رسالة **"Windows protected your PC"**: اضغط **`More info` / `مزيد من المعلومات`** ← ثم **`Run anyway` / `التشغيل على أي حال`**.

---

## صور من البرنامج / Screenshots

### التطبيق الرئيسي والإعدادات
<p align="center">
  <img src="docs/screenshots/app-main-dark.png" width="88%" alt="HMDM Main Window (Dark Theme)" />
</p>

| السرعة والمحرك (`Speed & Engine`) | المتصفح (`Browser`) | عن البرنامج والدعم (`About & Support`) |
| :---: | :---: | :---: |
| <img src="docs/screenshots/app-options-speed.png" alt="Speed & Engine" /> | <img src="docs/screenshots/app-options-browser.png" alt="Browser Tab" /> | <img src="docs/screenshots/app-about-hero.png" alt="About & Support Hero" /> |

### إضافة المتصفح (جودة الفيديو، زر إنستجرام/واتساب المصغّر، والنافذة المنبثقة)
| قائمة الجودة الحية (`▾`) مع التسخين المسبق | سهم إنستجرام/واتساب المصغّر (يتجنب `•••`) | النافذة المنبثقة (الوضع الداكن RTL) |
| :---: | :---: | :---: |
| <img src="docs/screenshots/ext-video-qualities.png" alt="Live Quality Dropdown" /> | <img src="docs/screenshots/ext-minimal-arrow.png" alt="Minimal Story Arrow" /> | <img src="docs/screenshots/ext-popup-dark-ar.png" alt="Extension Popup Dark Arabic RTL" /> |

---

## أبرز المزايا (`v0.3.0` + تحديثات `main` الحديثة)

### 1. الواجهة والتجربة
- **واجهة IDM الكلاسيكية الموحدة** مع زر **التحميل الفوري بضغطة واحدة (`1-Click Instant / No Popups`)** الاختياري.
- **سمات متعددة:** `Warm Daylight` / `Graphite Dark` / `Auto` + وضع الكثافة (`Comfortable` / `Compact`) + خط عربي/إنجليزي مدمج محليًا (`@fontsource/ibm-plex-sans-arabic`).
- **لوحة تفاصيل سفلية قابلة للطي (`Bottom Inspector`):** خريطة الاتصالات والأجزاء (`Connections & Spectral File Map`)، ورسم سرعة لحظي آخر **60 ثانية**، ومعلومات الملف وأدوات التحويل، وإجراءات ما بعد الاكتمال.
- **نافذة مصغّرة عائمة (`Mini Window`):** متابعة سريعة للتحميلات دون إشغال الشاشة.

### 2. محركات التحميل والبروكسي ومعاينة الأرشيف
- **محرك HTTP/HTTPS ديناميكي بـ Rust (`reqwest` + `rustls`):**
  - جدول **Lanes + Time-Bounded Leases + `done_ranges`** (مخطط SQLite `V7`) لكل الملفات من الصغيرة وحتى الضخمة (`10`–`100+` ساعة) مع **اتصالات ديناميكية ذكية تلقائية (`Auto` حتى `32`)** وتقليل تلقائي عند `429`/`403` وحفظ آخر عدد اتصالات مستخدم (`Last download used X connections`).
  - كتابة متناثرة مباشرة على NTFS (**`FSCTL_SET_SPARSE`**) مع إزالة الوسم بعد الاكتمال، ودفعات كتابة تكيفية (`256 KB` / `1 MB` / `2 MB`)، وذاكرة اتصالات لكل موقع (`site_connections`)، وحظر حذف ملفات `.hmdm.part` عند الأخطاء.
- **البروكسي الموحّد و`HTTP/2` الاختياري (`Unified Proxy & Auth + HTTP/2` — جديد على `main`):**
  - أوضاع **`System`** (افتراضي) / **`Direct`** / **`Manual`** (`HTTP` / `HTTPS` / `SOCKS5`) مع تشفير كلمة المرور عبر **Windows DPAPI**، وإخفاء الأسرار تلقائيًا في السجلات ورسائل الخطأ، وقائمة استثناءات **`No Proxy`**، وزر **اختبار الاتصال** مع عرض زمن الاستجابة (`ms`).
  - يغطي كل المحركات: التحميل المباشر، `yt-dlp`، `N_m3u8DL-RE`، `librqbit` (لـ `SOCKS5`)، `Site Grabber`، `Batch Smart Probe`، `ZIP Preview`، وتحميل الأدوات، مع خيار **`HTTP/2 Multiplexing`** (مغلق افتراضيًا للإبقاء على أقصى سرعة `HTTP/1.1` متعدد الاتصالات).
- **معاينة ملفات ZIP عن بُعد (`ZIP Central Directory Preview` — جديد على `main`):**
  - عرض محتويات أرشيفات `.zip` / `ZIP64` الضخمة قبل تحميلها عبر طلبات **`HTTP Range`** صغيرة، وتحميل ملفات محددة انتقائيًا من نافذة **`ZipPreviewModal`** (زر `Preview ZIP Contents` داخل نافذة التحميل) مع حماية من `Zip Slip` و`Zip Bomb` وفحص `CRC32` ودرع الأمان والفلتر البصري ووسم `MOTW` وفحص `Windows Defender`.
- **تجديد الرابط (`Refresh Link`) بتحقق تداخل `64 KB`:** يستكمل التحميلات المنتهية الصلاحية من نفس البايت بدقة دون فقدان التقدم.
- **مدقق حاويات MP4 والصور (`mp4_check`):** فحص صناديق ISO-BMFF (`ftyp`/`moov`/`mdat`) وبصمات الصور لمنع حفظ مقاطع `moof` الناقصة (`0xc00d36c4`) أو صفحات HTML، مع إزالة معاملات `bytestart`/`byteend` على روابط Meta CDN تلقائيًا.
- **BitTorrent / Magnet نقي بـ Rust (`librqbit`):** اختيار الملفات داخل التورنت + **إيقاف الرفع (Seeding) تلقائيًا عند 100%** مفعّل افتراضيًا.
- **بث الفيديو والمنصات:** `yt-dlp` + `Deno ≥ 2.3` + `N_m3u8DL-RE` (`-M format=mp4`) + `FFmpeg` (مُدارة ومُتحقَّق من بصمتها `SHA-256` عبر `tools.json`).
- **أدوات الوسائط (FFmpeg Convert / Compress):** تحويل وضغط مباشر للملفات (MP4 H.264/AAC، MKV Copy، MP3 192k، M4A، ضغط Light/Balanced/WhatsApp).

### 3. الحماية ودرع أمان المحتوى
- **درع أمان المحتوى الإلزامي (`Content Safety Shield` — مفعّل دائمًا بدون زر تعطيل، جديد على `main`):**
  - قاعدة هاشات محلية مضغوطة **`HMSB v2`** (`FNV-1a 64-bit` أوفلاين 100% بدون أي تتبع) تحظر **المحتوى الإباحي (`+18`)** و**المقامرة والرهانات (`Gambling`)** و**البرمجيات الخبيثة والتصيّد (`Malware & Phishing`)** عبر كل محركات التحميل وسلاسل التحويل (`Redirects`) و`yt-dlp` (`age_limit >= 18`) ووسوم `RTA` وروابط `magnet:`.
  - كشف وحظر **الملفات التنفيذية المخادعة** ذات الامتدادات المزدوجة (مثل `video.mp4.exe` و`.scr` و`.pif` و`.hta`) دون المساس ببرامج التثبيت الشرعية.
  - داخل إضافة المتصفح: إخفاء الزر العائم ومنع الالتقاط على الصفحات المحظورة واكتشاف صور **Google SafeSearch** المموهة.
- **مرشّح الأمان البصري المحلي بالذكاء الاصطناعي (`Local Visual AI Filter — ONNX`، جديد على `main`):**
  - فحص محلي 100% على المعالج (`CPU`) للصور المكتملة عبر **`Microsoft ONNX Runtime`** (`load-dynamic`) ونموذج `ViT` مُكمَّم (`onnx-community/nsfw_image_detection-ONNX` بترخيص Apache-2.0 وبصمة `SHA-256` مثبّتة) — **مفعّل افتراضيًا وقابل للإغلاق من `الإعدادات ← الأمان`** ولا تغادر أي صورة جهاز المستخدم.
- **حماية حسابات التواصل (`ACCOUNT_LOCK_SITES`):** نزع الكوكيز والترويسات تلقائيًا قبل `yt-dlp` على Instagram وFacebook وMessenger وLinkedIn وThreads (حتى مع وجود قواعد موقع مخصصة).
- **أمان ويندوز:** تشفير الكوكيز والترويسات المؤقتة وكلمات مرور البروكسي بـ **Windows DPAPI** ومسح المؤقت منها بعد الاكتمال، ووسم **Mark-of-the-Web (`Zone.Identifier`)** لكل ملف مكتمل، وفحص **Windows Defender** غير معطِّل (`MpCmdRun.exe -Scan -ScanType 3`, اختياري).

### 4. الأدوات المتقدمة وإضافة المتصفح
- **مراقب الحافظة الذكي (`Smart Clipboard Monitor` — جديد على `main`، اختياري ومغلق افتراضيًا):**
  - مراقبة خفيفة عبر Win32 (`GetClipboardSequenceNumber`) بدون أي استهلاك أو قراءة للحافظة عند الإغلاق، مع تصفية النصوص والروابط المحلية ودرع الأمان ومنع إعادة الالتقاط عند النسخ من داخل HMDM (`mark_internal_clipboard_copy`) ولافتة غير مزعجة في النافذة الرئيسية.
- **قواعد مخصصة لكل موقع (`Per-Site Custom Rules` — مخطط SQLite `V7`، جديد على `main`):**
  - تخصيص عدد الاتصالات وحد السرعة ومجلد الحفظ والترويسات المخصصة (المشفّرة بـ DPAPI مع احترام حماية `ACCOUNT_LOCK_SITES`) وإخفاء الزر العائم أو تجاوز الالتقاط لكل دومين، مع مزامنة آمنة إلى إضافة المتصفح عبر Native Messaging (`GetSiteRules`) **دون إرسال أي ترويسات أو أسرار**.
- **تحسين ربط المتصفحات (`Browser Linking` — جديد على `main`):**
  - دعم تلقائي لمعرّف إضافة **Microsoft Edge Add-ons** الرسمي (`pcbbdckhbnfgaafjppoladnldnlbfebd`) واشتقاق معرّفات الإضافات المفكوكة تلقائيًا لكل مستخدم ويندوز.
- **أداء الواجهة وسلاسة التحديثات:** جلب خفيف وغير متزامن (`list_downloads_light` + covering index)، وتحديث صفوف فوري (`hmdm://download-upserted`)، وتجميع أحداث التقدم بسرعة `4 Hz`، وزر اختياري `Clear queued (N)` لتنظيف الانتظار القديم بأمان.
- **التحميل المتعدد (`Batch Download`):** أنماط `[001-100]` و`[1-50]` و`[01-20:2]` و`[a-z]` مع **كشف تلقائي للأصفار (`Auto-Padding`)** و**فحص ذكي (`Smart Probe`)** وتبويب لصق قائمة روابط.
- **ساحب الموقع من 4 خطوات (`Site Grabber`):** `URL & Depth` ← `Filters` ← `Select Links` ← `Folder/Queue & Enqueue`، مع استقبال روابط الصفحات المولَّدة بـ **JavaScript** مباشرة من المتصفح.
- **إضافة متصفح موحدة (`MV3`, صفر كود خاص بمنصات مقيَّدة):**
  - قائمة **اختيار الجودة المدمجة (`▾`)** مع **تسخين مسبق في الخلفية (`probe_media` pre-warming)** وتظهر حتى عند استخدام مشغّلات `blob:` MSE القياسية.
  - **زر سهم دائري مصغّر (`minimal_icon`)** عبر **9 عائلات مواقع تواصل ومراسلة** (Instagram, WhatsApp Web, Facebook, Threads, X/Twitter, TikTok, Telegram Web, Pinterest مع تفادي زر `Save`, وReddit) — عنصر Shadow DOM مغلق يثبت داخل الإطار المرئي ولا يطارد الماوس أو يغطي `•••` أو أزرار شريط حالة واتساب، وقراءة سلبية آمنة (`ig_observer.js`) لا تعدّل الطلبات ولا تقرأ الكوكيز، مع إبقاء مواقع الفيديو الطويل على الكبسولة الكاملة الثابتة.
  - ربط **`request_id`** عبر Native Messaging ومهلة استيقاظ **20 ثانية** لتفادي تضارب الردود أو السقوط خارج مجلد `Downloads\HMDM\`.
  - تبويبا **Speed & Engine** و**Browser** مبسّطان من بطاقات واضحة مع قسم `Advanced` / `Technical details` مطوي.
  - **`Alt+Click`** لتجاوز الالتقاط مؤقتًا + الحفاظ على تنزيل ملفات **`blob:` / Service Worker** مباشرة داخل التبويب مع تحقق MP4 قبل الحفظ.
- **التحديث التلقائي المجاني (`$0` Auto-Updater):** فحص هادي بدون أي تتبّع عبر `latest.json` الموقّع بـ Ed25519 على GitHub Releases (يتحقق من التوقيع ويوقف التحميلات النشطة بأمان قبل إعادة التشغيل؛ وفي الوضع المحمول يفتح صفحة الإصدار على GitHub).
- **الوضع المحمول (`Portable Mode`):** وجود ملف `portable.flag` بجانب `hmdm.exe` يحوّل قاعدة البيانات والإعدادات والأدوات إلى `<exe_dir>\data\` للاستخدام من فلاشة USB.

---

## التوزيع المجاني (`$0`)

| المنصة | التكلفة | المسار / الحزمة |
| :--- | :--- | :--- |
| **Microsoft Edge Add-ons** | `$0` | معرّف الإضافة الرسمي: `pcbbdckhbnfgaafjppoladnldnlbfebd` (`dist/hmdm-edge-extension-v0.3.0.zip`) |
| **Firefox Add-ons (AMO)** | `$0` | `dist/hmdm-firefox-extension-v0.3.0.zip` (`hmdm@hanymansi.dev`) |
| **Opera Add-ons** | `$0` | `dist/hmdm-opera-extension-v0.3.0.zip` |
| **Chrome / Brave / Vivaldi** | `$0` | مجلد `%LOCALAPPDATA%\Programs\HMDM\extension\` (وضع المطور ← `Load unpacked`) |
| **WinGet (`Marwangasser1.HMDM`)** | `$0` | ملفات manifest جاهزة في `packaging/winget/` ([docs/WINGET-SUBMISSION.md](./docs/WINGET-SUBMISSION.md)) |
| **Windows Portable ZIP** | `$0` | `dist/HMDM-v0.3.0-windows-x64-portable.zip` + `SHA256SUMS.txt` |
| **توقيع الكود (SignPath Foundation)** | `$0` | مُجهّز داخل [release.yml](./.github/workflows/release.yml) عبر `SIGNPATH_ENABLED=true` لإعادة التقديم بعد نمو المجتمع |

راجع دليل النشر الكامل في [docs/STORE-SUBMISSION-FREE.md](./docs/STORE-SUBMISSION-FREE.md) ودليل WinGet في [docs/WINGET-SUBMISSION.md](./docs/WINGET-SUBMISSION.md) وسياسة الخصوصية في [PRIVACY.md](./PRIVACY.md).

---

## Code Signing Policy / سياسة توقيع الكود

- **License:** HMDM is 100% open-source under the [MIT License](./LICENSE) (`$0` distribution policy).
- **Privacy:** Zero telemetry, analytics, or remote servers — see [PRIVACY.md](./PRIVACY.md).
- **Build Pipeline:** All official Windows releases are built transparently from this public repository by GitHub Actions ([`.github/workflows/release.yml`](./.github/workflows/release.yml)), producing `HMDM` NSIS installer, `Portable ZIP`, browser extension packages, signed updater manifests (`latest.json` + `.sig`), and `SHA256SUMS.txt`.
- **Current Signing Status:** Official binaries are **currently unsigned** while the project builds broader public community adoption to reapply for free open-source code signing through [SignPath Foundation](https://signpath.org/) (the release workflow remains pre-wired behind `SIGNPATH_ENABLED=true`). In the meantime, verify release integrity with `SHA256SUMS.txt` and Ed25519-signed `latest.json`, and click **`More info` → `Run anyway`** on Windows SmartScreen.
- **Signing Scope:** First-party HMDM Windows executables (`hmdm.exe`, `hmdm-nmh.exe`, and the NSIS installer). Third-party helper tools fetched optionally at runtime (`yt-dlp`, `Deno`, `N_m3u8DL-RE`, `FFmpeg`, and optional local ONNX Runtime / model) are verified by pinned SHA-256 hashes.
- **Committers & Approvers:** [`@Marwangasser1`](https://github.com/Marwangasser1) (maintainer and sole signing approver).

---

## دعم المشروع / Support HMDM

إذا ساعدك **HMDM** وتريد دعم استمرار التطوير المجاني ومفتوح المصدر:

- **International (USDT — BSC / BEP20 Network ONLY; do NOT send on opBNB):**  
  `0x8ae68fa5c840e90503f6b8c1f81ad4a45db91cfc`
- **Egypt (InstaPay):**  
  `marwangassermohamed@instapay`

> تأكد عند التحويل بعملة **USDT** من اختيار شبكة **BSC (BEP20)** فقط؛ **لا تُرسل عبر شبكة opBNB** لتجنب ضياع الأموال.

---

## Documentation & Governance Index

| الملف | المحتوى |
| :--- | :--- |
| [PRIVACY.md](./PRIVACY.md) | سياسة الخصوصية (EN + AR) متوافقة مع متاجر الإضافات |
| [docs/STORE-SUBMISSION-FREE.md](./docs/STORE-SUBMISSION-FREE.md) | دليل النشر المجاني `$0` (Edge / Firefox / Opera / Chrome unpacked / SignPath) |
| [docs/WINGET-SUBMISSION.md](./docs/WINGET-SUBMISSION.md) | دليل نشر وتحديث حزمة `WinGet` (`Marwangasser1.HMDM`) مجانًا |
| [docs/v0.3-roadmap.md](./docs/v0.3-roadmap.md) | خارطة طريق `v0.3.0` ومراجعة مشاكل المنافسين |
| [docs/adr/](./docs/adr) | سجلات القرارات المعمارية (`ADR-001` إلى `ADR-006`) |
| [docs/TASKS.md](./docs/TASKS.md) | قائمة المهام التنفيذية التفصيلية |
| [scripts/verify.ps1](./scripts/verify.ps1) | سكريبت التحقق الموحد قبل أي تسليم |
| [01-idm-complete-features.md](./docs/01-idm-complete-features.md) | جرد شامل لكل مميزات IDM وأسلوب التنفيذ |
| [02-tech-stack-and-tools-research.md](./docs/02-tech-stack-and-tools-research.md) | بحث اختيار التقنيات (`Rust + Tauri v2 + Svelte 5`) |
| [03-master-plan-and-architecture.md](./docs/03-master-plan-and-architecture.md) | المخطط المعماري الكامل وهيكل الـ Monorepo |
| [architecture-diagram.html](./docs/architecture-diagram.html) | صفحة العرض لمخطط المعمارية النهائي |

---

## Architecture Snapshot

- **Single App Process (`hmdm.exe`, `com.hmdm.app`):** Rust + Tauri v2 (`WebView2`) + Svelte 5 + Tailwind CSS + SQLite (`WAL` + `rusqlite_migration`, **Schema V7**).
- **IPC Bridge:** MV3 Extension (persistent `connectNative` port, `GetSiteRules` sync without secrets) ⇄ `hmdm-nmh.exe` (`com.hmdm.host`, `CREATE_BREAKAWAY_FROM_JOB`) ⇄ Windows Named Pipe (`\\.\pipe\hmdm-ipc-<SID>`) ⇄ `hmdm.exe`.
- **Engines & Safety:** Custom Rust HTTP (`reqwest` + `rustls` + `rustls-platform-verifier` + optional `http2`/`socks`), pure-Rust BitTorrent (`librqbit`), `N_m3u8DL-RE` + `FFmpeg` (HLS/DASH), `yt-dlp` + `Deno ≥ 2.3` + `FFmpeg` (video platforms), always-on `HMSB v2` Content Safety Shield, and optional offline ONNX Visual Filter (`ort` `load-dynamic`).
- **Local Scripts:**
  - `powershell -ExecutionPolicy Bypass -File scripts/install-local.ps1` — builds, installs binaries, mirrors unpacked extension to `%LOCALAPPDATA%\Programs\HMDM\extension\`, registers NMH for Chrome/Edge/Brave/Vivaldi/Opera/Firefox.
  - `powershell -ExecutionPolicy Bypass -File scripts/pack-portable.ps1` — creates `dist/HMDM-v0.3.0-windows-x64-portable.zip` and `dist/SHA256SUMS.txt`.
  - `powershell -ExecutionPolicy Bypass -File scripts/build-safety-blocklist.ps1` — builds/merges `HMSB v2` safety hashes (`Adult +18`, `Gambling`, `Malware/Phishing`) into `crates/core-engine/data/safety_hashes.bin`.
  - `powershell -ExecutionPolicy Bypass -File scripts/generate-winget-manifests.ps1` — generates `Marwangasser1.HMDM` WinGet YAML manifests from a release installer & `SHA256SUMS.txt`.
  - `powershell -ExecutionPolicy Bypass -File scripts/verify.ps1` — full repository verification gate.
