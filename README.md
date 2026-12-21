# StillGuard

Native Windows 11 OLED panel protection application built in **Rust** with Zed's GPU-accelerated **GPUI (`0.3.0`)** framework — combining a **Pure `#000000` OLED Black × Smoked WinUI 3 Mica-Glass × Apple Liquid Glass** interface (inspired by Cider) with a **0 MB GPU VRAM** Win32 tray daemon, automatic idle app minimization (default: **5 minutes**), taskbar auto-hide, clean zero-admin installation/uninstallation, and Windows logon auto-start.

---

## Architecture Highlights

StillGuard compiles to a single native Windows executable (`StillGuard.exe`) with a split two-mode runtime designed for OLED gaming and workstation setups:

- **Background Tray Daemon (`StillGuard.exe`)** — Runs on pure Win32 (`Shell_NotifyIconW` + hidden top-level window with `TaskbarCreated` Explorer-restart recovery, HiDPI icons, and native Windows 11 dark context menu) with **0 MB GPU memory usage** while guarding your OLED display.
- **GPU-Accelerated Settings UI (`StillGuard.exe --settings`)** — Opens on demand using **GPUI (`0.3.0`)** over DirectX 11 with live Windows 11 DWM `MicaAltBackdrop` / `Blurred` Acrylic / `Opaque` `#000000` compositing, syncing Pause/Resume, Sweeps, and live settings with the tray daemon in `< 1 ms` via local Win32 IPC (`src/ipc.rs`). Closing Settings releases 100% of GPU memory back to your games.

---

## Features (v3.0)

- **Pure `#000000` OLED Black × Smoked Mica-Glass × Apple Liquid Glass UI** — Zero config file editing required. Double-click the tray icon (or open **StillGuard Settings** from the Start Menu / `Settings.bat`):
  - **Live-Switchable DWM Surface Materials** — Switch live between **OLED Mica-Glass** (`MicaAltBackdrop` + pure `#000000` core, default), **Liquid Acrylic** (`Blurred` frosted smoked glass), and **Pure `#000000` OLED** (`Opaque` zero-nit black) with 1px top specular light catches.
  - **Consolidated 4-Tab Cider Mini-Rail Architecture** — Slim expandable Cider icon rail (`68px` / `208px`) with animated WinUI 3 `3px` emerald indicator across **Protection**, **Exemptions**, unified **Apps & Media** (Master-Detail split uniting all 6 App Rules + 4 Media & Browsers categories), and **System & Live** (real-time diagnostics + appearance + startup/install/logs).
  - **Cider Floating Telemetry Dock & Instant Auto-Apply + `Ctrl+Z` Undo** — Floating high-opacity smoked-obsidian guard pill showing live countdown, Pause/Resume, Sweep Now, and 1-click Material cycling. Every toggle, preset, checkbox, and draggable Glass Slider commits atomically in `< 1 ms` with a 20-step `Ctrl+Z` floating Undo pill — zero Save nagging.
  - **100% Dual Hover Explanations** — Every single toggle, slider, preset, rule row, search input, dock button, and caption control shows both a frosted floating GPUI tooltip and an instant, non-truncated plain-English explanation in the bottom Inspector Dock.
  - **Native Windows 11 Polish** — `42px` transparent DWM titlebar with `WindowControlArea` Snap Layouts, `Segoe UI Variable` + `Cascadia Mono` tabular figures, `Ctrl+K` global command search, full clipboard shortcuts (`Ctrl+C/V/X/A`), `Alt+1..4` tab jumps, and Glass Confirmation Modals before destructive actions (`Uninstall`, `Reset Defaults`).
- **Smart Idle Auto-Minimize (Default: 5 minutes)** — Uses Win32 Raw Input (`WM_INPUT` + `RIDEV_INPUTSINK`) to filter phantom 0-pixel HID resets and optical mouse micro-jitter, multi-pass window sweeping (including frameless Steam/Discord CEF popups), `FlashWindowEx(FLASHW_STOP)` taskbar alert clearing, and notification chime debouncing.
- **Clean Zero-Admin Native Windows Installation & Boot Auto-Start** — No Administrator rights or UAC prompt required:
  - Installs cleanly into `%LOCALAPPDATA%\Programs\StillGuard\StillGuard.exe`.
  - Registers a per-user Windows Task Scheduler logon task (`StillGuard_AutoStart`, interactive session, limited privileges) toggleable anytime in **System & Live → Start StillGuard with Windows** or from the tray menu.
  - Creates Start Menu shortcuts (`StillGuard`, `StillGuard Settings`, `Uninstall StillGuard`) and registers **only one** isolated per-user Uninstall key (`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\StillGuard`) for **Windows Settings → Apps → Installed Apps**.
  - **Never touches `HKLM` or `HKCU\...\Run`**, and backs up your pre-install Windows taskbar auto-hide setting to `backup_state.json` for clean one-click restoration on uninstall.

### When Minimization Is Deferred (Smart Exemptions)
Auto-minimize pauses **only** while you are:
1. **Working / Not Idle** — Active mouse or keyboard input tracked via **Win32 Raw Input (`WM_INPUT` + `RIDEV_INPUTSINK`)**, automatically filtering out phantom 0-pixel HID packets, ±1–3 px optical mouse micro-jitter, USB hub/controller HID spam, and injected keep-awake signals that normally break Windows' `GetLastInputInfo()`.
2. **Gaming** — Xbox/XInput controllers (`XInputGetState`), PlayStation DualSense/DS4, Switch Pro, wheels, or flight sticks (`winmm.dll` `joyGetPosEx` with analog stick deadzone filtering), fullscreen Direct3D games (`SHQueryUserNotificationState`), or visible game windows producing audio.
3. **Watching Videos / Streams with Volume** — A visible (non-minimized) video player or browser window producing sustained audible sound (Core Audio / WASAPI `IAudioMeterInformation` across all active render devices; brief notification chimes are debounced).
4. **On a Video/Voice Call** — Active webcam or microphone usage (via Windows `ConsentStore`, ignoring always-on mic utilities like NVIDIA Broadcast, Krisp, Voicemeeter, SteelSeries Sonar, WaveLink).
5. **Recording or Screen Sharing** — Running capture studio apps (`OBS Studio`, `Streamlabs`, `XSplit`, `Bandicam`, `Camtasia`, `Loom`) or visible browser/Zoom screen-sharing banners.

### Guaranteed Non-Blockers (Still Minimize When Idle)
- **Discord** (`Discord`, `DiscordPTB`, `DiscordCanary`, and Discord in a browser) **never** blocks minimization across audio, mic, webcam, or foreground checks.
- **Music apps** (Spotify, Apple Music, MusicBee, foobar2000, TIDAL, AIMP, Qobuz, Deezer, YouTube Music, SoundCloud — both desktop apps and browser music tabs) **never** block minimization, letting music continue playing while static UI is hidden.

---

## Quick Start (Windows 10 / 11 x64)

### Option A: Prebuilt Native Binary (Fastest)
1. Download `StillGuard-windows-x64.zip` (or standalone `StillGuard.exe`) from **[GitHub Releases](https://github.com/krazyideas404/StillGuard/releases/latest)** or the latest green **Build Windows (Rust + GPUI)** run under **Actions**.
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

---

## Clean Uninstall (Zero Registry Clutter)

Uninstall StillGuard cleanly from **any** of these places (all protected by a confirmation dialog):
1. **Windows Settings → Apps → Installed Apps → StillGuard → Uninstall**
2. **Start Menu → StillGuard → Uninstall StillGuard**
3. **In-App:** Settings → **System & Live** → **Uninstall…**
4. **System Tray:** Right-click the StillGuard monitor icon → **Uninstall StillGuard…**
5. **CLI / Script:** Double-click **`Uninstall.bat`** or run `StillGuard.exe --uninstall`

Uninstalling stops running instances, removes `StillGuard_AutoStart` (and any legacy task), restores Windows taskbar auto-hide from `backup_state.json`, deletes Start Menu shortcuts, deletes **only** `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\StillGuard`, and removes `%LOCALAPPDATA%\Programs\StillGuard` cleanly.

---

## Repository Structure

```text
.
├── AGENTS.md                     # Parallel Multi-Agent Harness constitution & phase gates
├── .agents/                      # Workspace rules, swarm skills & static guardrail hooks
├── .github/workflows/
│   └── build-windows.yml         # Windows x64 MSVC CI: cargo test, clippy -D warnings, release build
├── Cargo.toml                    # Rust crate manifest (v3.0.0: gpui 0.3.0, windows 0.62)
├── src/
│   ├── main.rs                   # CLI entry point (--settings, --install, --uninstall, --dry-run, daemon)
│   ├── config.rs                 # AppConfig (28 legacy keys + uiMaterial), atomic save, normalization
│   ├── ipc.rs                    # Zero-VRAM daemon <-> Settings UI IPC bridge (runtime_state + WM_APP)
│   ├── platform.rs               # Native Win32 APIs (Raw Input, XInput/DirectInput, WASAPI, ConsentStore, DWM)
│   ├── engine.rs                 # Smart exemption, chime debounce & multi-pass OLED sweep engine
│   ├── installer.rs              # Zero-admin per-user Windows installer, safe self-delete & logon task
│   ├── tray.rs                   # 0 MB VRAM Win32 tray daemon (TaskbarCreated, dark menu, HiDPI icons)
│   └── ui/
│       ├── mod.rs                # GPUI 0.3.0 single-instance bootstrap & live DWM backdrop init
│       ├── tokens.rs             # Segoe UI Variable ramp, 4px grid, radii & motion tokens
│       ├── theme.rs              # Pure #000000 OLED x Smoked Mica-Glass x Liquid Acrylic palette
│       ├── icons.rs              # Crisp geometric monochrome GPUI icons
│       ├── state.rs              # 4 consolidated tabs, 10 Apps & Media categories, Telemetry & Undo
│       ├── search.rs             # Exhaustive Ctrl+K global command search catalog
│       ├── shell.rs              # Cider Mini-Rail, Floating Telemetry Dock, Instant Auto-Apply + Ctrl+Z
│       ├── components/           # Modular GlassCard, Toggle, Draggable Slider, Segmented, Titlebar, Tooltip, Modal
│       └── pages/                # 4 consolidated views: protection, exemptions, apps_media, system_live
├── scripts/                      # PowerShell build, install, uninstall, status & taskbar helpers
├── *.bat                         # 1-click Build, Install, Settings, Uninstall & CheckStatus wrappers
├── config.json                   # Auto-managed user configuration (atomic write, hot-reloaded)
├── LICENSE                       # MIT + NO CLAUDE License (MITNC-1.0)
└── README.md
```

---

## License & Acknowledgments

- Licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE) (`SPDX-License-Identifier: LicenseRef-MITNC-1.0`).
- Authored solely by **Satheesh Kumar Sekar** (with Antigravity as assistant for bringing the idea to fruition).
