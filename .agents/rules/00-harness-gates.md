# OLEDProtect Parallel Harness Gates

1. **Phase 0 Design Gate (HARD STOP):** Never edit production `crates/` files or open a PR for a UI/architecture redesign until the user has explicitly approved the Design System Blueprint and interactive prototype.
2. **Parallel Swarm Discipline:** Use parallel specialist subagents (medium thinking budget for design & review) rather than a single unreviewed agent pass.
3. **Disjoint Ownership in Phase 2:** Freeze shared workspace contracts in Wave 2A before running Wave 2B implementers in parallel on strictly non-overlapping file paths.
4. **Unanimous 3-Reviewer Gate (Phase 3):** Before marking any PR ready, run 3 independent read-only reviewers in parallel (`Design Fidelity & UX`, `Rust / Win32 Safety & OLED`, `QA / Schema / PII & CI`). Any `BLOCKER` or `MAJOR` finding blocks the PR until resolved and re-verified.
5. **Windows CI Verification:** Never declare Rust changes complete until GitHub Actions `windows-latest` passes `.agents/hooks/audit-static-guards.sh`, `cargo tree -p oledprotect-core` (0 `gpui`), `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, ordered release build (`OLEDProtect.exe` -> `OLEDProtect-Setup.exe` + `OLEDProtect-Portable.exe`), and the zero-file portable `--dry-run` smoke test.
