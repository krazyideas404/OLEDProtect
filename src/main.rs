// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// StillGuard — Native Windows Rust + GPUI OLED Panel Protection Application.
// Compiles to a single Windows executable supporting:
//   - Default mode   : Ultra-lightweight Win32 tray daemon (0 MB GPU usage)
//   - --settings     : 120 FPS GPU-accelerated GPUI 0.3.0 Apple Music x Discord x Spotify OLED UI
//   - --install      : Clean zero-admin install to %LOCALAPPDATA%\Programs\StillGuard + Start Menu + Installed Apps + Boot Auto-Start
//   - --uninstall    : 100% clean uninstall restoring taskbar auto-hide with zero leftover files or registry entries
//   - --dry-run      : Live CLI diagnostic snapshot

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod config;
mod engine;
mod installer;
mod ipc;
mod platform;
mod tray;
mod ui;

use crate::config::resolve_app_dir;
use crate::engine::MonitorEngine;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    let mut dry_run = false;
    let mut no_tray = false;
    let mut open_settings = false;
    let mut do_install = false;
    let mut do_uninstall = false;
    let mut skip_taskbar = false;
    let mut no_start = false;
    let mut force_disable_taskbar = false;
    let mut keep_taskbar = false;
    let mut quiet = false;

    let app_dir = resolve_app_dir();
    let mut config_path: PathBuf = app_dir.join("config.json");

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a.eq_ignore_ascii_case("--dry-run")
            || a.eq_ignore_ascii_case("--status")
            || a.eq_ignore_ascii_case("-DryRun")
        {
            dry_run = true;
        } else if a.eq_ignore_ascii_case("--no-tray") || a.eq_ignore_ascii_case("-NoTray") {
            no_tray = true;
        } else if a.eq_ignore_ascii_case("--settings")
            || a.eq_ignore_ascii_case("--ui")
            || a.eq_ignore_ascii_case("-Settings")
        {
            open_settings = true;
        } else if a.eq_ignore_ascii_case("--install") {
            do_install = true;
        } else if a.eq_ignore_ascii_case("--uninstall") {
            do_uninstall = true;
        } else if a.eq_ignore_ascii_case("--skip-taskbar") {
            skip_taskbar = true;
        } else if a.eq_ignore_ascii_case("--no-start") {
            no_start = true;
        } else if a.eq_ignore_ascii_case("--force-disable-taskbar") {
            force_disable_taskbar = true;
        } else if a.eq_ignore_ascii_case("--keep-taskbar") {
            keep_taskbar = true;
        } else if a.eq_ignore_ascii_case("--quiet") || a.eq_ignore_ascii_case("/S") {
            quiet = true;
        } else if (a.eq_ignore_ascii_case("--config") || a.eq_ignore_ascii_case("-ConfigPath"))
            && i + 1 < args.len()
        {
            i += 1;
            config_path = PathBuf::from(&args[i]);
        }
        i += 1;
    }

    if do_install {
        platform::attach_parent_console();
        if let Err(err) = installer::install(skip_taskbar, no_start, quiet) {
            eprintln!("Install failed: {err}");
            if !quiet {
                platform::show_message_box("StillGuard Install Failed", &err, true);
            }
            std::process::exit(1);
        }
        return;
    }

    if do_uninstall {
        platform::attach_parent_console();
        if let Err(err) = installer::uninstall(force_disable_taskbar, keep_taskbar, quiet) {
            eprintln!("Uninstall failed: {err}");
            if !quiet {
                platform::show_message_box("StillGuard Uninstall Failed", &err, true);
            }
            std::process::exit(1);
        }
        return;
    }

    if dry_run {
        platform::attach_parent_console();
        let mut engine = MonitorEngine::new(app_dir, config_path);
        engine.print_dry_diagnostics();
        return;
    }

    if open_settings {
        platform::start_real_input_tracker();
        ui::launch_settings_window(app_dir, config_path);
        return;
    }

    platform::start_real_input_tracker();
    let engine = MonitorEngine::new(app_dir, config_path);
    tray::run_daemon(engine, no_tray);
}
