# دليل نشر إضافة HMDM على Microsoft Edge Add-ons (مجانًا)

> تم استبعاد متجر Chrome Web Store المدفوع ($5)، واعتماد **Microsoft Edge Add-ons** فقط مجانًا لتثبيت معرّف رسمي ثابت (`Edge Extension ID`) يمنع تحذيرات وضع المطور للمستخدم النهائي.

---

## 1) ملفات الرفع الجاهزة على جهازك
تُنشأ هذه الملفات تلقائيًا عبر السكربت [pack-edge-extension.ps1](../scripts/pack-edge-extension.ps1):
1. **ملف الإضافة (ZIP):** `dist/hmdm-edge-extension-v0.1.0.zip` *(يحتوي على `manifest.json` في الجذر مباشرة)*
2. **أيقونة المتجر المطلوبة (`300×300` PNG):** `dist/edge-store-logo-300x300.png`

---

## 2) خطوات التسجيل والرفع في Partner Center (مجانًا بالكامل)
1. افتح لوحة مطوري Edge من هنا:
   `https://partner.microsoft.com/dashboard/microsoftedge`
2. سجّل الدخول بحساب Microsoft الشخصي وأكمل التسجيل المجاني لبرنامج **Microsoft Edge**.
3. اضغط **Create new extension** ثم ارفع ملف `dist/hmdm-edge-extension-v0.1.0.zip`.
4. انسخ البيانات التالية في صفحات المتجر (**Properties**, **Store listings**, **Privacy/Notes for certification**).

---

## 3) بيانات المتجر الجاهزة للنسخ واللصق (Copy / Paste)

### أ) القائمة الإنجليزية (English — Default)
- **Name:** `HMDM Browser Integration`
- **Short description:**
  `Connects Microsoft Edge downloads and web media streams securely to the HMDM desktop manager on Windows.`
- **Category:** `Productivity`
- **Detailed description:**
  ```text
  HMDM Browser Integration links Microsoft Edge with HMDM (Hany Mansi Download Manager), a local Windows desktop download utility.

  Features:
  - Detects standard web video/audio streams and direct downloadable files on the active tab.
  - Provides a clean, unobtrusive toolbar popup and in-page download button with English (LTR) and Arabic (RTL) support plus Warm Daylight / Graphite Dark / Auto themes.
  - Passes user-initiated download requests exclusively to the locally installed Windows Native Messaging host (com.hmdm.host) with strict local permission boundaries.
  - Clearly identifies DRM-protected media streams as unsupported rather than attempting bypass.

  Note: Requires the open-source HMDM Windows desktop application installed locally by the user.
  ```

### ب) القائمة العربية (Arabic — Optional Listing)
- **Name:** `تكامل متصفح HMDM`
- **Short description:**
  `يربط تحميلات المتصفح وروابط الفيديو ببرنامج HMDM المحلي على ويندوز بضغطة واحدة.`

---

## 4) مبررات الصلاحيات للمراجعين (Permission Justifications)
انسخ هذه المبررات في خانات **Certification notes / Justification**:

- **`nativeMessaging`:**
  Used solely to send user-initiated download requests and status checks to the local `com.hmdm.host` Windows Native Messaging bridge installed by the user. No remote API or localhost HTTP port is used.
- **`webRequest` + `<all_urls>`:**
  Used locally inside the browser to observe HTTP response Content-Type and request Referer/Origin metadata for downloadable media URLs on the active tab, so the user can hand off legitimate direct or HLS/DASH downloads with required request headers and filter short pre-roll clips. Nothing is sent externally.
- **`cookies`:**
  Used only at the moment the user clicks Download to include session cookies required by the user's own authenticated site so the local Windows desktop app can fetch the file the user is authorized to access. Cookies are never sent to any external server or analytics service.
- **`storage`:**
  Stores temporary per-tab stream metadata in volatile `chrome.storage.session` (cleared on tab close/navigation) and user UI preferences (`hmdmUiLang`, `hmdmUiTheme`) in `chrome.storage.local`.
- **`tabs`:**
  Reads the active tab URL and title only when the user opens the popup or clicks Download so downloaded files receive clean titles and Referer context.

### ملاحظات الاختبار للمراجع (Notes for Certification)
```text
This extension is a companion bridge for the local Windows desktop app HMDM (Hany Mansi Download Manager). Without the desktop host installed, opening any http/https page still verifies the popup UI, Language switcher (EN/Arabic), Theme switcher (Auto/Daylight/Graphite), and passive stream detection without errors. With HMDM installed locally, clicking Download sends an enqueue_download message over Windows Native Messaging (com.hmdm.host). Zero user data or telemetry ever leaves the user's Windows device.
```

### سياسة الخصوصية (Privacy Policy Summary)
- The extension operates 100% locally inside Microsoft Edge.
- It collects NO analytics, NO browsing history telemetry, and transmits NO data to any third-party servers.
- Captured headers and cookies exist strictly in local session memory (`chrome.storage.session`) or encrypted locally via Windows DPAPI inside `%LOCALAPPDATA%\HMDM` solely during an active download.

---

## 5) بعد صدور الـ Edge Extension ID من المتجر
1. انسخ الـ ID المكون من 32 حرفًا من Partner Center.
2. فك التعليق وأضفه في ملف [hooks.nsh](../apps/desktop/src-tauri/nsis/hooks.nsh):
   ```nsi
   WriteRegStr HKCU "Software\Microsoft\Edge\Extensions\<EDGE_EXT_ID>" "update_url" "https://edge.microsoft.com/extensionwebstorebase/v1/crx"
   ```
3. وأضف `"chrome-extension://<EDGE_EXT_ID>/"` إلى `allowed_origins` داخل `com.hmdm.host.json` في `hooks.nsh` و[register-nmh-dev.ps1](../scripts/register-nmh-dev.ps1).
