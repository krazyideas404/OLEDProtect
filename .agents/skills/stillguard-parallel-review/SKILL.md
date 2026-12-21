---
name: stillguard-parallel-review
description: Runs StillGuard's Phase 3 independent 3-reviewer parallel audit (Design Fidelity & UX, Rust/Win32 Safety & OLED, and QA/Schema/PII/CI) and produces a mandatory sign-off scorecard before any PR is declared ready.
---

# StillGuard Parallel 3-Reviewer Audit

Launch **3 independent read-only subagents concurrently** against the current branch HEAD:

1. **Reviewer 1 — Design Fidelity & UX (`DUX-01..04`)**
   - `DUX-01`: 100% of interactive controls wire both `HoverTooltipView` and instant non-truncated Inspector Dock.
   - `DUX-02`: Zero raw hex color literals outside `src/ui/theme.rs`; Pure `#000000` OLED core + smoked Mica-Glass preserved.
   - `DUX-03`: 4 consolidated tabs (`Protection`, `Exemptions`, unified `Apps & Media` Master-Detail, `System & Live`), Cider Mini-Rail + Floating Telemetry Dock, Instant Auto-Apply + `Ctrl+Z` Undo pill.
   - `DUX-04`: Real clipboard/cursor text inputs (`Ctrl+C/V/X/A`, arrows), confirmation modals on `Uninstall` & `Reset Defaults`, zero raw JSON editing needed.

2. **Reviewer 2 — Rust / Win32 Safety & OLED (`RWO-01..04`)**
   - `RWO-01`: Daemon path (`main.rs` default → `tray.rs`) imports zero `gpui`/`gpui_platform` (**0 MB GPU VRAM**).
   - `RWO-02`: Zero `HKLM` or `HKCU\...\Run` writes anywhere in `src/` or `scripts/`.
   - `RWO-03`: Every `unsafe` block has a `// SAFETY:` rationale; `IsHungAppWindow` guards `AttachThreadInput`; `TaskbarCreated` tray recovery wired; zero blocking Win32/PowerShell/WASAPI calls on GPUI UI thread.
   - `RWO-04`: Tray ↔ Settings IPC (`src/ipc.rs`) syncs Pause/Resume/Reload cleanly; single-instance `--settings` guard active.

3. **Reviewer 3 — QA / Schema / PII & CI (`QSC-01..03`)**
   - `QSC-01`: Legacy 28-key `config.json` backward compatibility + new optional `uiMaterial` tested; `NaN`/bounds normalization tested.
   - `QSC-02`: Zero PII, hardcoded user paths, or personal emails anywhere in repo.
   - `QSC-03`: GitHub Actions `windows-latest` passed `cargo test`, `cargo clippy --all-targets -- -D warnings`, and `cargo build --release`.

**Gate Rule:** All 3 reviewers must return `PASS` (0 `BLOCKER`, 0 `MAJOR`) on the exact HEAD commit SHA.
