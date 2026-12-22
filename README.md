# OLEDProtect

Native Windows 11 OLED panel protection application built in **pure Rust** with Zed's GPU-accelerated **GPUI (`0.3.0`)** framework and **`windows` (`0.62`)** — featuring a **Pure `#000000` OLED Black** interface, a **0 MB GPU VRAM** Win32 background tray daemon, lock-free shared-memory IPC, automatic idle window minimization (default: **5 minutes**), taskbar auto-hide, a live **Task Picker** for app rules, and a standalone native **Setup & Uninstall** wizard.

---

## Two Clean Deliverables (Zero Scripts, Zero Bloat)

Download directly from **[GitHub Releases](https://github.com/krazyideas404/OLEDProtect/releases/latest)** (verified with `SHA256SUMS.txt`):

1. **`OLEDProtect-Setup.exe`** — Native Pure `#000000` OLED GPUI installer & uninstaller (`640×460`) with embedded `OLEDProtect.exe` payload. Installs cleanly per-user into `%LOCALAPPDATA%\Programs\OLEDProtect` (no Administrator rights or UAC prompt required), creates native Start Menu shortcuts (`IShellLinkW`), registers a single isolated per-user Installed Apps entry, and configures per-user Windows logon startup via native COM Task Scheduler (`ITaskService`).
2. **`OLEDProtect-Portable.exe`** — Standalone zero-install portable executable. Runs in a completely isolated namespace (separate mutex, window class, and shared memory), touches **zero** registry keys, Task Scheduler entries, or Start Menu shortcuts, and creates **zero** files on startup or `--dry-run`.

---

## Architecture Highlights (v4.0)

- **0 MB GPU VRAM Background Daemon (`oledprotect-core`)** — Pure Win32/COM tray daemon (`Shell_NotifyIconW`, `TaskbarCreated` recovery after `explorer.exe` restarts, native dark context menu) with **zero** `gpui` linkage, enforced in CI via `cargo tree -p oledprotect-core`.
- **On-Demand Pure `#000000` OLED Settings UI (`OLEDProtect.exe --settings`)** — Opens over DirectX 11 using true `#000000` opaque OLED black so background pixels stay physically off. Closing Settings frees 100% of GPU memory back to your games.
- **Lock-Free Seqlock Shared-Memory IPC** — Daemon publishes live idle countdown, audio telemetry, and pause state into `Local\OLEDProtect_RuntimeState` (`< 1 µs` zero-disk reads) while Settings sends instant commands via non-blocking `PostMessageW`.
- **Off-Thread Coalescing Persistence** — Settings writes atomically (`MoveFileExW`) on a dedicated background worker (`ConfigWriter`) with 20-step `Ctrl+Z` undo and zero UI-thread stalls.
- **Zero-Log by Default** — No log file or folder is created unless you explicitly pass `--debug` on the command line or enable **Debug mode** inside **Diagnostics**.

---

## Settings Experience (4 Plain-English Tabs)

- **Protection** — Live OLED guard hero card, draggable idle timer slider with quick presets (`2 min`, `5 min · Recommended`, `10 min`), `Auto-hide taskbar` toggle, and a collapsed `Timing` drawer for poll interval and re-minimize cooldown.
- **Exemptions** — Clean plain-English switches for Gaming & controllers (Direct3D fullscreen, XInput, DirectInput/USB with deadzone filtering), Visible video & audio (WASAPI), Voice & video calls (webcam & microphone), Screen recording & sharing, plus a collapsed `Advanced signals` drawer.
- **Apps & Rules** — Master-detail 10-category manager (`APP RULES` + `MEDIA & BROWSERS`) featuring a prominent **Pick running app** live Task Picker (searchable running apps with `Audio` / `Visible` and current-category tags), native off-thread **Browse `.exe…`** dialog (`IFileOpenDialog`), and manual `.exe` / keyword fallback. Conflicting categories move cleanly with one-step `Ctrl+Z` undo.
- **Diagnostics** — Live 3-tile activity & idle monitor, active audio & visible window inspector, `Protection service` live pill (`Active · 0 MB GPU`), Windows startup & clean Uninstall (or a calm `Portable mode` card in Portable builds), and a collapsed opt-in `Debug mode` drawer (`Open Debug Log` stays disabled when no log exists and never creates an empty file).
- **100% Dual Hover Explanations** — Every interactive control pairs a floating tooltip with a non-truncated plain-English bottom Inspector Dock, plus `Ctrl+K` global search and `Alt+1..4` tab shortcuts.

### Guaranteed Non-Blockers (Still Minimize When Idle)
- **Discord** (`Discord`, `DiscordPTB`, `DiscordCanary`, and Discord browser tabs) never blocks OLED protection across audio, mic, webcam, or foreground checks.
- **Music apps** (Spotify, Cider, Apple Music, MusicBee, foobar2000, TIDAL, Qobuz, Deezer, YouTube Music, SoundCloud — desktop apps and browser music tabs) still minimize when idle so music keeps playing while static UI hides.

---

## Build from Source (Windows 10 / 11 x64, Rust + MSVC)

Prerequisites:
- [Rust toolchain (`rustup`)](https://rustup.rs) (`x86_64-pc-windows-msvc`)
- Visual Studio Build Tools with **Desktop development with C++** and Windows 10/11 SDK

```bash
git clone https://github.com/krazyideas404/OLEDProtect.git
cd OLEDProtect

# 1. Run static guards, workspace tests, and strict clippy
bash .agents/hooks/audit-static-guards.sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# 2. Build OLEDProtect.exe & OLEDProtect-Portable.exe, then embed into OLEDProtect-Setup.exe
cargo build --release -p oledprotect-app -p oledprotect-portable
export OLEDPROTECT_PAYLOAD_EXE="$(cygpath -w "$PWD/target/release/OLEDProtect.exe")"
cargo build --release -p oledprotect-setup

# 3. Optional zero-file dry-run check
./target/release/OLEDProtect-Portable.exe --dry-run
```

---

## Clean Uninstall (Zero Registry Clutter)

Uninstall cleanly from **Windows Settings → Apps → Installed Apps → OLEDProtect**, **Start Menu → OLEDProtect → Uninstall OLEDProtect**, **Settings → Diagnostics → Uninstall OLEDProtect…**, or the system tray menu. Uninstalling stops the tray daemon, removes `OLEDProtect_AutoStart`, restores your pre-install taskbar auto-hide setting from `backup_state.json`, deletes Start Menu shortcuts and `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\OLEDProtect`, and removes all installed files.

---

## Workspace Structure

```text
.
├── AGENTS.md                        # Repository constitution & 5-phase multi-agent harness
├── .agents/                         # Rules, review/coordinator skills & 11-check static audit
├── .github/workflows/
│   └── build-windows.yml            # Pure bash Windows x64 MSVC CI + smoke tests + SHA256SUMS
├── Cargo.toml                       # 5-crate Rust workspace (v4.0.0: gpui 0.3.0, windows 0.62)
├── crates/
│   ├── oledprotect-core/            # Zero-GPUI Win32/COM core (daemon, IPC, engine, installer, logger)
│   ├── oledprotect-ui/              # Pure #000000 OLED GPUI Settings, Task Picker & Setup Wizard
│   ├── oledprotect-app/             # OLEDProtect.exe (Installed daemon + --settings)
│   ├── oledprotect-portable/        # OLEDProtect-Portable.exe (Zero-install standalone)
│   └── oledprotect-setup/           # OLEDProtect-Setup.exe (Embedded payload GPUI wizard)
├── LICENSE                          # MIT + NO CLAUDE License (MITNC-1.0)
└── README.md
```

---

## License & Acknowledgments

- Licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE) (`SPDX-License-Identifier: LicenseRef-MITNC-1.0`).
- Authored solely by **Satheesh Kumar Sekar**.
