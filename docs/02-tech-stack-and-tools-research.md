# 02 — Tech Stack, UI & Open-Source Tools Research

هذا المستند يجيب على الأسئلة الهندسية الحاسمة لبناء **HMDM**:
1. هل نكتب المشروع بلغة **Rust** أم لا؟
2. ما أفضل إطار واجهة (**UI Framework**) لبناء واجهة مطابقة/مشابهة جدًا لـ IDM؟
3. ما أفضل الأدوات والمكتبات مفتوحة المصدر التي ندخلها في المشروع؟
4. **نربط إيه بإيه؟** (خريطة التكامل بين المتصفح والنواة ومحركات التحميل).

---

## 1. هل نكتب المشروع بـ Rust ولا لا؟

تمت مقارنة **4 خيارات لغوية رئيسية** لبناء مدير تحميلات Windows احترافي:

| المعيار | **Rust** | **C# (.NET 8/9)** | **Go** | **C++** |
| :--- | :--- | :--- | :--- | :--- |
| **الأداء واستهلاك الرام في الخلفية** | **ممتاز** (لا توجد Garbage Collector؛ ~10–50 MB رام حسب الواجهة) | جيد (~40–80 MB رام بسبب CLR/.NET) | جيد جدًا (~15–30 MB رام) | ممتاز (الأعلى تعقيدًا) |
| **الأمان في التزامن (Concurrency)** | **ممتاز** — يضمن عدم حدوث Data Races عند تقسيم الملف وكتابة الأجزاء المتوازية | جيد (`async/await`) | جيد (`goroutines` لكن مع احتمال data races) | خطير بدون حذر شديد |
| **بصمة TLS / تخطي WAF (Cloudflare)** | **متفوق** عبر مكتبة `wreq` (تنتحل JA3/JA4 وHTTP/2 الخاص بـ Chrome/Edge باستخدام BoringSSL) | محدود مع `HttpClient` | جيد (`utls` / `azuretls`) | ممتاز (يدوي) |
| **بناء واجهة Windows سطح مكتب** | ممتاز مع **Tauri v2** (WebView2) أو **Slint** | **الأسرع والأسهل على Windows** مع **WPF** | ضعيف لسطح المكتب (Wails يشبه Tauri لكن أقل نضجًا) | ممتاز لكن بطيء في التطوير |
| **تحديات الـ Build على Windows** | يحتاج تثبيت `rustup` + VS C++ Build Tools (وهنا مكتبة `wreq`/BoringSSL قد تتطلب `CMake` + `NASM` + `Perl` على Windows!) | جاهز تقريبًا (`dotnet` موجود بالفعل على هذا الجهاز!) | يحتاج تثبيت Go فقط | معقد |
| **إيجابيات إضافية للمطور** | ثنائي واحد سريع، أمان ذاكرة، مثالي لمشروع GitHub قوي في الـ Portfolio | تطوير أسرع 2x للـ Windows Desktop لو لم تكن هناك حاجة لـ Rust | كود بسيط وصيانة سهلة | أقصى تحكم في Win32 API |

### القرار النهائي (بعد مراجعة Claude Opus 5.5):
- **نعم، نعتمد Rust + Tauri v2 في عملية واحدة (`hmdm.exe`)** لأفضل توازن بين الأداء واستهلاك الرام (~8–15 MB في التراي بدون WebViews) وجاذبية المشروع مفتوح المصدر.
- **نحذف `wreq` (BoringSSL) تمامًا** من الـ MVP و v1.0 لتفادي تعقيدات الـ Build على Windows (`CMake`/`NASM`/`LLVM`)، ونستخدم مكانه **`reqwest` + `rustls` + `rustls-platform-verifier`** (لضمان توافق شهادات Windows المحلية وبرامج الحماية مثل Kaspersky/ESET) مع الاستفادة من `yt-dlp --impersonate` كـ fallback لحالات Cloudflare الصعبة.
- *(ملاحظة صادقة:* لو كان الهدف الوحيد فتح 10 نوافذ Popups منفصلة بأقل رام ممكن على Windows فقط فـ **WPF C#** يتفوق في هذه النقطة تحديدًا، لكن **Tauri v2** يتفوق إجمالاً في التراي الخفيف، وجمال التنسيق العربي، وقاعدة الكود الموحدة لـ Classic + Senior Mode.)

---

## 2. لو عاوزين واجهة مشابهة جدًا لـ IDM أو مطابقة ليهم — نعمل إيه؟

أهم سمة بصرية في IDM هي **تعدد النوافذ الصغيرة المستقلة** (`Multi-Window`) + **أشرطة الأدوات الكثيفة** + **جدول تحميلات سريع** + **رسم شرائح التحميل الحية** + **العمل صامتًا في System Tray**.

| الإطار (UI Framework) | تعدد النوافذ (Info / Progress / Main) | System Tray | الرام في الخمول | محاكاة شكل IDM + العربي RTL | سرعة البناء |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Tauri v2 (Rust + WebView2 + Svelte 5/React)** | **ممتاز** (API أصلي لإنشاء وإدارة نوافذ مستقلة) | **مدمج رسميًا** (`tray-icon`) | ~30–60 MB | **أعلى مرونة** (CSS/Tailwind يطابق IDM بدقة 100% + RTL مثالي + رسم شريط الأجزاء بـ Canvas/SVG) | **سريع جدًا** |
| **WPF (C# / .NET)** | **ممتاز** | مدمج (`NotifyIcon`) | ~40–80 MB | ممتاز (واجهة Windows أصلية، RTL جيد، DataGrid قوي) | سريع جدًا |
| **Slint (Pure Rust)** | جيد (يحتاج جهد يدوي لربط الحالة بين النوافذ) | يدوي (`tray-icon` crate) | **~10–15 MB** | متوسط (جداول البيانات الكثيفة وقوائم السياق أصعب من HTML/CSS) | أبطأ |
| **egui (`eframe` Rust)** | محدود/مزعج للنوافذ المستقلة | يدوي | **~10–20 MB** | ضعيف للواجهات الاستهلاكية والعربي RTL | متوسط |
| **WinUI 3 (C#/C++)** | جيد | يحتاج Win32 interop | ~60–100 MB | ممتاز لكن معقد مع Rust | متوسط |
| **Electron** | ممتاز | ممتاز | ثقيل (120–250+ MB) | ممتاز | سريع |

### القرار النهائي للواجهة: **Tauri v2 + Svelte 5 + Tailwind CSS**
لماذا Tauri v2 + Svelte 5؟
1. **تطابق تام لشكل IDM:** نقدر نصمم Skin كلاسيكي مطابق لتوزيع IDM (Toolbar، شجرة تصنيفات، جدول مهام، ثم في `v0.2` نافذة `File Info` ونافذة **Popup Host** موحدة بشريط الشرائح المتعددة الملون لتجنب استهلاك 250+ MB رام لو فتحنا 5 WebViews).
2. **تبديل فوري للـ Senior Simple Mode:** بضغطة واحدة نغير الواجهة لبطاقات كبيرة واضحة بالعربي، وفي وضع Senior لا تُفتح Popups على الديسكتوب أصلاً (التقدم في المتصفح + إشعار Windows Toast بزر `"افتح الفيديو"`).
3. **إدارة ذكية للرام في WebView2:**
   - إبقاء التطبيق حيًا في التراي بدون أي نوافذ (`prevent_exit()`): **~8–15 MB رام فقط**.
   - إخفاء النافذة الرئيسية عند الإغلاق وتدمير الـ WebView تلقائيًا بعد 60 ثانية من الإخفاء.
   - توفير إعدادين: **Lean (افتراضي)** أو **Instant** (إبقاء WebView مخفية 1×1 دافئة لمن يفضل سرعة الفتح على حساب ~80 MB رام).
   - تقييد أحداث التقدم بـ **4–10 Hz** عبر Tauri `Channel`.

---

## 3. أحسن الأدوات والمكتبات مفتوحة المصدر اللي هندخلها في المشروع

### أ) محركات التحميل الخارجية (Sidecar Engines)
بدل إعادة كتابة دعم 1000+ موقع وبروتوكولات البث المعقدة من الصفر، ندمج أفضل 4 أدوات مفتوحة المصدر:

1. **`yt-dlp` (العمود الفقري لمنصات الفيديو)**
   - يدعم YouTube, Facebook, TikTok, Instagram, X, Vimeo وأكثر من 1000 موقع.
   - **تحديث 2025/2026 الحاسم (EJS):** يوتيوب فرض تحديات JavaScript (`nsig`) معقدة؛ لذا في 2025/2026 صار `yt-dlp` يعتمد على **EJS (External JavaScript)** ويتطلب وجود JavaScript Runtime خارجي.
   - **إدارة التحديثات (معدّل بعد المراجعة):** لا نستخدم `yt-dlp -U` في مكانه لتفادي تعارض القفل، بل يدير التطبيق التحديث عبر GitHub Releases API + التحقق من `SHA2-256SUMS` في مجلدات مفصولة بالإصدار (`%LOCALAPPDATA%\HMDM\tools\yt-dlp\<ver>\`) كل 24 ساعة وعند أي فشل استخراج (مع خيار fallback للـ nightly)، مع تفضيل نسخة onedir zip لتفادي بطء فك PyInstaller onefile وإنذارات الأنتي فيرس.

2. **JavaScript Runtime لـ `yt-dlp`: `Deno ≥ 2.3` (محسوم)**
   - **Deno ≥ 2.3 (`deno.exe`):** هو الـ Runtime الافتراضي والوحيد المدعوم تلقائيًا out-of-the-box وأكثرهم موثوقية لأعطال YouTube. يتم تحميله عبر Tools Manager عند أول تشغيل.
   - *(ملاحظة: `Bun` مهجور من مشروع `yt-dlp` وتم حذفه من الخطة؛ و`QuickJS` أبطأ وقد يتطلب تفعيلًا خاصًا لذا يظل fallback اختياريًا فقط).*

3. **`N_m3u8DL-RE` (سلاح مواقع الأفلام والمسلسلات)**
   - أسرع وأقوى أداة مفتوحة المصدر حاليًا لتحميل بث **HLS (`.m3u8`)** و **DASH (`.mpd`)**.
   - **مثبتة بالإصدار (`Pinned`):** تُشحن/تُربط مع كل إصدار من التطبيق (مع التحقق من SHA-256) لضمان ثبات تحليل مخرجاتها ودعم `--select-audio` (الصوت العربي) والترجمة.

4. **`FFmpeg` + `ffprobe` (essentials static build)**
   - ضروري لدمج مسارات الفيديو والصوت المنفصلة والترجمة بدون إعادة ترميز (`-c copy`)، أو استخراج الصوت كـ MP3.

5. **محرك الروابط المباشرة: Custom Rust Engine فقط (تم حذف `aria2c` نهائيًا)**
   - **لماذا حذفنا `aria2c`؟** لم ينزل له تحديث منذ 2023، يفتح منفذ HTTP RPC محليًا بما يناقض مبدأ الأمان، يعاني من مشاكل Unicode/المسارات الطويلة في Windows، ويزيد مخاطر إنذار الأنتي فيرس.
   - **المحرك المخصص بالـ Rust (مُقسّم لمرحلتين):**
     - **v0.1 MVP:** مسبار `GET Range: bytes=0-` (مع الاحتفاظ به كشريحة 1) + `N` شرائح ثابتة + Resume لكل شريحة.
     - **v0.2:** ترقية إلى **In-Half Dynamic Splitting** + `FSCTL_SET_SPARSE` على NTFS.

### ب) مكتبات Rust الأساسية (Crates)
- `tokio`: التشغيل غير المتزامن وإدارة المهام المتوازية والـ Named Pipes.
- `reqwest` (مع `rustls` + `rustls-platform-verifier` و`ring`): عميل HTTP سريع، بدون تعقيدات build، ويحترم شهادات نظام Windows.
- `rusqlite` (`bundled`) + `rusqlite_migration`: قاعدة بيانات SQLite في وضع WAL مع إدارة ترقيات الجداول بأمان.
- `tauri` (v2) + `tauri-plugin-autostart` + `tauri-plugin-notification` + `tauri-plugin-dialog` + `tauri-plugin-updater`.
- `serde` + `serde_json`: تسلسل رسائل الـ IPC وملفات الإعدادات.
- `windows` crate: لـ **Job Objects (`KILL_ON_JOB_CLOSE`)**، **`CREATE_BREAKAWAY_FROM_JOB`**، **`IAttachmentExecute`** (Mark-of-the-Web)، **`SetThreadExecutionState`** (منع السكون)، **`CryptProtectData` (DPAPI)**، `FSCTL_SET_SPARSE`، و`GetDiskFreeSpaceExW` / `GetVolumeInformationW`.

---

## 4. نربط إيه بإيه؟ (خريطة الربط الدقيقة)

1. **داخل المتصفح (`MV3 Extension`):**
   - `content.js` (بـ `all_frames: true`): يراقب `<video>`، ويرسم الزر العائم داخل Shadow DOM + Popover API (`popover="manual"`).
   - `background.js` (Service Worker):
     - يراقب `webRequest.onBeforeSendHeaders` (بـ `extraHeaders`) لتخزين `URL + Referer + Origin + User-Agent + Cookie` (مع fallback لـ `chrome.cookies.getAll({ url, partitionKey })`) لكل بث `.m3u8` / `.mpd` / `.mp4` داخل **`chrome.storage.session`** مرتبطًا بـ `tabId` و`frameId`.
     - يراقب `downloads.onCreated` لالتقاط تحميلات الملفات العادية (من `v0.2`).
     - يتواصل مع النظام عبر منفذ **`chrome.runtime.connectNative("com.hmdm.host")` مستمر**.
     - يُنشر على **Edge Add-ons** و**Chrome Web Store** مع حفظ المفتاح العام للمتجر داخل `manifest.json` لتوحيد الـ ID في التطوير.

2. **جسر الاتصال (`hmdm-nmh.exe` — Native Messaging Host):**
   - ملف تنفيذي صغير جدًا في Rust (~500 KB) مسجّل في Registry تحت `HKCU\Software\Google\Chrome\NativeMessagingHosts\com.hmdm.host` و`HKCU\Software\Microsoft\Edge\NativeMessagingHosts\com.hmdm.host` (وFirefox في `v1.0`).
   - يقرأ JSON من `stdin` ويمرره عبر **Windows Named Pipe** (`\\.\pipe\hmdm-ipc-<SID>` محصور بالمستخدم الحالي) إلى عملية التطبيق الموحدة **`hmdm.exe`**.
   - **نقطة ذهبية:** إذا كان `hmdm.exe` مغلقًا، يطلقه `hmdm-nmh.exe` تلقائيًا بعلم **`CREATE_BREAKAWAY_FROM_JOB`** حتى لا يُقتل التطبيق إذا أُغلق المتصفح!

3. **الموجه الذكي (`Smart Router` في النواة Rust):**
   - يستلم الطلب `{ url, page_url, headers, cookies, filename, mime, mode }`:
     - **حالة 1 (بث أفلام `.m3u8` / `.mpd` بعد تصفية إعلانات pre-roll وكشف DRM):** ← يرسل `media_url` + `Referer` + `Cookie` + `User-Agent` إلى **`N_m3u8DL-RE` + `FFmpeg`** (تحت Windows Job Object).
     - **حالة 2 (منصة فيديو مثل YouTube / FB / TikTok / IG):** ← يرسل `page_url` إلى **`yt-dlp` + `Deno` + `FFmpeg`** (بإعداد `H.264 720p MP4` في وضع Senior).
     - **حالة 3 (ملف مباشر `.mp4`, `.zip`, `.exe`, إلخ):** ← يشغّل **Custom Rust HTTP Engine**؛ وإذا رد بـ `403` أو تحدي Cloudflare يجرب `yt-dlp --impersonate` قبل التحويل لحالة `Needs Refresh`.

4. **مدير النوافذ (`Tauri v2`):**
   - يستقبل أحداث التقدم المضغوطة (4–10 Hz) عبر Tauri `Channel`، ويحدّث نافذة التقدم/التراي/إشعار Windows Toast بعد الحفظ الآمن في **SQLite**.
