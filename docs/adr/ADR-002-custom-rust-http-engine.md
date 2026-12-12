# ADR-002: Custom Rust Direct HTTP Engine (`reqwest` + `rustls-platform-verifier`)

- **Status:** Accepted (2026-12-11, post-Opus 5.5 review)

## Context
Direct downloads need resume safety, multi-connection speed, dynamic splitting, and reliable HTTPS on Egyptian home Windows PCs (which often run Kaspersky/ESET HTTPS scanning). Draft v1 proposed `wreq` (BoringSSL) and considered `aria2c` as MVP fallback.

## Decision
1. **Drop `wreq` / BoringSSL** for MVP and v1.0 (avoids CMake/NASM/LLVM Windows build friction; TLS impersonation for edge Cloudflare cases is handled by `yt-dlp --impersonate`).
2. **Drop `aria2c` completely** (stale since 2023, requires open localhost HTTP RPC port, Windows Unicode/long-path issues, extra unsigned binary AV trigger).
3. **Build Custom Rust HTTP Engine** using `reqwest` + `rustls` + **`rustls-platform-verifier`** (with `ring` crypto) so Windows root certificates (including AV MITM certs) work cleanly:
   - **v0.1 MVP:** `GET` with `Range: bytes=0-` probe (kept directly as Segment 1 — never `HEAD` probe), `N` static segments, per-segment resume, exponential backoff, `429`/`503` connection cap.
   - **v0.2:** Open-ended range Dynamic In-Half Splitting + `FSCTL_SET_SPARSE` before `set_len()` on NTFS (avoids multi-second NTFS zero-fill stalls) + FAT32 4 GB volume check.
   - **Crash safety:** `FlushFileBuffers` before SQLite segment commits (every 2–5s) + re-download last ~64 KB per segment on resume.

## Consequences
- Smooth pure-Rust Windows compilation, single engine path, and true IDM-style single-use token preservation.
