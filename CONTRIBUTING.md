# Contributing to OLEDProtect

Thank you for your interest in contributing to **OLEDProtect**.

## License

All contributions are licensed under the repository's **MIT + NO CLAUDE License (`MITNC-1.0`)** — see [LICENSE](LICENSE). Every Rust source file under `crates/` must begin with:

```rust
// SPDX-License-Identifier: LicenseRef-MITNC-1.0
```

## Core Architecture & Non-Negotiable Invariants

Please review [AGENTS.md](AGENTS.md) before making substantial changes. Key invariants enforced by CI:

1. **0 MB GPU VRAM Tray Daemon:** `crates/oledprotect-core` must never depend on `gpui` or `gpui_platform`.
2. **Pure `#000000` OLED Black UI:** All windows use `ThemePalette::oled()` and `WindowBackgroundAppearance::Opaque`; no raw hex color literals outside `crates/oledprotect-ui/src/theme.rs`.
3. **Pure Rust Win32/COM Only:** No external script files or shell interpreters.
4. **Registry & Portable Safety:** Never touch `HKLM` or `HKCU\...\Run`; Portable mode performs zero OS integration writes.
5. **Zero-Log by Default:** Do not create log files or folders unless `--debug` or Debug Mode is explicitly enabled.
6. **Documented `unsafe`:** Every `unsafe` block/fn/impl in `crates/` requires a `// SAFETY:` comment within 3 preceding lines.
7. **Zero PII:** Never commit personal emails, usernames, or hardcoded local paths.

## Local Verification

Before opening a pull request, run:

```bash
bash .agents/hooks/audit-static-guards.sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Pull Request Workflow

1. Fork or branch from `main` using a descriptive branch name (e.g. `feat/...`, `fix/...`, `chore/...`).
2. Keep commits focused and clean (`main` enforces linear history via Squash or Rebase merge).
3. Open a pull request against `main` and fill out the PR checklist.
4. Ensure the `Windows x64 (MSVC + GPUI)` CI check passes before merging.
