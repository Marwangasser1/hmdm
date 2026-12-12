# HMDM Project Memory

- `[fact]` **Brand:** `HMDM` (*Hany Mansi Download Manager* / هاني منسي داونلود مانجر), repo `C:\Users\Gasser\1_GitHub\hmdm`, binaries `hmdm.exe` (`com.hmdm.app`) & `hmdm-nmh.exe` (`com.hmdm.host`), pipe `\\.\pipe\hmdm-ipc-<SID>`.
- `[fact]` **Machine Toolchains (2026-12-12):** Rust `1.100.1` (`cargo`, `rustfmt`, `clippy`), MSVC 2019 BuildTools (`14.29.30133`) + Windows SDK `10.0.19041.0`, `bun`, `node`, `python` 3.13, `dotnet`, `git`. Sidecars (`yt-dlp`, `Deno >= 2.3`, `N_m3u8DL-RE`, `FFmpeg`) managed under `%LOCALAPPDATA%\HMDM\tools\`.
- `[workaround]` **MSVC 2019 & Rustls:** `vswhere` skips VS 2019 BuildTools on this host, so `scripts/verify.ps1` auto-loads `vcvars64.bat` before `cargo`; in `core-engine/src/tools.rs`, `rustls::crypto::ring::default_provider()` carries `#[allow(deprecated)]` per ADR-002 to avoid CMake/NASM build friction.
- `[decision]` **Architecture Locked (Post-Opus 5.5 Review):** See `docs/adr/ADR-001` through `ADR-005` and `docs/03-master-plan-and-architecture.md`. No `wreq`, no `aria2c`, no `Bun`, no separate daemon.
- `[decision]` **Workflow & Skills:** Use `test-driven-development`, `systematic-debugging`, `subagent-driven-development`, and `scripts/verify.ps1` gate. Do NOT use `planning-with-files` or `spec-kit-workflow`.
- `[fact]` **Current Milestone:** Phase 0 Complete — workspace, `core-engine` Tools Manager (`reqwest` + `rustls-platform-verifier`), `nmh-bridge` + `breakaway_e2e`, Tauri v2 tray/60s lifecycle + Svelte 5 UI, MV3 extension, CI, and live `hmdm-nmh.exe` -> `hmdm.exe` wake+survival smoke test all green.
- `[fact]` **Next Step:** MVP v0.1 (`1.1` Security & Sanitization Library + Golden Fixtures in `tests/fixtures/`).
