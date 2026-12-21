# StillGuard — Repository Constitution & Parallel Multi-Agent Harness

StillGuard is a native Windows 11 OLED panel protection application written in **Rust** with Zed's **GPUI `0.3.0`** framework and **`windows` `0.62`**.
- **Sole Author:** Satheesh Kumar Sekar
- **License:** MIT + NO CLAUDE License (`MITNC-1.0`, `SPDX-License-Identifier: LicenseRef-MITNC-1.0`)
- **Zero PII:** Never include personal emails, usernames, drive letters, or hardcoded local paths anywhere in code, scripts, tests, or docs.

## Mandatory Multi-Agent Delivery Pipeline (No Single-Agent Unreviewed PRs)

All non-trivial UI, architecture, or system changes MUST follow the 5-phase parallel harness documented under `.agents/skills/`:

1. **Phase 0 — User Design Gate (HARD STOP):** Before editing production code for any UI or architectural redesign, produce a Design System Blueprint + interactive prototype and obtain explicit user approval.
2. **Phase 1 — Parallel Design Swarm (Medium Thinking Budget):** Run Design System Architect, GPUI/Windows Systems Architect, and Security/Registry Auditor in parallel.
3. **Phase 2 — Parallel Implementation Squad (Disjoint Ownership):**
   - **Wave 2A (Coordinator):** Freeze shared types/contracts (`config.rs`, `ipc.rs`, `ui/tokens.rs`, `ui/theme.rs`, `ui/state.rs`).
   - **Wave 2B (Parallel Implementers):** Strictly disjoint file ownership (`Core/Win32/Tray`, `UI Components`, `UI Pages/Shell`).
   - **Wave 2C (Coordinator):** Integrate, run static audits, and verify green `windows-latest` MSVC CI (`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`).
4. **Phase 3 — Parallel Code & Design Review Swarm (3 Independent Read-Only Reviewers):**
   - **Reviewer 1 (`Design Fidelity & UX`)**: Pure `#000000` OLED + Smoked Mica-Glass tokens, zero raw hex outside `theme.rs`, 100% dual hover explanations, zero raw JSON editing, confirmation modals on destructive actions.
   - **Reviewer 2 (`Rust / Win32 Safety & OLED`)**: Tray daemon has **0 MB GPU VRAM** (zero `gpui` linkage in daemon mode), zero `HKLM`/`HKCU\...\Run` writes, `// SAFETY:` on `unsafe` blocks, zero blocking calls on GPUI UI thread, `TaskbarCreated` tray recovery.
   - **Reviewer 3 (`QA / Schema / PII & CI`)**: 100% backward compatibility with legacy 28-key `config.json`, zero PII/hardcoded paths, unit tests passing, green `windows-latest` MSVC CI + clippy.
5. **Phase 4 — Merge Gate:** Ready PR only after unanimous `3/3 PASS` from Phase 3 reviewers + green `windows-latest` CI.

## Non-Negotiable Technical Invariants
- **Two-Mode Single Binary:** Default mode (`StillGuard.exe`) is pure Win32 (`Shell_NotifyIconW`, **0 MB GPU VRAM**); `--settings` runs GPUI `0.3.0` on DirectX 11 and frees 100% of VRAM on close.
- **Registry Safety:** Never touch `HKLM` or `HKCU\...\Run`. Only touch `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\StillGuard` (deleted cleanly on uninstall) and documented taskbar auto-hide (`SHAppBarMessage` + `StuckRects3`, backed up/restored via `backup_state.json`).
- **Windows MSVC Verification:** Always verify via GitHub Actions `windows-latest` (`Build Windows (Rust + GPUI)`).
