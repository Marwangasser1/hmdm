# ADR-001: Single-Process Rust + Tauri v2 + Svelte 5 Architecture

- **Status:** Accepted (2026-12-11, post-Opus 5.5 review)

## Context
HMDM needs IDM-class multi-window capability (Main window, File Info, Progress Popup Host, Complete dialog, Tray), unified EN/AR localization, low idle RAM in background tray, and safe multithreaded downloading on Windows.

## Decision
1. **Single process (`hmdm.exe`)** built with **Rust + Tauri v2 (`WebView2`) + Svelte 5 + Tailwind CSS + SQLite WAL (`rusqlite` bundled + `rusqlite_migration`)**. Do NOT split a separate background daemon process.
2. **Tray-first WebView lifecycle:** Keep `hmdm.exe` alive with zero WebViews via `prevent_exit()` (~8–15 MB RAM idle); destroy hidden Main Window ~60s after close; use one reusable **Popup Host** window in v0.2 (per-download popups capped at 3); when `one_click_download` is enabled in Options, skip desktop popups and rely on browser badge + Windows Toast.
3. Throttle progress events to **4–10 Hz** batched via Tauri `Channel`.
4. **Unified Design System:** One **IDM Classic** workspace layout with **Warm Daylight**, **Graphite Dark**, and **Auto** (Windows system-following) color themes shared across desktop and extension, plus an independent `EN (LTR)` / `العربية (RTL)` toggle.

## Consequences
- Eliminates dual-process lifecycle/IPC bugs and heavy ~250 MB multi-WebView spikes.
- `rustup` (MSVC target) + VS 2022 C++ Build Tools + `bun` are required for building.
