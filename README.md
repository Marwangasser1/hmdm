# HMDM — هاني منسي داونلود مانجر (Hany Mansi Download Manager)

**HMDM** (*Hany Mansi Download Manager* — **هاني منسي داونلود مانجر**) هو مشروع مفتوح المصدر لنظام Windows يجمع بين:
1. **قوة وسرعة وواجهة IDM الكلاسيكية** (`hmdm.exe` بعملية واحدة: Main Table + File Info + Reusable Progress Popup Host + System Tray + Category Tree + Queues & Scheduler).
2. **وضع مبسط مخصص لكبار السن (Senior Simple Mode):** زر تحميل واحد واضح بالعربي يظهر فوق أي فيديو (`⬇ تحميل الفيديو`) عبر Popover API مع تحميل تلقائي بصيغة مضمونة التشغيل (`H.264 720p MP4`)، ومنع سكون الجهاز، وإشعار `"افتح الفيديو"` بدون أي نوافذ مزعجة.
3. **أحدث محركات التحميل المفتوحة المصدر:** تغطية شاملة للروابط المباشرة (بمحرك Rust مخصص)، ومنصات الفيديو (`yt-dlp` + `Deno` + `FFmpeg`)، ومواقع الأفلام والمسلسلات (`N_m3u8DL-RE` + `FFmpeg`) مع تحديث ذاتي آمن بتوقيع SHA-256.

> **ملحوظة قانونية وتقنية:** المشروع مخصص لتحميل الملفات والفيديوهات المتاحة للعامة؛ **ولا يدعم أو يتجاوز** أي محتوى محمي بتشفير **DRM** (مثل Netflix أو Shahid VIP أو WatchIt)، ويكشف الحماية مبكرًا ليظهر رسالة عربية واضحة.

---

## Documentation & Governance Index

| الملف | المحتوى |
| :--- | :--- |
| [AGENTS.md](./AGENTS.md) | دستور المشروع الوحيد (القواعد الإلزامية، المعرفات، المحظورات، وسير العمل) + [CLAUDE.md](./CLAUDE.md) |
| [.agents/MEMORY.md](./.agents/MEMORY.md) | ذاكرة المشروع الحية (`[fact]` / `[decision]` / `[workaround]`) |
| [docs/TASKS.md](./docs/TASKS.md) | قائمة المهام التنفيذية التفصيلية من Phase 0 حتى v2.0 |
| [docs/adr/](./docs/adr) | سجلات القرارات المعمارية (`ADR-001` إلى `ADR-005`) |
| [scripts/verify.ps1](./scripts/verify.ps1) | سكريبت التحقق الموحد قبل أي تسليم |
| [01-idm-complete-features.md](./docs/01-idm-complete-features.md) | جرد شامل لكل مميزات IDM، أسلوب تنفيذ كل ميزة تقنيًا، وأولوية التنفيذ النهائية |
| [02-tech-stack-and-tools-research.md](./docs/02-tech-stack-and-tools-research.md) | بحث اختيار اللغة (`Rust + Tauri v2`)، الواجهة (`Svelte 5`)، الأدوات والمكتبات، وخريطة الربط |
| [03-master-plan-and-architecture.md](./docs/03-master-plan-and-architecture.md) | **الخطة النهائية المعتمدة (v2)**، هيكل الـ Monorepo، الأمان، قاعدة البيانات، ومخطط Mermaid الملون |
| [04-opus-review.md](./docs/04-opus-review.md) | المراجعة المعمارية الكاملة من **Claude Opus 5.5 (medium)** |
| [architecture-diagram.html](./docs/architecture-diagram.html) | صفحة العرض لمخطط المعمارية النهائي |

---

## Final Approved Architecture Snapshot

- **Single App Process (`hmdm.exe`, ID: `com.hmdm.app`):** Rust + Tauri v2 (`WebView2`) + **Svelte 5** + Tailwind CSS + SQLite (`WAL` + `rusqlite_migration`).
- **Browser Integration:** Single MV3 Extension (Chrome Web Store + Edge Add-ons in MVP; Firefox AMO in v1.0) with `all_frames: true`, `chrome.storage.session`, `webRequest.onBeforeSendHeaders` (`extraHeaders`) + `cookies.getAll(partitionKey)`, Popover API button + toolbar badge.
- **IPC Bridge:** MV3 Extension (persistent `connectNative` port) ⇄ `hmdm-nmh.exe` (`com.hmdm.host`, `CREATE_BREAKAWAY_FROM_JOB`) ⇄ Windows Named Pipe (`\\.\pipe\hmdm-ipc-<SID>`) ⇄ `hmdm.exe`.
- **Engines:**
  - Direct HTTP/HTTPS: **Custom Rust Engine** (`reqwest` + `rustls` + `rustls-platform-verifier`, `GET Range: bytes=0-` probe, static segments in v0.1 → In-Half Dynamic Split + `FSCTL_SET_SPARSE` in v0.2).
  - HLS/DASH Movie Streams (`.m3u8`/`.mpd`): **`N_m3u8DL-RE`** (pinned) + **`FFmpeg`**.
  - Video Platforms (YouTube/FB/TikTok): **`yt-dlp`** + **`Deno ≥ 2.3`** + **`FFmpeg`** (managed versioned updates in `%LOCALAPPDATA%\HMDM\tools` with SHA-256 verification).
- **Packaging & Safety in MVP:** Per-user NSIS Installer + Tauri Auto-Updater + Windows Job Objects (`KILL_ON_JOB_CLOSE`) + `--` argument hardening + Bidi stripping + Mark-of-the-Web (`IAttachmentExecute`).
