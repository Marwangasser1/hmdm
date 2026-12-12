# 01 — Complete IDM Feature Audit & Implementation Strategy (Updated Post-Opus 5.5 Review)

هذا المستند يحصر **جميع مميزات Internet Download Manager (IDM)** المعروفة، مع تحليل فني لكيفية تنفيذ كل ميزة في **HMDM**، وتحديد أولويتها النهائية بعد مراجعة Claude Opus 5.5:
- **`P0 (MVP v0.1)`**: لا غنى عنه في النسخة الأولى القابلة للاستخدام اليومي (خصوصًا لحالة المستخدم الكبير في السن).
- **`v0.2`**: ترقية تسريع التحميل + نافذة Popup Host الكلاسيكية + التقاط تحميلات المتصفح.
- **`P1 (v1.0)`**: مميزات IDM الأساسية التي تجعله بديلاً كاملاً ومنافسًا حقيقيًا.
- **`P2 (v2.0 / Optional)`**: إضافات متقدمة بعد استقرار النظام.
- **`Drop / Cut`**: ميزات قديمة أو معقدة جدًا مقارنة بفائدتها الفعلية في 2026.

---

## 1. Core Acceleration & Recovery Features

### 1.1 Dynamic File Segmentation ("In-Half Splitting") — `v0.2` (Static Segments in `v0.1 MVP`)
- **كيف يعمل في IDM:** لا يقسم الملف لأجزاء ثابتة عند البداية فقط، بل يراقب كل الاتصالات الحية؛ إذا أنهى أحد الاتصالات الجزء الخاص به، يبحث عن أكبر قطعة متبقية لم تُحمّل ويقسمها **من المنتصف (`In-Half Split`)**، مما يبقي جميع السوكيتات مشبعة حتى نهاية الملف. *(ملاحظة تقنية: تقليص شريحة قائمة وإعادة استخدام نفس اتصال TCP ممكن فعليًا في HTTP/2 عبر Stream Reset، بينما في HTTP/1.1 تنتهي الشريحة عند حدود الـ Range الجديدة أو يُغلق الـ stream).*
- **التنفيذ المعتمد في HMDM:**
  - **المرحلة v0.1 (MVP):** فحص بـ **`GET` مع `Range: bytes=0-`** (بدلاً من `HEAD` لتفادي `405` وتجنب احتراق التوكن المؤقت أحادي الاستخدام) مع **الاحتفاظ بهذا الاتصال نفسه كـ Segment 1**؛ ثم تشغيل `N` شرائح ثابتة مع Resume لكل شريحة وAdaptive Backoff عند `429`/`503` (والتعامل مع `200 OK` بدلاً من `206` كتحميل متصل واحد غير قابل للاستئناف).
  - **المرحلة v0.2:** ترقية إلى **In-Half Dynamic Splitting** باستخدام Open-Ended Ranges (`bytes=start-`) ومراجعة حدود `end` المشتركة بعد كل chunk.
  - **حماية القرص على Windows:** تفعيل **`FSCTL_SET_SPARSE`** على ملف `.hmdm.part` قبل `set_len()` لتفادي تجمد NTFS أثناء الـ zero-fill على الملفات الكبيرة؛ مع فحص نظام الملفات (`GetVolumeInformationW`) لرفض الملفات > 4 GB على FAT32 برسالة عربية واضحة.

### 1.2 Crash-Safe Resume & Error Recovery — `P0 (MVP)`
- **كيف يعمل في IDM:** حفظ فوري لمؤشرات الأجزاء المحمّلة؛ عند انقطاع الإنترنت أو الكهرباء أو إغلاق البرنامج، يستكمل من نفس البايت بدون إعادة التحميل أو تلف الملف.
- **التنفيذ المعتمد في HMDM:**
  - حفظ حالة الـ segments (offset + bytes downloaded) في قاعدة بيانات **SQLite (WAL mode)** كل **2–5 ثوانٍ فقط بعد تنفيذ `FlushFileBuffers`** على ملف `.part`، وعند الاستئناف إعادة تحميل آخر ~64 KB من كل شريحة لمنع أي فجوات صفرية.
  - التحقق عند الاستئناف من تطابق `ETag` أو `Last-Modified` لمنع دمج بيانات ملف تغير على السيرفر.
  - إعادة المحاولة التلقائية (`Exponential Backoff`) مع تمييز الأخطاء الدائمة (`404`, `410`) عن المؤقتة وعن `403` (يحتاج تحديث رابط).

### 1.3 Refresh Expired Download Address — `P1 (v1.0)`
- **كيف يعمل في IDM:** روابط سيرفرات الأفلام وملفات التحميل تنتهي صلاحيتها بعد دقائق/ساعات (`403 Forbidden` / `410 Gone`). يفتح IDM صفحة التحميل الأصلية (`page_url`)، يلتقط الرابط الجديد مع نفس الجلسة، ويربطه بنفس الملف المتوقف لاستكمال التحميل من حيث وقف! (في HLS يعني إعادة التقاط الـ manifest وليس استبدال رابط ملف واحد).
- **التنفيذ المقترح في HMDM:**
  - تخزين `url` الأصلي + `final_url` (بعد redirects) + `page_url` + `video_title` + `mime_type` + `expected_size` مع كل مهمة تحميل.
  - زر **"تحديث رابط التحميل / Refresh Address"** يفتح `page_url` في المتصفح مع تعليم الجلسة بوضع "انتظار استبدال رابط للمهمة #ID"، وعند التقاط الإضافة للرابط الجديد المطابق، تدمجه مع `.hmdm.part` وتستكمل التحميل.

---

## 2. Browser Integration & Video Grabbing

### 2.1 Seamless Browser Integration (Chrome / Edge / Firefox v1.0) — `P0 (MVP)`
- **لماذا يتفوق IDM هنا؟** لأن أغلب مواقع الأفلام ومنصات التواصل ترفض التحميل من خارج جلسة المتصفح؛ فهي تطلب `Cookie` + `Referer` + `Origin` + `User-Agent` المطابق. والأخطر في 2025/2026 هو تفعيل **Chrome App-Bound Encryption (`v20`)** الذي يمنع البرامج الخارجية من قراءة ملف كوكيز Chrome من القرص!
- **الحل الهندسي المعتمد في HMDM:**
  - **لا نحاول فك تشفير كوكيز المتصفح من القرص نهائيًا.**
  - تلتقط إضافة المتصفح (MV3) من داخل المتصفح عبر `chrome.webRequest.onBeforeSendHeaders` (قراءة فقط مع `extraHeaders`) لقراءة `Referer`, `Origin`, `User-Agent`, `Authorization`, و`Cookie` — مع الرجوع إلى `chrome.cookies.getAll({ url, partitionKey })` كـ fallback لدعم `HttpOnly` وpartitioned cookies داخل الـ iframes.
  - حفظ خريطة الطلبات داخل **`chrome.storage.session`** (لتجنب ضياعها عند نوم Service Worker بعد ~30 ثانية خمول) مع منفذ **`connectNative` مستمر**.
  - العمل داخل الـ `iframes` المتداخلة (`"all_frames": true`) لمواقع الأفلام والمسلسلات العربية.
  - التقاط تحميلات الملفات العادية عبر `chrome.downloads.onCreated` في `v0.2` (مع تجاهل `blob:`/`data:` وPOST-form والملفات < 1–2 MB، والتراجع للمتصفح إذا فشل HMDM خلال 5 ثوانٍ).
  - توزيع الإضافة للمستخدمين عبر **Edge Add-ons** و**Chrome Web Store** (إضافة عامة خالية من أي إشارة لـ YouTube) مع تسجيل `External Extension` من المثبّت، وإبقاء `Load unpacked` بمفتاح `"key"` ثابت للتطوير فقط.

### 2.2 Floating "Download This Video" Button Over Players — `P0 (MVP)`
- **كيف يعمل في IDM:** زر عائم يظهر تلقائيًا أعلى مشغل الفيديو فور تشغيله، ويعرض الجودات المكتشفة.
- **التنفيذ المعتمد في HMDM:**
  - حقن `content.js` خفيف في كل الفريمات يراقب `<video>` عبر `MutationObserver` + `IntersectionObserver`.
  - رسم الزر داخل **Shadow DOM + Popover API (`popover="manual"`)** ليبقى فوق أي overlay إعلاني، وإعادة ربطه داخل `document.fullscreenElement` في وضع ملء الشاشة، مع **Badge في أيقونة الإضافة بشريط المتصفح** كبديل مضمون دائمًا.
  - تصفية إعلانات ما قبل الفيلم عبر تحليل وتقييم كل manifest ملتقط (الأطول مدة > ~5 دقائق يفوز) + كشف تشفير **DRM** مبكرًا برسالة عربية واضحة + لقط ملفات الترجمة المنفصلة (`.vtt`/`.srt`).
  - دعم **القائمة المنسدلة للجودات والصوت العربي** في الوضع القياسي (`v0.2`) + **التحميل بضغطة واحدة (`H.264 + AAC 720p MP4`)** في الوضع المبسط (`v0.1 MVP`).

### 2.3 Multi-Protocol Video & Stream Support — `P0 (MVP)`
- **المنصات العالمية (YouTube, Facebook, TikTok, Instagram, X, Vimeo):** توجيه تلقائي إلى **`yt-dlp`** + **`Deno ≥ 2.3` (المعيار الرسمي لـ 2026 EJS)** + **`FFmpeg`** مع تحديثات يديرها التطبيق عبر GitHub Releases + `SHA2-256SUMS` (وتمرير كوكيز عبر `cookies.txt` مؤقت فقط عند الحاجة مثل age-gate).
- **مواقع الأفلام والمسلسلات (HLS `.m3u8` / DASH `.mpd` غير المحمية بـ DRM):** توجيه تلقائي إلى **`N_m3u8DL-RE`** (مثبّت الإصدار) + **`FFmpeg`** مع تمرير الـ Headers والترجمة وتفضيل الصوت العربي.
- **الفيديوهات والملفات المباشرة (`.mp4`, `.mkv`, `.zip`, `.exe`, إلخ):** توجيه إلى محرك Rust المباشر.
- **القيود الواضحة:** لا يدعم بث **DRM** المشفر (Netflix، Shahid VIP، WatchIt، Disney+).

---

## 3. UI & UX (IDM Fidelity + Senior Simple Mode)

### 3.1 Multi-Window IDM Architecture — `v0.1 (Main+Tray+Toasts) → v0.2 (Popup Host)`
في `v0.1 MVP` نركز على النافذة الرئيسية + Tray + Windows Toasts؛ وفي `v0.2` نُفعل معمارية النوافذ المنفصلة المألوفة في IDM بكفاءة (باستخدام **Popup Host** واحدة قابلة لإعادة الاستخدام لتجنب استهلاك 250+ MB رام من فتح 5 WebViews):
1. **Main Window (النافذة الرئيسية):** Toolbar كلاسيكي، شجرة تصنيفات جانبية، جدول مهام سريع، قائمة كليك يمين، ودعم عربي (RTL) وإنجليزي (LTR) بسمتين في MVP (**IDM Classic** و**Senior Simple Mode**)، ثم إضافة Modern Light/Dark في `v1.0`.
2. **Download File Info Dialog (`v0.2`):** تعرض الرابط، التصنيف، مسار الحفظ، حجم الملف (مع تسمية `"تقريبي"` لبث HLS/DASH)، و3 أزرار: **بدء التحميل** / **تحميل لاحقًا** / **إلغاء**.
3. **Download Progress Popup Host (`v0.2`):** نافذة موحدة تعرض شريط التقدم الإجمالي + **مؤشر الأجزاء المتعددة الملون** + السرعة + الوقت المتبقي + خيار فتح نوافذ منفصلة بحد أقصى 3 في Classic Mode.
4. **Download Complete Dialog (`v0.2`):** أزرار سريعة: **فتح الملف** / **فتح المجلد** / **إغلاق** (في `v0.1` يقوم بها إشعار Windows Toast تفاعلي).
5. **System Tray Icon (`v0.1`):** يبقى صامتًا في الخلفية بأقل رام (~8–15 MB بعد تدمير النافذة الرئيسية المخفية بعد 60 ثانية).

### 3.2 Senior Simple Mode (وضع مبسط لكبار السن) — `P0 (MVP)`
وضع افتراضي عند التشغيل الأول عبر معالج ترحيبي عربي بخط كبير:
- خطوط كبيرة وتباين عالٍ وعربية واضحة 100%.
- **One-Click Video Download:** الضغط على `⬇ تحميل الفيديو` يبدأ التحميل فورًا بصيغة مضمونة التشغيل (**`H.264 + AAC 720p MP4`**).
- **بدون Desktop Popups مزعجة:** التقدم يظهر في المتصفح (حالة الزر + Badge الأيقونة)، وعند الانتهاء يظهر إشعار Windows Toast كبير بزر **`افتح الفيديو`**.
- بطاقات تحميل كبيرة داخل النافذة الرئيسية مع زر **"نسخ تقرير تشخيصي"** للدعم عن بُعد.

---

## 4. Organization, Automation, Speed & Security Features

| الميزة في IDM | الوصف والتنفيذ في HMDM | الأولوية النهائية |
| :--- | :--- | :---: |
| **Auto-Categorization** | تصنيف تلقائي بالامتداد (`Video`, `Compressed`, `Documents`, `Music`, `Programs`) مع مجلد مخصص وتفادي تكرار الأسماء `(1)`, `(2)` | **`v0.2`** *(في v0.1: `Videos\HMDM`)* |
| **Mark-of-the-Web (`IAttachmentExecute`)** | تطبيق `IAttachmentExecute::Save` / `Zone.Identifier` على كل ملف مكتمل؛ يشغّل الحماية المسجلة وSmartScreen تلقائيًا بدلاً من `MpCmdRun` | **`P0 (MVP)`** |
| **Sleep Prevention + Disk Space Check** | منع سكون الجهاز أثناء التحميل (`SetThreadExecutionState`) + فحص المساحة الحرة (`2×` لـ HLS/yt-dlp) + حد FAT32 | **`P0 (MVP)`** |
| **Download Queues & Scheduler** | طوابير مخصصة (`Main Queue`, `Night Queue`)، جدولة زمنية، وإجراءات ما بعد الانتهاء (إغلاق / Sleep / Hibernate) | **`P1 (v1.0)`** |
| **Speed Limiter** | محدد سرعة عام أو لكل تحميل (`Token Bucket Rate Limiter`) | **`P1 (v1.0)`** |
| **Proxy & Authentication** | دعم HTTP/HTTPS/SOCKS5 Proxy + HTTP Auth وتمريره إلى `yt-dlp` و`N_m3u8DL-RE` | **`P1 (v1.0)`** |
| **Batch Downloads (Wildcards)** | توليد قائمة روابط مثل `file[01-20].mp4` مع معاينة | **`P1 (v1.0)`** |
| **Clipboard Monitor** | مراقبة الحافظة ذكيًا (مع إيقاف افتراضي في Senior Mode) | **`P1 (v1.0)`** |
| **Floating Drop Target / ZIP Preview** | سلة إسقاط عائمة ومعاينة محتويات `.zip` قبل التحميل | **`P2 (v2.0 / Drop)`** |
| **Site Grabber (Full Website Spider)** | مستبعد لصالح ميزة أخف **"تحميل كل روابط الصفحة"** في `v2.0` | **`Drop / Replace`** |
| **Legacy (`MMS`, Dial-up Modem, Legacy `FTP`)** | بروتوكولات منقرضة في الويب الحديث | **`Drop`** |
