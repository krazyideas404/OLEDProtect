# OLEDProtect — Repository Constitution & Parallel Multi-Agent Harness

OLEDProtect v4.0 is a native Windows 11 OLED panel protection application written in **pure Rust** with Zed's **GPUI `0.3.0`** framework and **`windows` `0.62`**.
- **Sole Author:** Satheesh Kumar Sekar
- **License:** MIT + NO CLAUDE License (`MITNC-1.0`, `SPDX-License-Identifier: LicenseRef-MITNC-1.0`)
- **Zero PII:** Never include personal emails, usernames, drive letters, or hardcoded local paths anywhere in code, scripts, tests, or docs.

## Workspace Architecture (5 Crates, 2 Release Deliverables)

1. `crates/oledprotect-core` — Zero-GPUI pure Rust + Win32/COM library (`profile`, `config`, `ipc`, `logger`, `platform`, `engine`, `installer`, `tray`). Guarantees **0 MB GPU VRAM** in the background tray daemon.
2. `crates/oledprotect-ui` — Pure `#000000` OLED Black GPUI `0.3.0` UI library: 4-tab Settings window (`Protection`, `Exemptions`, `Apps & Rules` with Live Task Picker + Browse `.exe…`, `Diagnostics`) + NVIDIA-inspired `640×460` Setup & Uninstall wizard.
3. `crates/oledprotect-app` (`OLEDProtect.exe`) — Installed dual-mode binary (default: 0 MB GPU VRAM tray daemon; `--settings`: GPUI Settings; `--dry-run`; `--debug`).
4. `crates/oledprotect-portable` (`OLEDProtect-Portable.exe`) — Standalone zero-install portable binary with isolated runtime namespaces, zero OS writes, and zero-file startup/dry-run.
5. `crates/oledprotect-setup` (`OLEDProtect-Setup.exe`) — Standalone native GPUI Setup & Uninstall wizard embedding `OLEDProtect.exe` via `include_bytes!`.

Release deliverables are strictly: `OLEDProtect-Setup.exe`, `OLEDProtect-Portable.exe`, and `SHA256SUMS.txt`.

## Mandatory Multi-Agent Delivery Pipeline (No Single-Agent Unreviewed PRs)

All non-trivial UI, architecture, or system changes MUST follow the 5-phase parallel harness documented under `.agents/skills/`:

1. **Phase 0 — User Design Gate (HARD STOP):** Before editing production code for any UI or architectural redesign, produce a Design System Blueprint + interactive prototype and obtain explicit user approval.
2. **Phase 1 — Parallel Design Swarm (Medium Thinking Budget):** Run Design System Architect, GPUI/Windows Systems Architect, and Security/Registry Auditor in parallel.
3. **Phase 2 — Parallel Implementation Squad (Disjoint Ownership):**
   - **Wave 2A (Coordinator):** Freeze shared workspace manifests and contracts (`profile.rs`, `config.rs`, `ipc.rs`, `logger.rs`, `tokens.rs`, `theme.rs`, `state.rs`).
   - **Wave 2B (Parallel Implementers):** Strictly disjoint file ownership (`Core/Win32/Tray`, `UI Components + Setup Wizard`, `UI Settings Pages/Shell + CI/Harness/Docs`).
   - **Wave 2C (Coordinator):** Integrate, run `.agents/hooks/audit-static-guards.sh`, and verify green `windows-latest` MSVC CI (`cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, ordered release build, payload integrity & zero-file portable smoke test).
4. **Phase 3 — Parallel Code & Design Review Swarm (3 Independent Read-Only Reviewers):**
   - **Reviewer 1 (`Design Fidelity & UX`)**: Pure `#000000` OLED Black only (zero Mica/Acrylic/Glass material switchers), zero raw hex outside `theme.rs`, expanded 4-tab sidebar (`Protection`, `Exemptions`, `Apps & Rules`, `Diagnostics`), Live Task Picker + Browse `.exe…`, 100% dual hover explanations, confirmation modals on destructive actions.
   - **Reviewer 2 (`Rust / Win32 Safety & OLED`)**: Tray daemon has **0 MB GPU VRAM** (verified via `cargo tree -p oledprotect-core`), zero external shells/scripts, zero `HKLM`/`HKCU\...\Run` writes, `// SAFETY:` on `unsafe`, lock-free Seqlock SHM IPC, off-thread `ConfigWriter`, zero-log by default (`--debug` opt-in).
   - **Reviewer 3 (`QA / Schema / PII & CI`)**: Zero legacy tokens/scripts/PII, unit tests & smoke tests passing, pure `shell: bash` `windows-latest` MSVC CI + clippy green.
5. **Phase 4 — Merge Gate:** Ready PR only after unanimous `3/3 PASS` from Phase 3 reviewers + green `windows-latest` CI.

## Non-Negotiable Technical Invariants
- **Pure `#000000` OLED Black Only:** Every window uses `ThemePalette::oled()` and `WindowBackgroundAppearance::Opaque`. Zero translucent backdrop or material switchers.
- **0 MB GPU VRAM Daemon:** `oledprotect-core` NEVER depends on `gpui` or `gpui_platform`.
- **Zero External Shells/Scripts:** Native Win32/COM only (COM `ITaskService`, `IShellLinkW`, `IFileOpenDialog`, `MoveFileExW`, `CreateFileMappingW`).
- **Zero-Log by Default:** No log file or folder is created unless `--debug` CLI or explicit Debug Mode toggle is enabled; `Open Debug Log` never creates an empty file.
- **Registry Safety:** Never touch `HKLM` or `HKCU\...\Run`. Installed mode touches only `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\OLEDProtect` (removed cleanly on uninstall) and backed-up taskbar auto-hide (`backup_state.json`). Portable mode touches zero OS integration state.
