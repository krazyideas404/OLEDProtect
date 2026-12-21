# StillGuard

Lightweight, zero-dependency Windows OLED protection tray app with a pure-black dark UI that automatically minimizes idle apps (default: **5 minutes**) and auto-hides the Windows taskbar to prevent static UI burn-in on OLED monitors and TVs.

Compiles directly from a single readable C# source file (`src/OledProtect.cs`) using Windows' built-in `.NET Framework 4.x` compiler — **no Visual Studio, no .NET SDK, no Python, and no third-party dependencies required.**

---

## Features

- **Smart Idle Auto-Minimize (Default: 5 minutes)** — Uses native Windows `MinimizeAll` (`Win + M`) plus a Win32 sweep for any stubborn normal app windows, with zero background console window.
- **Apple Music-Inspired Pure-Black OLED Settings UI (Discord & Spotify Aesthetics)** — No config file editing required. Double-click the system tray icon (or run `Settings.bat` / `OledProtect.exe --settings`) for a High-DPI pure `#000000` OLED interface with Windows 11 pure-black title bar and dark scrollbars:
  - **Floating Rounded Panes & Atmospheric Header Glows** — Pure-black Spotify-style gutters separating a floating rounded sidebar and main stage with subtle per-page gradient glows.
  - **Apple Music Navigation & Global Search** — Vector-icon sidebar pills across 6 pages (**Protection & Timer**, **Smart Exemptions**, **App Rules**, **Media & Browsers**, **System & Logging**, and **Live Diagnostics**) plus a top-left **Quick Search** pill to jump straight to any setting.
  - **Live "Now Protecting" Header Capsule** — Real-time status badge with an Apple Music-style idle progress scrubber bar and quick **Pause/Resume** and **Minimize Now** buttons.
  - **Instant Hover Explanations on Every Setting** — Hover over any switch, slider, segmented preset, button, or category to read a clear plain-English explanation both immediately in the bottom explainer card and in a frosted dark floating tooltip.
  - **Tactile Modern Controls & Discord Unsaved Bar** — Rounded segmented controls, smooth pill toggle switches, Spotify-style sliders with glow halos, inset rounded hover rows, visual App & Keyword Pickers with live `● Running` pills, and a Discord-style unsaved-changes footer bar.
- **Hot-Reloading & Portable** — Saves cleanly to `config.json` and applies live within seconds without restarting. Zero hardcoded paths — works out of the box from any folder on Windows 10/11.
- **No Admin Required** — Installs as a per-user logon Scheduled Task (`OLED_Protection_AutoMinimize`) and backs up your pre-install taskbar setting for clean one-click undo.

### When Minimization Is Deferred (Smart Exemptions)
Auto-minimize pauses **only** while you are:
1. **Working / Not Idle** — Active mouse or keyboard input.
2. **Gaming** — Xbox/XInput controllers, PlayStation DualSense/DS4, Switch Pro, wheels, or flight sticks (`winmm.dll`, with analog stick deadzone filtering so desk stick drift never defeats protection), fullscreen Direct3D games, or visible game windows producing audio.
3. **Watching Videos / Streams with Volume** — A visible (non-minimized) video player or browser window producing audible sound (Core Audio / WASAPI across all active output devices). Muted or paused videos still minimize after the idle timeout; brief quiet scenes inside a movie won't cause false triggers.
4. **On a Video/Voice Call** — Active webcam or microphone usage (via Windows `ConsentStore`, ignoring always-on mic utilities like NVIDIA Broadcast, Krisp, Voicemeeter, SteelSeries Sonar, WaveLink).
5. **Recording or Screen Sharing** — Running capture studio apps (`OBS Studio`, `Streamlabs`, `XSplit`, `Bandicam`, `Camtasia`, `Loom`) or visible browser/Zoom screen-sharing banners.

### Guaranteed Non-Blockers (Still Minimize When Idle)
- **Discord** (`Discord`, `DiscordPTB`, `DiscordCanary`, and Discord in a browser) **never** blocks minimization across audio, mic, webcam, or foreground checks.
- **Music apps** (Spotify, Apple Music, MusicBee, foobar2000, TIDAL, AIMP, Qobuz, Deezer, YouTube Music, SoundCloud — both desktop apps and browser music tabs) **never** block minimization, letting music continue playing in the background while static UI is hidden.

---

## Quick Start (Windows 10 / 11)

Anyone can download StillGuard and build the exact native executable from source on a stock Windows 10 or 11 machine in seconds:

### 1. Clone or Download
```powershell
git clone https://github.com/krazyideas404/StillGuard.git
cd StillGuard
```
*(Or click **Code -> Download ZIP** on GitHub and extract to any folder.)*

### 2. Build from Source (Zero External Tools Needed)
Double-click **`Build.bat`**, or run:
```powershell
powershell -ExecutionPolicy Bypass -File ".\scripts\build.ps1"
```
This invokes Windows' built-in C# compiler (`%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe`) to compile `src\OledProtect.cs` into `OledProtect.exe`.

### 3. Customize Visually (No JSON Editing Needed)
Double-click **`Settings.bat`** (auto-builds if needed), or double-click the dark-teal monitor icon in your system tray once running. Hover over any setting to see exactly what it does.

### 4. Test with a Dry Run (Does Not Minimize Anything)
Double-click **`CheckStatus.bat`**, or run:
```powershell
.\OledProtect.exe --dry-run
```

### 5. Run Portable OR Install Automatically at Logon
- **Portable mode (no system changes):** Just double-click **`OledProtect.exe`**.
- **Full setup (auto-start at logon + taskbar auto-hide):** Double-click **`Install.bat`**, or run:
  ```powershell
  powershell -ExecutionPolicy Bypass -File ".\scripts\install.ps1"
  ```
  This makes only two per-user changes (no Administrator rights required):
  1. Backs up your current taskbar auto-hide setting to `backup_state.json` and enables **Automatically hide the taskbar**.
  2. Registers a logon Scheduled Task named `OLED_Protection_AutoMinimize` pointing dynamically to your current folder and starts `OledProtect.exe` immediately.

  *(To install without changing your taskbar setting, run `powershell -ExecutionPolicy Bypass -File ".\scripts\install.ps1" -SkipTaskbarAutoHide`.)*

---

## Complete Undo / Uninstall

### Option A: One-Click Undo (Recommended)
Double-click **`Uninstall.bat`**, or run:
```powershell
powershell -ExecutionPolicy Bypass -File ".\scripts\uninstall.ps1"
```
This cleanly:
1. Stops `OledProtect.exe`.
2. Removes the Scheduled Task `OLED_Protection_AutoMinimize`.
3. Restores Windows taskbar auto-hide to your original pre-install state (from `backup_state.json`).
4. Removes temporary runtime files (`backup_state.json`, `oled_protect.pid`).

You can then delete the folder if you no longer need it.

> To force taskbar auto-hide OFF regardless of your pre-install setting:
> ```powershell
> powershell -ExecutionPolicy Bypass -File ".\scripts\uninstall.ps1" -ForceDisableTaskbarAutoHide
> ```

### Option B: Manual Undo (Windows UI)
1. Right-click the dark-teal monitor icon in your system tray -> **Exit StillGuard** (or end `OledProtect.exe` in Task Manager).
2. Press `Win + R` -> type `taskschd.msc` -> **Task Scheduler Library** -> right-click `OLED_Protection_AutoMinimize` -> **Delete**.
3. Open **Settings -> Personalization -> Taskbar -> Taskbar behaviors** -> uncheck **Automatically hide the taskbar**.
4. Delete this folder.

---

## Repository Structure

```text
.
├── src/
│   └── OledProtect.cs            # Complete native C# Windows tray app & pure-black OLED Settings UI
├── scripts/
│   ├── build.ps1                 # Reproducible build via built-in Windows csc.exe
│   ├── install.ps1               # Build (if needed), taskbar auto-hide backup/enable, logon task
│   ├── uninstall.ps1             # Full undo: stop app, remove task, restore taskbar setting
│   ├── check_status.ps1          # Service status + live --dry-run report
│   └── set_taskbar_autohide.ps1  # Standalone taskbar auto-hide helper
├── Build.bat                     # 1-click build from source
├── Install.bat                   # 1-click full setup
├── Settings.bat                  # 1-click visual Settings UI & App Picker
├── Uninstall.bat                 # 1-click complete undo
├── CheckStatus.bat               # 1-click status & dry-run check
├── config.json                   # Auto-managed user configuration (hot-reloaded)
├── LICENSE                       # MIT + NO CLAUDE License (MITNC-1.0)
└── README.md
```

---

## Settings Overview

All settings are managed directly through the visual **Settings UI** (`Settings.bat` or tray double-click) with built-in hover explanations and are persisted to `config.json`:

| Settings Page | What You Can Control Visually |
|---|---|
| **Protection & Timer** | Idle timeout slider & presets (`2m`–`30m`), Windows taskbar auto-hide, instant minimize test, check interval, re-minimize cooldown |
| **Smart Exemptions** | Audible video playback, visible-window requirement, silent fullscreen video players, audio sensitivity, Direct3D fullscreen games, XInput & DirectInput controllers, webcam/mic calls, screen recording & sharing, Presentation Mode, Display Required |
| **App Rules** | Live visual App Picker for **Never Block**, **Music Apps**, **Recording**, **Never Minimize**, **Mic Utilities**, and **Focused Exempt** |
| **Media & Browsers** | Visual pickers for **Music Tab Keywords**, **Web Browsers**, **Video Players**, and **Screen Share Phrases** |
| **System & Logging** | Tray icon toggle, activity logging toggle, log size cap (`128 KB`–`2 MB`), quick shortcuts to log/folder & Reset Defaults |
| **Live Diagnostics** | Real-time idle progress bar, active exemptions, taskbar state, foreground window, and open windows snapshot |

---

## Bonus OLED Protection Tips

- Pair StillGuard with a **pure black (`#000000`) desktop background** so minimizing all windows turns OLED pixels completely off.
- Hide desktop icons (*Right-click desktop -> View -> uncheck Show desktop icons*).

---

## License & Acknowledgments

- Licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE) (`SPDX-License-Identifier: LicenseRef-MITNC-1.0`).
- Authored solely by **Satheesh Kumar Sekar** (with Antigravity as assistant for bringing the idea to fruition).
