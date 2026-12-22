---
name: oledprotect-swarm-coordinator
description: Orchestrates OLEDProtect v4.0 5-phase parallel multi-agent workflow (Design Gate -> Wave 2A Contract Freeze -> Parallel Wave 2B Implementers -> Phase 3 Parallel 3-Reviewer Audit -> Windows MSVC CI & PR).
---

# OLEDProtect Swarm Coordinator Runbook

## Phase 0 & 1: Parallel Design Swarm + User HARD STOP
1. Launch read-only design & architecture subagents in parallel (medium thinking budget):
   - `Design System Architect` (Pure `#000000` OLED Black tokens, plain-English 4-tab IA, Live Task Picker, NVIDIA-inspired Setup Wizard)
   - `GPUI & Windows Systems Architect` (5-crate Cargo workspace, 0 MB VRAM core isolation, Seqlock SHM IPC, pure Rust COM/Win32 installer)
   - `Security & Registry Auditor` (zero-shell, zero-log, Portable isolation, 11-check static guard audit)
2. Deliver Design Blueprint (`RequestFeedback: true`) + standalone interactive HTML prototype (`UserFacing: true`).
3. **HARD STOP:** Do NOT touch production `crates/` until the user approves the design.

## Phase 2: Parallel Implementation Squad
1. **Wave 2A (Coordinator):** Freeze shared workspace manifests and contracts (`Cargo.toml`, `crates/oledprotect-core/src/{profile,config,ipc,logger}.rs`, `crates/oledprotect-ui/src/{tokens,theme,state}.rs`).
2. **Wave 2B (Parallel Write Subagents — Disjoint Files):**
   - `impl-a-core-bins`: `crates/oledprotect-core/src/{platform,engine,installer,tray}.rs`, `crates/oledprotect-{app,portable,setup}/src/main.rs`
   - `impl-b-ui-components-setup`: `crates/oledprotect-ui/src/{icons,setup}.rs`, `crates/oledprotect-ui/src/components/*.rs`
   - `impl-c-ui-settings-ci`: `crates/oledprotect-ui/src/{lib,shell,search}.rs`, `crates/oledprotect-ui/src/pages/*.rs`, `.github/workflows/build-windows.yml`, `.gitignore`, `README.md`, `AGENTS.md`, `.agents/**`
3. **Wave 2C (Coordinator):** Remove legacy files, integrate, run `bash .agents/hooks/audit-static-guards.sh`, push feature branch, verify green `windows-latest` CI.

## Phase 3: Parallel 3-Reviewer Audit Swarm (Read-Only)
Invoke 3 fresh read-only reviewers in parallel (`oledprotect-parallel-review` skill). Every reviewer emits a structured scorecard with `verdict: PASS | BLOCK`. Fix any `BLOCKER` or `MAJOR`, re-run CI, and re-verify before Phase 4.

## Phase 4: Merge Gate
Open/update PR into `main` with the 3/3 PASS review scorecard and green `windows-latest` CI run URL.
