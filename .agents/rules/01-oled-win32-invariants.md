---
description: Enforces Win32 safety, 0 MB GPU VRAM tray isolation, zero HKLM/Run registry touches, and non-blocking UI threading when editing src/platform.rs, engine.rs, tray.rs, installer.rs, ipc.rs, or config.rs.
trigger: model_decision
---

# StillGuard Win32, OLED & System Invariants

- **0 MB VRAM Tray Isolation:** `src/tray.rs`, `src/engine.rs`, `src/platform.rs`, `src/installer.rs`, `src/ipc.rs`, and `src/config.rs` MUST NEVER import `gpui` or `gpui_platform`.
- **Registry Safety:** Never write to `HKLM` or `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Per-user auto-start uses Task Scheduler (`StillGuard_AutoStart`), and Installed Apps registration uses only `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\StillGuard`.
- **Unsafe Hygiene:** Every `unsafe` block must document its Win32 memory/lifetime invariant with a `// SAFETY:` comment. Guard `AttachThreadInput` with `IsHungAppWindow` to avoid deadlocks on hung third-party apps.
- **Atomic Persistence:** Write `config.json` and `runtime_state.json` atomically (temp file + rename) and clamp `NaN`/out-of-range floats in `AppConfig::normalize()`.
- **Tray Reliability:** Use a hidden top-level tray window listening for `TaskbarCreated` so the tray icon recovers automatically after `explorer.exe` restarts; call `PostMessageW(hwnd, WM_NULL, 0, 0)` after `TrackPopupMenu`; support live `NIM_ADD`/`NIM_DELETE` when `showTrayIcon` changes.
- **No UI-Thread Blocking:** Never spawn `powershell.exe`, sleep, or run COM WASAPI/EnumWindows polling synchronously on the GPUI foreground thread.
