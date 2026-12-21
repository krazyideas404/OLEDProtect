---
description: Enforces StillGuard's Phase 0 User Design Approval HARD STOP, parallel multi-agent implementation, and unanimous 3-reviewer Phase 3 gate.
trigger: always_on
---

# StillGuard Parallel Harness Gates

1. **Phase 0 Design Gate (HARD STOP):** Never edit production `src/` files or open a PR for a UI/architecture redesign until the user has explicitly approved the Design System Blueprint and interactive prototype.
2. **Parallel Swarm Discipline:** Use parallel specialist subagents (medium thinking budget for design & review) rather than a single unreviewed agent pass.
3. **Disjoint Ownership in Phase 2:** Freeze shared contracts in Wave 2A before running Wave 2B implementers in parallel on strictly non-overlapping file paths.
4. **Unanimous 3-Reviewer Gate (Phase 3):** Before marking any PR ready, run 3 independent read-only reviewers in parallel (`Design Fidelity & UX`, `Rust / Win32 Safety & OLED`, `QA / Schema / PII & CI`). Any `BLOCKER` or `MAJOR` finding blocks the PR until resolved and re-verified.
5. **Windows CI Verification:** Never declare Rust changes complete until GitHub Actions `windows-latest` passes `cargo test`, `cargo clippy --all-targets -- -D warnings`, and `cargo build --release`.
