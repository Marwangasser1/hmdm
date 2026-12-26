<p align="center">
  <img src="apps/desktop/src-tauri/icons/icon.png" width="200" alt="HMDM — Hany Mansi Download Manager" />
</p>

<h1 align="center">HMDM — هاني منسي لإدارة التحميل<br/><sub>Hany Mansi Download Manager</sub></h1>

<p align="center">
  مدير تحميلات مجاني ومفتوح المصدر لنظام Windows (<code>v0.3.0</code>) يعمل <strong>عملية واحدة فقط (<code>hmdm.exe</code>)</strong> بدون خوادم خارجية أو تتبع، ويجمع بين واجهة IDM الكلاسيكية الحديثة وأحدث محركات التحميل المفتوحة المصدر مع دعم كامل للعربية (<code>RTL</code>) والإنجليزية (<code>LTR</code>).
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

## أبرز مزايا الإصدار `v0.3.0`

### 1. الواجهة والتجربة
- **واجهة IDM الكلاسيكية الموحدة** مع زر **التحميل الفوري بضغطة واحدة (`1-Click Instant / No Popups`)** الاختياري.
- **سمات متعددة:** `Warm Daylight` / `Graphite Dark` / `Auto` + وضع الكثافة (`Comfortable` / `Compact`) + خط عربي/إنجليزي مدمج محليًا (`@fontsource/ibm-plex-sans-arabic`).
- **لوحة تفاصيل سفلية قابلة للطي (`Bottom Inspector`):** خريطة الاتصالات والأجزاء (`Connections & Spectral File Map`)، ورسم سرعة لحظي آخر **60 ثانية**، ومعلومات الملف وأدوات التحويل، وإجراءات ما بعد الاكتمال.
- **نافذة مصغّرة عائمة (`Mini Window`):** متابعة سريعة للتحميلات دون إشغال الشاشة.

### 2. محركات التحميل والأمان
- **محرك HTTP/HTTPS ديناميكي بـ Rust (`reqwest` + `rustls`):**
  - جدول **Lanes + Time-Bounded Leases + `done_ranges`** (مخطط SQLite `V6`) لكل الملفات من الصغيرة وحتى الضخمة (`10`–`100+` ساعة) مع **اتصالات ديناميكية ذكية تلقائية (`Auto` حتى `32`)** وتقليل تلقائي عند `429`/`403` وحفظ آخر عدد اتصالات مستخدم (`Last download used X connections`).
  - كتابة متناثرة مباشرة على NTFS (**`FSCTL_SET_SPARSE`**) مع إزالة الوسم بعد الاكتمال، ودفعات كتابة تكيفية (`256 KB` / `1 MB` / `2 MB`)، وذاكرة اتصالات لكل موقع (`site_connections`)، وحظر حذف ملفات `.hmdm.part` عند الأخطاء.
- **تجديد الرابط (`Refresh Link`) بتحقق تداخل `64 KB`:** يستكمل التحميلات المنتهية الصلاحية من نفس البايت بدقة دون فقدان التقدم.
- **مدقق حاويات MP4 والصور (`mp4_check`):** فحص صناديق ISO-BMFF (`ftyp`/`moov`/`mdat`) وبصمات الصور لمنع حفظ مقاطع `moof` الناقصة (`0xc00d36c4`) أو صفحات HTML، مع إزالة معاملات `bytestart`/`byteend` على روابط Meta CDN تلقائيًا.
- **BitTorrent / Magnet نقي بـ Rust (`librqbit`):** اختيار الملفات داخل التورنت + **إيقاف الرفع (Seeding) تلقائيًا عند 100%** مفعّل افتراضيًا.
- **بث الفيديو والمنصات:** `yt-dlp` + `Deno ≥ 2.3` + `N_m3u8DL-RE` (`-M format=mp4`) + `FFmpeg` (مُدارة ومُتحقَّق من بصمتها `SHA-256` عبر `tools.json`).
- **أدوات الوسائط (FFmpeg Convert / Compress):** تحويل وضغط مباشر للملفات (MP4 H.264/AAC، MKV Copy، MP3 192k، M4A، ضغط Light/Balanced/WhatsApp).
- **حماية حسابات التواصل (`ACCOUNT_LOCK_SITES`):** نزع الكوكيز والترويسات تلقائيًا قبل `yt-dlp` على Instagram وFacebook وMessenger وLinkedIn وThreads.
- **أمان ويندوز:** تشفير الكوكيز والترويسات المؤقتة بـ **Windows DPAPI** ومسحها بعد الاكتمال، ووسم **Mark-of-the-Web (`Zone.Identifier`)** لكل ملف مكتمل، وفحص **Windows Defender** غير معطِّل (`MpCmdRun.exe -Scan -ScanType 3`, اختياري).

### 3. الأدوات المتقدمة وإضافة المتصفح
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
| **Microsoft Edge Add-ons** | `$0` | `dist/hmdm-edge-extension-v0.3.0.zip` |
| **Firefox Add-ons (AMO)** | `$0` | `dist/hmdm-firefox-extension-v0.3.0.zip` (`hmdm@hanymansi.dev`) |
| **Opera Add-ons** | `$0` | `dist/hmdm-opera-extension-v0.3.0.zip` |
| **Chrome / Brave / Vivaldi** | `$0` | مجلد `%LOCALAPPDATA%\Programs\HMDM\extension\` (وضع المطور ← `Load unpacked`) |
| **Windows Portable ZIP** | `$0` | `dist/HMDM-v0.3.0-windows-x64-portable.zip` + `SHA256SUMS.txt` |
| **توقيع الكود (SignPath Foundation)** | `$0` | مُجهّز اختياريًا داخل [release.yml](./.github/workflows/release.yml) عند تحويل المستودع إلى Public |

راجع دليل النشر الكامل في [docs/STORE-SUBMISSION-FREE.md](./docs/STORE-SUBMISSION-FREE.md) وسياسة الخصوصية في [PRIVACY.md](./PRIVACY.md).

---

## Code Signing Policy / سياسة توقيع الكود

- **License:** HMDM is 100% open-source under the [MIT License](./LICENSE).
- **Privacy:** Zero telemetry, analytics, or remote servers — see [PRIVACY.md](./PRIVACY.md).
- **Build Pipeline:** All official Windows releases are built transparently from this public repository by GitHub Actions ([`.github/workflows/release.yml`](./.github/workflows/release.yml)), producing `HMDM` NSIS installer, `Portable ZIP`, browser extension packages, signed updater manifests (`latest.json` + `.sig`), and `SHA256SUMS.txt`.
- **Code Signing Program:** Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/) *(enabled on official releases once Foundation approval completes; `SIGNPATH_ENABLED=true`)*.
- **Signing Scope:** First-party HMDM Windows executables (`hmdm.exe`, `hmdm-nmh.exe`, and the NSIS installer). Third-party helper tools fetched optionally at runtime (`yt-dlp`, `Deno`, `N_m3u8DL-RE`, `FFmpeg`) are verified by pinned SHA-256 hashes in `tools.json`.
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
| [docs/v0.3-roadmap.md](./docs/v0.3-roadmap.md) | خارطة طريق `v0.3.0` ومراجعة مشاكل المنافسين |
| [docs/adr/](./docs/adr) | سجلات القرارات المعمارية (`ADR-001` إلى `ADR-005`) |
| [docs/TASKS.md](./docs/TASKS.md) | قائمة المهام التنفيذية التفصيلية |
| [scripts/verify.ps1](./scripts/verify.ps1) | سكريبت التحقق الموحد قبل أي تسليم |
| [01-idm-complete-features.md](./docs/01-idm-complete-features.md) | جرد شامل لكل مميزات IDM وأسلوب التنفيذ |
| [02-tech-stack-and-tools-research.md](./docs/02-tech-stack-and-tools-research.md) | بحث اختيار التقنيات (`Rust + Tauri v2 + Svelte 5`) |
| [03-master-plan-and-architecture.md](./docs/03-master-plan-and-architecture.md) | المخطط المعماري الكامل وهيكل الـ Monorepo |
| [architecture-diagram.html](./docs/architecture-diagram.html) | صفحة العرض لمخطط المعمارية النهائي |

---

## Architecture Snapshot

- **Single App Process (`hmdm.exe`, `com.hmdm.app`):** Rust + Tauri v2 (`WebView2`) + Svelte 5 + Tailwind CSS + SQLite (`WAL` + `rusqlite_migration`).
- **IPC Bridge:** MV3 Extension (persistent `connectNative` port) ⇄ `hmdm-nmh.exe` (`com.hmdm.host`, `CREATE_BREAKAWAY_FROM_JOB`) ⇄ Windows Named Pipe (`\\.\pipe\hmdm-ipc-<SID>`) ⇄ `hmdm.exe`.
- **Engines:** Custom Rust HTTP (`reqwest` + `rustls` + `rustls-platform-verifier`), pure-Rust BitTorrent (`librqbit`), `N_m3u8DL-RE` + `FFmpeg` (HLS/DASH), and `yt-dlp` + `Deno ≥ 2.3` + `FFmpeg` (video platforms).
- **Local Scripts:**
  - `powershell -ExecutionPolicy Bypass -File scripts/install-local.ps1` — builds, installs binaries, mirrors unpacked extension to `%LOCALAPPDATA%\Programs\HMDM\extension\`, registers NMH for Chrome/Edge/Brave/Vivaldi/Opera/Firefox.
  - `powershell -ExecutionPolicy Bypass -File scripts/pack-portable.ps1` — creates `dist/HMDM-v0.3.0-windows-x64-portable.zip` and `dist/SHA256SUMS.txt`.
  - `powershell -ExecutionPolicy Bypass -File scripts/verify.ps1` — full repository verification gate.
