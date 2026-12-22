---
description: Enforces Win32 safety, 0 MB GPU VRAM tray isolation, pure Rust COM/Win32 (zero external shells), zero-log by default, and non-blocking UI threading when editing crates/oledprotect-core/**.
trigger: model_decision
---

# OLEDProtect v4.0 Win32, OLED & System Invariants

- **0 MB VRAM Tray Isolation:** `crates/oledprotect-core/**` MUST NEVER import `gpui` or `gpui_platform` (enforced via `cargo tree -p oledprotect-core` in CI).
- **Pure Rust + Win32/COM Only:** Never spawn external script or shell interpreters. Use native COM `ITaskService` for Task Scheduler logon startup, `IShellLinkW` for Start Menu shortcuts, `IFileOpenDialog` for Browse `.exe…`, `MoveFileExW` for atomic replacement, and `CreateFileMappingW` for Seqlock SHM IPC.
- **Registry Safety:** Never write to `HKLM` or `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Installed mode registers only `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\OLEDProtect` (removed cleanly on uninstall) and per-user Task Scheduler task `OLEDProtect_AutoStart`. Portable mode never touches Windows registry, Task Scheduler, or Start Menu.
- **Zero-Log by Default:** `AppConfig::default().log_enabled == false`. `logger::log_debug` short-circuits with zero allocations and zero filesystem writes unless `--debug` CLI or explicit `cfg.log_enabled == true` is active.
- **Lock-Free IPC & Coalescing Persistence:** Daemon publishes runtime state over Seqlock Named Shared Memory (`Local\OLEDProtect_RuntimeState` / `_Portable`) with zero disk polling; Settings persists via off-thread coalescing `ConfigWriter` (never synchronous `save_to_file` on UI thread).
- **Unsafe Hygiene & Tray Reliability:** Every `unsafe` block/impl/fn must document its invariant with `// SAFETY:`. Guard `AttachThreadInput` with `IsHungAppWindow`; listen for `TaskbarCreated` to recover after `explorer.exe` restarts; call `PostMessageW(hwnd, WM_NULL, 0, 0)` after `TrackPopupMenu`.
