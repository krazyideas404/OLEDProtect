// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect (Installed) — Zero-VRAM Win32 tray daemon + on-demand GPUI Settings window.
// CLI flags (POSIX only):
//   --settings        Open the GPU-accelerated Settings window (frees 100% VRAM on close)
//   --background      Start silently in the 0 MB VRAM system tray only (used on Windows login)
//   --debug           Enable opt-in rotating debug log for this session
//   --dry-run         Attach parent console and print live OLED protection diagnostics
//   --no-tray         Run daemon headlessly without adding a system tray icon
//   --config <path>   Override config.json path

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use oledprotect_core::engine::MonitorEngine;
use oledprotect_core::platform;
use oledprotect_core::profile::{AppMode, RuntimeProfile};
use oledprotect_core::tray;
use oledprotect_core::updater;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    let mut open_settings = false;
    let mut open_updates = false;
    let mut show_updated_toast = false;
    let mut background_only = false;
    let mut debug_cli = false;
    let mut dry_run = false;
    let mut no_tray = false;
    let mut config_override: Option<PathBuf> = None;
    let mut cleanup_staging: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--settings" => open_settings = true,
            "--open-updates" => {
                open_settings = true;
                open_updates = true;
            }
            "--updated" => show_updated_toast = true,
            "--background" | "--tray" => background_only = true,
            "--debug" => debug_cli = true,
            "--dry-run" => dry_run = true,
            "--no-tray" => no_tray = true,
            "--config" if i + 1 < args.len() => {
                i += 1;
                config_override = Some(PathBuf::from(&args[i]));
            }
            "--cleanup-staging" if i + 1 < args.len() => {
                i += 1;
                cleanup_staging = Some(PathBuf::from(&args[i]));
            }
            _ => {}
        }
        i += 1;
    }

    if let Some(staging_dir) = cleanup_staging {
        // Give the exiting updater installer a brief moment to release its executable handle.
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(800));
            updater::cleanup_installed_staging_dir(&staging_dir);
        });
    }

    let profile = RuntimeProfile::resolve(AppMode::Installed, config_override, debug_cli);

    if dry_run {
        platform::attach_parent_console();
        let mut engine = MonitorEngine::new(profile);
        engine.print_dry_diagnostics();
        return;
    }

    if open_settings {
        tray::ensure_daemon_running(&profile);
        oledprotect_ui::launch_settings_window_with_options(
            profile,
            open_updates,
            show_updated_toast,
        );
        return;
    }

    let open_ui_on_start = !background_only && !no_tray;
    tray::run_daemon(profile, no_tray, open_ui_on_start);
}
