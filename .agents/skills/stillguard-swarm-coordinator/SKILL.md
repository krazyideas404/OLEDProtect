---
name: stillguard-swarm-coordinator
description: Orchestrates StillGuard's 5-phase parallel multi-agent workflow (Design Gate -> Wave 2A Contract Freeze -> Parallel Wave 2B Implementers -> Phase 3 Parallel 3-Reviewer Audit -> Windows MSVC CI & PR).
---

# StillGuard Swarm Coordinator Runbook

## Phase 0 & 1: Parallel Design Swarm + User HARD STOP
1. Launch read-only design & architecture subagents in parallel (medium thinking budget):
   - `Design System Architect` (tokens, layout, Cider × WinUI 3 × Apple Glass OLED spec)
   - `GPUI & Windows Systems Architect` (GPUI `0.3.0` capabilities, modular tree, DWM/IPC feasibility)
   - `Agent Harness & Code Reviewer` (audit existing codebase + define review rubric)
2. Deliver Design Blueprint (`RequestFeedback: true`) + standalone interactive HTML prototype (`UserFacing: true`).
3. **HARD STOP:** Do NOT touch `src/` until the user approves the design.

## Phase 2: Parallel Implementation Squad
1. **Wave 2A (Coordinator):** Define shared public types/signatures in `Cargo.toml`, `config.json`, `src/ipc.rs`, `src/ui/tokens.rs`, `src/ui/theme.rs`, `src/ui/state.rs`.
2. **Wave 2B (Parallel Write Subagents — Disjoint Files):**
   - `impl-core-win32`: `src/config.rs`, `src/ipc.rs`, `src/platform.rs`, `src/engine.rs`, `src/tray.rs`, `src/installer.rs`, `src/main.rs`
   - `impl-ui-components`: `src/ui/tokens.rs`, `src/ui/theme.rs`, `src/ui/icons.rs`, `src/ui/components/*.rs`
   - `impl-ui-pages`: `src/ui/state.rs`, `src/ui/search.rs`, `src/ui/pages/*.rs`, `src/ui/shell.rs`, `src/ui/mod.rs`
3. **Wave 2C (Coordinator):** Integrate, run `.agents/hooks/audit-static-guards.sh`, push feature branch, verify green `windows-latest` CI (`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`).

## Phase 3: Parallel 3-Reviewer Audit Swarm (Read-Only)
Invoke 3 fresh read-only reviewers in parallel (`stillguard-parallel-review` skill). Every reviewer emits a structured scorecard with `verdict: PASS | BLOCK`. Fix any `BLOCKER` or `MAJOR`, re-run CI, and re-verify before Phase 4.

## Phase 4: Merge Gate
Open/update PR into `main` with the 3/3 PASS review scorecard and green `windows-latest` CI run URL.
