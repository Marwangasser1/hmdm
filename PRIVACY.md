# Privacy Policy / سياسة الخصوصية — HMDM

**Effective Date / تاريخ السريان:** 2026-12-19  
**Product / المنتج:** HMDM (*Hany Mansi Download Manager*)  
**Desktop App ID / معرّف تطبيق سطح المكتب:** `com.hmdm.app` (`hmdm.exe`)  
**Native Messaging Host / جسر المراسلة المحلية:** `com.hmdm.host` (`hmdm-nmh.exe`)  
**Firefox Extension ID / معرّف إضافة فايرفوكس:** `hmdm@hanymansi.dev`  

---

## English

### 1. Summary
**HMDM** is a local, open-source Windows download manager and companion browser extension. We believe your downloads, browsing sessions, and files belong strictly to you:

- **Zero telemetry, analytics, or tracking.** HMDM collects no usage statistics, crash beacons, advertising identifiers, or browsing history.
- **Zero remote servers operated by HMDM.** There is no HMDM cloud, account system, sync backend, or remote API.
- **100% local browser-to-app communication.** All communication between the browser extension and the desktop app stays strictly on your Windows PC via browser Native Messaging (`com.hmdm.host`) and a per-user Windows Named Pipe (`\\.\pipe\hmdm-ipc-<SID>`). No `localhost` HTTP RPC port is opened.

### 2. Data Handled Locally
When you interact with the browser extension or desktop app, the following data is processed **only on your device**:

- **Download URLs, page URL (`Referer`/`Origin`), and tab titles:** Captured only to enqueue downloads you initiate, organize file names, or display detected media on the active tab.
- **Transient request headers and cookies:** Captured inside the browser strictly at your request so the local `hmdm.exe` app can download files from sites where you are already authenticated.
  - Inside the browser, per-tab metadata lives in volatile `chrome.storage.session` and is cleared when tabs close or navigate.
  - Inside the desktop app, transient headers and cookies are encrypted at rest in SQLite using **Windows DPAPI (`CryptProtectData`)** tied to your Windows user account and **wiped on completion**. Secrets are redacted from local logs.
  - HMDM **never** reads or decrypts Chrome/Edge on-disk cookie databases.
- **Local UI preferences:** Language (`EN`/`AR`), theme (`Warm Daylight`/`Graphite Dark`/`Auto`), density, and download settings are stored locally in `chrome.storage.local` and `%LOCALAPPDATA%\HMDM` (or `<exe_dir>\data\` in Portable mode).

### 3. Social Account Protection (`ACCOUNT_LOCK_SITES`)
To help prevent suspicious-activity locks on personal social media accounts, HMDM automatically **strips cookies and authentication headers** before invoking `yt-dlp` on protected domains: **Instagram, Facebook, Messenger, LinkedIn, and Threads**.

### 4. Browser Extension Permissions
| Permission | Local Purpose |
| :--- | :--- |
| `nativeMessaging` | Communicates solely with your locally installed `com.hmdm.host` bridge. |
| `storage` | Volatile per-tab stream metadata (`storage.session`) and local UI preferences (`storage.local`). |
| `tabs` | Reads active tab URL and title when you open the popup, probe media, or start a download. |
| `webRequest` + `<all_urls>` | Passively detects downloadable media MIME types and request headers on the active tab inside the browser. Nothing is transmitted to any external server. |
| `cookies` | Reads session cookies only when you trigger a download on an authenticated site (excluding `ACCOUNT_LOCK_SITES` for `yt-dlp`), passed strictly to local `hmdm.exe`. |
| `downloads` | Coordinates optional interception and `Alt+Click` / browser fallback downloads. |
| `contextMenus` | Provides right-click actions such as "Download with HMDM" and "Download All Links on Page with HMDM". |

### 5. Network Requests & Third-Party Sites
- **Your downloads:** Files are fetched directly from the source URLs or BitTorrent peers you select. Those third-party websites and peers have their own privacy policies.
- **Optional helper tool updates:** When HMDM downloads or updates optional open-source sidecar tools (`yt-dlp`, `Deno`, `N_m3u8DL-RE`, `FFmpeg`), it verifies every archive against SHA-256 hashes declared in `tools.json` before extraction and execution.
- **Local security checks:** Completed files receive the Windows Mark-of-the-Web (`Zone.Identifier`) and may optionally trigger a local Windows Defender scan (`MpCmdRun.exe -Scan -ScanType 3`). No file is uploaded by HMDM to any scanning service.

### 6. No DRM Bypass
HMDM is designed strictly for user-accessible files and public streams. It **does not bypass or circumvent DRM** (Digital Rights Management). When DRM-protected content is detected, HMDM stops and displays a clear notice.

### 7. Data Retention & Removal
Because HMDM stores no data on remote servers, you have full control at all times:
- Uninstall HMDM and remove the browser extension to stop all local processing.
- Delete `%LOCALAPPDATA%\HMDM` (or the `data\` folder next to `hmdm.exe` in Portable mode) to permanently remove the local SQLite database, settings, logs, and helper tools.

### 8. Changes & Contact
Updates to this policy are published directly in the open-source repository under `PRIVACY.md`. For privacy questions or security reports, open an issue in the HMDM GitHub repository.

---

## العربية

### 1. ملخص السياسة
برنامج **HMDM** (*هاني منسي داونلود مانجر*) هو مدير تحميلات مفتوح المصدر لنظام ويندوز مع إضافة متصفح مرافقة. نحن نلتزم بالخصوصية الكاملة:

- **صفر تتبع أو تحليلات (Zero Telemetry / Analytics / Tracking):** لا يجمع HMDM أي إحصائيات استخدام، أو تقارير أعطال تلقائية، أو معرّفات إعلانية، أو سجل تصفح.
- **صفر خوادم خارجية:** لا يدير مشروع HMDM أي خوادم سحابية أو حسابات مستخدمين أو قواعد بيانات خارج جهازك.
- **تواصل محلي 100% داخل جهازك فقط:** كل التواصل بين إضافة المتصفح وبرنامج سطح المكتب يتم محليًا عبر **Native Messaging** (`com.hmdm.host`) وقناة **Windows Named Pipe** مخصصة للمستخدم الحالي فقط (`\\.\pipe\hmdm-ipc-<SID>`)، دون فتح أي منفذ `localhost` HTTP RPC.

### 2. البيانات التي تُعالج محليًا
تُعالج البيانات التالية **داخل جهازك فقط**:

- **روابط التحميل وعنوان الصفحة (`Referer`/`Origin`) وعنوان التبويب:** لبدء التحميلات التي تطلبها، وتسمية الملفات بشكل صحيح، وعرض الوسائط المكتشفة في التبويب النشط.
- **ترويسات الطلب والكوكيز المؤقتة:** تُلتقط داخل المتصفح عند طلبك للتحميل فقط حتى يتمكن برنامج `hmdm.exe` المحلي من تحميل الملفات من المواقع التي سجّلت الدخول إليها.
  - داخل المتصفح، تُخزَّن بيانات التبويب المؤقتة في `chrome.storage.session` المتطايرة وتُمسح عند إغلاق التبويب أو التنقل.
  - داخل برنامج سطح المكتب، تُشفَّر الترويسات والكوكيز المؤقتة داخل SQLite عبر **Windows DPAPI (`CryptProtectData`)** المرتبط بحساب ويندوز الخاص بك و**تُمسح فور اكتمال التحميل**، وتُحجب أي بيانات حساسة من السجلات المحلية.
  - لا يقرأ HMDM أو يفك تشفير قواعد بيانات كوكيز Chrome أو Edge المخزنة على القرص إطلاقًا.
- **تفضيلات الواجهة المحلية:** مثل اللغة (`AR`/`EN`)، والسمة (`Warm Daylight`/`Graphite Dark`/`Auto`)، والكثافة، وإعدادات التحميل تُحفظ محليًا في `chrome.storage.local` وفي `%LOCALAPPDATA%\HMDM` (أو داخل مجلد `data\` بجانب `hmdm.exe` في الوضع المحمول).

### 3. حماية حسابات التواصل الاجتماعي (`ACCOUNT_LOCK_SITES`)
لحماية حساباتك الشخصية من التعليق أو تحذيرات النشاط المشبوه، يقوم HMDM تلقائيًا **بحذف الكوكيز وترويسات المصادقة** قبل تمرير أي رابط إلى `yt-dlp` على المنصات المحمية: **Instagram وFacebook وMessenger وLinkedIn وThreads**.

### 4. صلاحيات إضافة المتصفح
| الصلاحية | الغرض المحلي |
| :--- | :--- |
| `nativeMessaging` | التواصل الحصري مع جسر `com.hmdm.host` المثبّت محليًا على جهازك. |
| `storage` | حفظ بيانات الوسائط المؤقتة للتبويب (`storage.session`) وتفضيلات الواجهة (`storage.local`). |
| `tabs` | قراءة رابط وعنوان التبويب النشط عند فتح القائمة أو فحص الجودة أو بدء التحميل. |
| `webRequest` + `<all_urls>` | اكتشاف أنواع ملفات الوسائط والترويسات محليًا داخل المتصفح في التبويب النشط دون إرسال أي بيانات للخارج. |
| `cookies` | قراءة كوكيز الجلسة لحظة بدء التحميل للمواقع التي سجّلت الدخول إليها (باستثناء `ACCOUNT_LOCK_SITES` مع `yt-dlp`) وإرسالها محليًا إلى `hmdm.exe`. |
| `downloads` | تنسيق اعتراض التحميل الاختياري وتجاوز التحميل عبر `Alt+Click` أو الرجوع للمتصفح. |
| `contextMenus` | توفير أوامر القائمة بالزر الأيمن مثل "التحميل عبر HMDM" و"تحميل كل الروابط في الصفحة". |

### 5. الاتصالات الخارجية والأمان المحلي
- **ملفاتك:** تُحمَّل الملفات مباشرة من المواقع أو نظراء BitTorrent الذين تختارهم، وتخضع تلك المواقع لسياسات خصوصيتها الخاصة.
- **تحديث الأدوات المساعدة الاختيارية:** عند تنزيل أو تحديث الأدوات المفتوحة المصدر (`yt-dlp`، `Deno`، `N_m3u8DL-RE`، `FFmpeg`)، يتحقق HMDM من بصمة **SHA-256** الموجودة في `tools.json` قبل فك الضغط أو التشغيل.
- **فحص الأمان المحلي:** يضيف HMDM وسم الأمان **Mark-of-the-Web (`Zone.Identifier`)** لكل ملف مكتمل، ويمكنه تشغيل فحص محلي غير معطِّل عبر **Windows Defender** (`MpCmdRun.exe -Scan -ScanType 3`) دون رفع أي ملف لخارج جهازك.

### 6. عدم تجاوز حماية DRM
صُمم HMDM لتحميل الملفات المتاحة للمستخدم فقط، و**لا يدعم أو يتجاوز** أي حماية **DRM**. عند اكتشاف محتوى محمي يظهر إشعار عربي واضح ويتوقف التحميل.

### 7. الاحتفاظ بالبيانات والحذف
لأن HMDM لا يحتفظ بأي بيانات على خوادم خارجية، يمكنك حذف كل شيء في أي وقت عبر إلغاء تثبيت البرنامج والإضافة وحذف المجلد `%LOCALAPPDATA%\HMDM` (أو مجلد `data\` بجانب `hmdm.exe` في الوضع المحمول).

### 8. التحديثات والتواصل
تُنشر أي تحديثات لهذه السياسة مباشرة داخل المستودع المفتوح المصدر في ملف `PRIVACY.md`. للاستفسارات أو بلاغات الأمان، يُرجى فتح Issue في مستودع HMDM على GitHub.
