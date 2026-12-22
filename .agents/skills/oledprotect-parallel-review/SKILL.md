---
name: oledprotect-parallel-review
description: Runs OLEDProtect v4.0 Phase 3 independent 3-reviewer parallel audit (Design Fidelity & UX, Rust/Win32 Safety & OLED, and QA/Schema/PII/CI) and produces a mandatory sign-off scorecard before any PR is declared ready.
---

# OLEDProtect Parallel 3-Reviewer Audit

Launch **3 independent read-only subagents concurrently** against the current branch HEAD:

1. **Reviewer 1 — Design Fidelity & UX (`DUX-01..05`)**
   - `DUX-01`: Pure `#000000` OLED Black only (`ThemePalette::oled()`, `Opaque` window background, zero translucent backdrop/material switchers); zero raw hex color literals outside `crates/oledprotect-ui/src/theme.rs`.
   - `DUX-02`: Expanded-by-default 4-tab sidebar (`Protection`, `Exemptions`, `Apps & Rules`, `Diagnostics`) + plain-English copy budget + 100% dual hover (`HoverTooltipView` + non-truncated `render_inspector_dock`).
   - `DUX-03`: Live Task Picker + off-thread `Browse .exe…` + clean conflict-resolving `assign_exe_clean` in `Apps & Rules`, plus `Ctrl+Z` undo & full UTF-8 cursor/clipboard editing.
   - `DUX-04`: Diagnostics tab shows live 3-tile monitor, Installed vs Portable OS integration card, and collapsed Debug Mode drawer where `Open Debug Log` is disabled when no log exists and never creates an empty file.
   - `DUX-05`: Confirmation modals on `Reset Defaults` & `Uninstall`; NVIDIA-inspired `640×460` Setup/Uninstall wizard clean and consistent.

2. **Reviewer 2 — Rust / Win32 Safety & OLED (`RWO-01..05`)**
   - `RWO-01`: `oledprotect-core` has zero `gpui`/`gpui_platform` linkage (`cargo tree -p oledprotect-core`) — **0 MB GPU VRAM** in tray daemon.
   - `RWO-02`: Zero external shell/script invocations; zero `HKLM` or `HKCU\...\Run` writes; isolated Installed vs Portable namespaces (`RuntimeProfile`).
   - `RWO-03`: Every `unsafe` block/impl/fn carries `// SAFETY:`; `IsHungAppWindow` guards `AttachThreadInput`; `TaskbarCreated` tray recovery wired.
   - `RWO-04`: Zero blocking calls on GPUI UI thread (off-thread `ConfigWriter`, off-thread startup init batch, single-flight `TELEMETRY_IN_FLIGHT`, lazy Raw Input start only when daemon disconnected, `action_epoch` anti-flicker guard).
   - `RWO-05`: Zero-log by default (`log_enabled: false`, `--debug` dual-gate, bounded non-blocking rotating logger).

3. **Reviewer 3 — QA / Schema / PII & CI (`QSC-01..04`)**
   - `QSC-01`: `bash .agents/hooks/audit-static-guards.sh` passes 11/11 checks (zero legacy brand/symbol tokens, zero `.ps1`/`.bat`, zero PII).
   - `QSC-02`: Lenient JSON config deserialization, `NaN`/bounds normalization, Seqlock SHM concurrency test, and Task Picker conflict tests pass.
   - `QSC-03`: Pure `shell: bash` `windows-latest` CI passes `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, ordered payload build, payload size gate, and zero-file `OLEDProtect-Portable.exe --dry-run` smoke test.
   - `QSC-04`: Release deliverables contain strictly `OLEDProtect-Setup.exe`, `OLEDProtect-Portable.exe`, and verified `SHA256SUMS.txt`.

**Gate Rule:** All 3 reviewers must return `PASS` (0 `BLOCKER`, 0 `MAJOR`) on the exact HEAD commit SHA.
