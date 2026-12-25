## Summary
<!-- Describe what this PR changes and why. -->

## Related Issue
<!-- Link any related issue, e.g., Fixes #123 -->

## Verification
- [ ] `bash .agents/hooks/audit-static-guards.sh` passes (11/11 checks)
- [ ] `cargo test --workspace` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `oledprotect-core` maintains 0 MB GPU VRAM isolation (zero `gpui` linkage)
- [ ] UI changes preserve Pure `#000000` OLED Black (`ThemePalette::oled()`) with zero raw hex literals outside `theme.rs`
- [ ] Zero PII, personal paths, or legacy tokens introduced
- [ ] Changes comply with `LICENSE` (`MITNC-1.0`)
