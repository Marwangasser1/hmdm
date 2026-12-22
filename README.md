# HMDM — هاني منسي لإدراة التحميل (Hany Mansi Download Manager)

**HMDM** (*Hany Mansi Download Manager* — **هاني منسي داونلود مانجر**) هو مدير تحميلات مجاني ومفتوح المصدر لنظام Windows (`v0.3.0`) يعمل **عملية واحدة فقط (`hmdm.exe`)** دون خوادم خارجية أو تتبع، ويجمع بين واجهة IDM الكلاسيكية الحديثة وأحدث محركات التحميل المفتوحة المصدر مع دعم كامل للعربية (`RTL`) والإنجليزية (`LTR`).

> **ملحوظة قانونية وتقنية:** المشروع مخصص لتحميل الملفات والفيديوهات المتاحة للمستخدم فقط؛ **ولا يدعم أو يتجاوز** أي محتوى محمي بتشفير **DRM** (مثل Netflix أو Shahid VIP أو WatchIt)، ويكشف الحماية مبكرًا ليُظهر رسالة عربية واضحة.

---

## أبرز مزايا الإصدار `v0.3.0`

### 1. الواجهة والتجربة
- **واجهة IDM الكلاسيكية الموحدة** مع زر **التحميل الفوري بضغطة واحدة (`1-Click Instant / No Popups`)** الاختياري.
- **سمات متعددة:** `Warm Daylight` / `Graphite Dark` / `Auto` + وضع الكثافة (`Comfortable` / `Compact`) + خط عربي/إنجليزي مدمج محليًا (`@fontsource/ibm-plex-sans-arabic`).
- **لوحة تفاصيل سفلية قابلة للطي (`Bottom Inspector`):** خريطة الاتصالات والأجزاء (`Connections & Spectral File Map`)، ورسم سرعة لحظي آخر **60 ثانية**، ومعلومات الملف وأدوات التحويل، وإجراءات ما بعد الاكتمال.
- **نافذة مصغّرة عائمة (`Mini Window`):** متابعة سريعة للتحميلات دون إشغال الشاشة.

### 2. محركات التحميل والأمان
- **محرك HTTP/HTTPS مخصص بـ Rust (`reqwest` + `rustls`):** تقسيم ديناميكي أثناء التحميل، وكتابة متناثرة مباشرة على NTFS (**`FSCTL_SET_SPARSE`**)، وذاكرة اتصالات لكل موقع (`site_connections`)، وحظر حذف ملفات `.hmdm.part` عند الأخطاء.
- **تجديد الرابط (`Refresh Link`) بتحقق تداخل `64 KB`:** يستكمل التحميلات المنتهية الصلاحية من نفس البايت بدقة دون فقدان التقدم.
- **BitTorrent / Magnet نقي بـ Rust (`librqbit`):** اختيار الملفات داخل التورنت + **إيقاف الرفع (Seeding) تلقائيًا عند 100%** مفعّل افتراضيًا.
- **بث الفيديو والمنصات:** `yt-dlp` + `Deno ≥ 2.3` + `N_m3u8DL-RE` + `FFmpeg` (مُدارة ومُتحقَّق من بصمتها `SHA-256` عبر `tools.json`).
- **أدوات الوسائط (FFmpeg Convert / Compress):** تحويل وضغط مباشر للملفات (MP4 H.264/AAC، MKV Copy، MP3 192k، M4A، ضغط Light/Balanced/WhatsApp).
- **حماية حسابات التواصل (`ACCOUNT_LOCK_SITES`):** نزع الكوكيز والترويسات تلقائيًا قبل `yt-dlp` على Instagram وFacebook وMessenger وLinkedIn وThreads.
- **أمان ويندوز:** تشفير الكوكيز والترويسات المؤقتة بـ **Windows DPAPI** ومسحها بعد الاكتمال، ووسم **Mark-of-the-Web (`Zone.Identifier`)** لكل ملف مكتمل، وفحص **Windows Defender** غير معطِّل (`MpCmdRun.exe -Scan -ScanType 3`, اختياري).

### 3. الأدوات المتقدمة وإضافة المتصفح
- **التحميل المتعدد (`Batch Download`):** أنماط `[001-100]` و`[1-50]` و`[01-20:2]` و`[a-z]` مع **كشف تلقائي للأصفار (`Auto-Padding`)** و**فحص ذكي (`Smart Probe`)** وتبويب لصق قائمة روابط.
- **ساحب الموقع من 4 خطوات (`Site Grabber`):** `URL & Depth` ← `Filters` ← `Select Links` ← `Folder/Queue & Enqueue`، مع استقبال روابط الصفحات المولَّدة بـ **JavaScript** مباشرة من المتصفح.
- **إضافة متصفح موحدة (`MV3`, صفر كود خاص بمنصات مقيَّدة):**
  - قائمة **اختيار الجودة المدمجة** داخل زر التحميل العائم والنافذة المنبثقة عبر Native Messaging.
  - **`Alt+Click`** لتجاوز الالتقاط مؤقتًا + دعم التحميل الرجعي للمتصفح.
  - الحفاظ على تنزيل ملفات **`blob:` / Service Worker** مباشرة داخل التبويب (مثل WhatsApp Web وTelegram Web).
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
| [AGENTS.md](./AGENTS.md) | دستور المشروع الوحيد (القواعد الإلزامية، المعرفات، المحظورات، وسير العمل) |
| [.agents/MEMORY.md](./.agents/MEMORY.md) | ذاكرة المشروع الحية (`[fact]` / `[decision]` / `[workaround]`) |
| [docs/adr/](./docs/adr) | سجلات القرارات المعمارية (`ADR-001` إلى `ADR-005`) |
| [docs/TASKS.md](./docs/TASKS.md) | قائمة المهام التنفيذية التفصيلية |
| [scripts/verify.ps1](./scripts/verify.ps1) | سكريبت التحقق الموحد قبل أي تسليم |
| [01-idm-complete-features.md](./docs/01-idm-complete-features.md) | جرد شامل لكل مميزات IDM وأسلوب التنفيذ |
| [02-tech-stack-and-tools-research.md](./docs/02-tech-stack-and-tools-research.md) | بحث اختيار التقنيات (`Rust + Tauri v2 + Svelte 5`) |
| [03-master-plan-and-architecture.md](./docs/03-master-plan-and-architecture.md) | المخطط المعماري الكامل وهيكل الـ Monorepo |
| [04-opus-review.md](./docs/04-opus-review.md) | المراجعة المعمارية الكاملة |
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
