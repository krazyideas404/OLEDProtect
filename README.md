# StillGuard

Lightweight native Windows OLED protection tray app built in **Rust** with Zed's GPU-accelerated **GPUI** framework — featuring a pure-black `#000000` Apple Music × Discord × Spotify dark UI, automatic idle app minimization (default: **5 minutes**), taskbar auto-hide, clean zero-admin Windows installation/uninstallation, and Windows logon auto-start.

---

## Architecture Highlights

StillGuard compiles to a single native Windows executable (`StillGuard.exe`) with a split two-mode runtime designed for OLED gaming and workstation setups:

- **Background Tray Daemon (`StillGuard.exe`)** — Runs on pure Win32 (`Shell_NotifyIconW` + `WM_TIMER`) with **0 MB GPU memory usage** and negligible CPU while guarding your OLED display in the background.
- **GPU-Accelerated Settings UI (`StillGuard.exe --settings`)** — Opens on demand using **GPUI (`0.3.0`)** over DirectX 11 at up to 120 FPS with a pure-black `#000000` OLED interface, and releases 100% of GPU memory the moment you close the window. Changes saved to `config.json` hot-reload live into the running tray daemon within seconds.

---

## Features

- **Smart Idle Auto-Minimize (Default: 5 minutes)** — Uses native Windows `MinimizeAll` (`Win + M`) plus a Win32 sweep for any stubborn normal app windows, with zero background console window.
- **Apple Music Layout × Discord & Spotify Pure-Black OLED UI** — No config file editing required. Double-click the system tray icon (or open **StillGuard Settings** from the Start Menu / `Settings.bat`) for a native custom-chrome pure `#000000` interface with Windows 11 Snap Layouts support:
  - **Floating Rounded Panes & Atmospheric Header Glows** — Pure-black Spotify-style gutters separating a floating rounded sidebar and main stage with subtle per-page gradient glows.
  - **Apple Music Navigation & Global Quick Search** — Sidebar navigation pills across 6 pages (**Protection & Timer**, **Smart Exemptions**, **App Rules**, **Media & Browsers**, **System & Startup**, and **Live Diagnostics**) plus a top-left **Search settings** bar to jump straight to any control.
  - **Live "Now Protecting" Header Capsule** — Real-time status pill with an Apple Music-style idle progress scrubber bar and quick **Pause / Resume** and **Minimize Now** controls.
  - **Instant Hover Explanations on Every Setting** — Hover over any switch, preset, rule category, or action button to read a plain-English explanation both immediately in the bottom Hover Explainer card and in a frosted dark floating tooltip.
  - **Visual App & Keyword Pickers** — Add or remove apps with live green `● Running` pills across all rule categories — zero JSON editing required.
  - **Discord-Style Unsaved Changes Bar** — Review, reset, or save edits live with instant feedback.
- **Clean Zero-Admin Native Windows Installation & Auto-Start** — No Administrator rights or UAC prompt required:
  - Installs cleanly into `%LOCALAPPDATA%\Programs\StillGuard\StillGuard.exe`.
  - Registers a per-user Windows Task Scheduler logon task (`StillGuard_AutoStart`, interactive session, limited privileges) so StillGuard starts automatically whenever Windows boots and you sign in — toggleable anytime inside **Settings → System & Startup → Start StillGuard with Windows** or from the tray menu.
  - Creates Start Menu shortcuts (`StillGuard`, `StillGuard Settings`, `Uninstall StillGuard`).
  - Registers **only one** isolated per-user Uninstall key (`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\StillGuard`) so StillGuard appears natively in **Windows Settings → Apps → Installed Apps** with a clean one-click **Uninstall** button.
  - **Never touches `HKLM`, `HKCU\...\Run`, or system folders**, and backs up your pre-install Windows taskbar auto-hide preference to `backup_state.json` so uninstalling restores everything cleanly.

### When Minimization Is Deferred (Smart Exemptions)
Auto-minimize pauses **only** while you are:
1. **Working / Not Idle** — Active mouse or keyboard input tracked via **Win32 Raw Input (`WM_INPUT` + `RIDEV_INPUTSINK`)**, automatically filtering out phantom 0-pixel HID packets, ±1–3 px optical mouse micro-jitter, USB hub/controller HID spam, and injected keep-awake signals that normally break Windows' `GetLastInputInfo()`.
2. **Gaming** — Xbox/XInput controllers (`XInputGetState`), PlayStation DualSense/DS4, Switch Pro, wheels, or flight sticks (`winmm.dll` `joyGetPosEx` with analog stick deadzone filtering so stick drift never defeats protection), fullscreen Direct3D games (`SHQueryUserNotificationState`), or visible game windows producing audio.
3. **Watching Videos / Streams with Volume** — A visible (non-minimized) video player or browser window producing audible sound (Core Audio / WASAPI `IAudioMeterInformation` across all active render devices). Muted or paused videos still minimize after the idle timeout; brief quiet scenes inside a movie won't cause false triggers.
4. **On a Video/Voice Call** — Active webcam or microphone usage (via Windows `ConsentStore`, ignoring always-on mic utilities like NVIDIA Broadcast, Krisp, Voicemeeter, SteelSeries Sonar, WaveLink).
5. **Recording or Screen Sharing** — Running capture studio apps (`OBS Studio`, `Streamlabs`, `XSplit`, `Bandicam`, `Camtasia`, `Loom`) or visible browser/Zoom screen-sharing banners.

### Guaranteed Non-Blockers (Still Minimize When Idle)
- **Discord** (`Discord`, `DiscordPTB`, `DiscordCanary`, and Discord in a browser) **never** blocks minimization across audio, mic, webcam, or foreground checks.
- **Music apps** (Spotify, Apple Music, MusicBee, foobar2000, TIDAL, AIMP, Qobuz, Deezer, YouTube Music, SoundCloud — both desktop apps and browser music tabs) **never** block minimization, letting music continue playing in the background while static UI is hidden.

---

## Quick Start (Windows 10 / 11 x64)

### Option A: Prebuilt Native Binary (Fastest)
1. Download `StillGuard-windows-x64.zip` (or standalone `StillGuard.exe`) from **GitHub Releases** or the latest green **Build Windows (Rust + GPUI)** run under **Actions**.
2. Extract anywhere and either:
   - **Install cleanly for your Windows user (recommended):** Double-click **`Install.bat`** (or run `.\StillGuard.exe --install`).
   - **Run portable without installing:** Double-click **`StillGuard.exe`** (tray daemon) or **`Settings.bat`** (GPUI Settings UI).

### Option B: Build from Source (Rust + MSVC)
Prerequisites on Windows 10/11:
- [Rust toolchain (`rustup`)](https://rustup.rs) (stable MSVC target `x86_64-pc-windows-msvc`)
- Visual Studio Build Tools with **Desktop development with C++** + Windows 10/11 SDK

```powershell
git clone https://github.com/krazyideas404/StillGuard.git
cd StillGuard

# 1. Build native StillGuard.exe (or double-click Build.bat)
cargo build --release
# or: powershell -ExecutionPolicy Bypass -File ".\scripts\build.ps1"

# 2. Optional dry-run diagnostics (does not minimize anything)
.\StillGuard.exe --dry-run

# 3. Install cleanly to %LOCALAPPDATA%\Programs\StillGuard + boot auto-start (or double-click Install.bat)
.\StillGuard.exe --install
```

Useful installer flags:
- `.\StillGuard.exe --install --skip-taskbar` — Install without enabling Windows taskbar auto-hide.
- `.\StillGuard.exe --install --no-start` — Install without launching the tray daemon right away.
- `.\StillGuard.exe --settings` — Open the GPU-accelerated Settings UI directly.
- `.\StillGuard.exe --dry-run` — Print a live protection & exemption diagnostic snapshot.

---

## Clean Uninstall (Zero Registry Clutter)

Uninstall StillGuard cleanly from **any** of these places:
1. **Windows Settings → Apps → Installed Apps → StillGuard → Uninstall** (recommended)
2. **Start Menu → StillGuard → Uninstall StillGuard**
3. **In-App:** Settings → **System & Startup** → **Uninstall StillGuard**
4. **System Tray:** Right-click the StillGuard monitor icon → **Uninstall StillGuard…**
5. **CLI / Script:** Double-click **`Uninstall.bat`** or run `StillGuard.exe --uninstall`

Uninstalling cleanly performs every step automatically:
1. Stops any running `StillGuard` background processes.
2. Removes the `StillGuard_AutoStart` logon task (and any legacy `OLED_Protection_AutoMinimize` task).
3. Restores Windows **Automatically hide the taskbar** to your exact pre-install state (from `backup_state.json`).
4. Deletes the Start Menu folder (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\StillGuard`).
5. Deletes **only** `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\StillGuard` (zero other registry keys touched).
6. Removes `%LOCALAPPDATA%\Programs\StillGuard` cleanly.

> Optional CLI flags:
> - `StillGuard.exe --uninstall --force-disable-taskbar` — Force taskbar auto-hide OFF regardless of pre-install state.
> - `StillGuard.exe --uninstall --keep-taskbar` — Keep your current taskbar auto-hide setting as-is.

---

## Repository Structure

```text
.
├── .github/workflows/
│   └── build-windows.yml         # Windows x64 MSVC CI tests, release build & artifact packaging
├── Cargo.toml                    # Rust crate manifest (gpui 0.3.0, gpui_platform 0.3.0, windows 0.62)
├── src/
│   ├── main.rs                   # CLI entry point (--settings, --install, --uninstall, --dry-run, daemon)
│   ├── config.rs                 # AppConfig schema (config.json), normalization, rotating log
│   ├── platform.rs               # Native Win32 APIs (idle, XInput, DirectInput, WASAPI, ConsentStore, DWM)
│   ├── engine.rs                 # Smart exemption & OLED minimization engine
│   ├── installer.rs              # Zero-admin per-user Windows installer, uninstaller & logon task manager
│   ├── tray.rs                   # Zero-VRAM native Win32 Shell_NotifyIconW tray daemon
│   └── ui/
│       ├── mod.rs                # GPUI 0.3.0 application & transparent OLED window bootstrap
│       ├── theme.rs              # Pure #000000 OLED palette & per-page atmospheric header glows
│       ├── widgets.rs            # Custom Windows titlebar (Snap Layouts), toggles, hover tooltips, cards
│       └── app.rs                # 6-page Apple Music x Discord x Spotify GPUI Settings UI
├── scripts/
│   ├── build.ps1                 # Cargo release build helper (copies target\release\StillGuard.exe)
│   ├── install.ps1               # Build (if needed) + invoke native StillGuard.exe --install
│   ├── uninstall.ps1             # Invoke native StillGuard.exe --uninstall (with PowerShell fallback)
│   ├── check_status.ps1          # Install/startup/taskbar status + live --dry-run report
│   └── set_taskbar_autohide.ps1  # Standalone taskbar auto-hide helper
├── Build.bat                     # 1-click Cargo release build
├── Install.bat                   # 1-click native Windows per-user install
├── Settings.bat                  # 1-click GPUI Settings UI launcher
├── Uninstall.bat                 # 1-click clean uninstall
├── CheckStatus.bat               # 1-click status & dry-run check
├── config.json                   # Auto-managed user configuration (hot-reloaded)
├── LICENSE                       # MIT + NO CLAUDE License (MITNC-1.0)
└── README.md
```

---

## Settings Overview

All 28 settings plus Windows system integration are managed visually in the **GPUI Settings UI** with instant hover explanations:

| Settings Page | What You Can Control Visually |
|---|---|
| **Protection & Timer** | Idle timeout presets (`2m`–`30m`) & stepper, Windows taskbar auto-hide, instant minimize test, check interval, re-minimize cooldown |
| **Smart Exemptions** | Audible video playback, visible-window requirement, silent fullscreen video players, audio sensitivity, Direct3D fullscreen games, XInput & DirectInput controllers, webcam/mic calls, screen recording & sharing, Presentation Mode, Display Required |
| **App Rules** | Live visual App Picker with `● Running` pills for **Never Block**, **Music Apps**, **Recording**, **Never Minimize**, **Mic Utilities**, and **Focused Exempt** |
| **Media & Browsers** | Visual pickers for **Music Tab Keywords**, **Web Browsers**, **Video Players**, and **Screen Share Phrases** |
| **System & Startup** | **Start StillGuard with Windows** toggle (`StillGuard_AutoStart` logon task), one-click **Install / Repair** & **Uninstall StillGuard**, tray icon toggle, activity logging toggle, log size cap (`128 KB`–`2 MB`), quick open log/folder & Reset Defaults |
| **Live Diagnostics** | Real-time idle progress bar, active exemptions, taskbar state, foreground window, and open windows snapshot |

---

## Bonus OLED Protection Tips

- Pair StillGuard with a **pure black (`#000000`) desktop background** so minimizing all windows turns OLED pixels completely off.
- Hide desktop icons (*Right-click desktop → View → uncheck Show desktop icons*).

---

## License & Acknowledgments

- Licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE) (`SPDX-License-Identifier: LicenseRef-MITNC-1.0`).
- Authored solely by **Satheesh Kumar Sekar** (with Antigravity as assistant for bringing the idea to fruition).
