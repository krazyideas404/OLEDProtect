// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect Portable — Standalone zero-OS-footprint executable (0 MB VRAM tray daemon +
// on-demand GPUI Settings window; zero registry writes, zero Task Scheduler, zero Start Menu).
// CLI flags (POSIX only):
//   --settings        Open the GPU-accelerated Settings window (frees 100% VRAM on close)
//   --background      Start silently in the 0 MB VRAM system tray only
//   --debug           Enable opt-in rotating debug log next to the executable
//   --dry-run         Attach parent console and print live OLED protection diagnostics
//   --no-tray         Run daemon headlessly without adding a system tray icon
//   --config <path>   Override portable config JSON path

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use oledprotect_core::engine::MonitorEngine;
use oledprotect_core::platform;
use oledprotect_core::profile::{AppMode, RuntimeProfile};
use oledprotect_core::tray;
use oledprotect_core::updater;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    let mut apply_portable_update = false;
    let mut update_target: Option<PathBuf> = None;
    let mut wait_pid: u32 = 0;
    let mut reopen_settings = false;
    let mut cleanup_old_files: Vec<PathBuf> = Vec::new();

    let mut open_settings = false;
    let mut open_updates = false;
    let mut show_updated_toast = false;
    let mut background_only = false;
    let mut debug_cli = false;
    let mut dry_run = false;
    let mut no_tray = false;
    let mut config_override: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--apply-portable-update" => apply_portable_update = true,
            "--target" if i + 1 < args.len() => {
                i += 1;
                update_target = Some(PathBuf::from(&args[i]));
            }
            "--wait-pid" if i + 1 < args.len() => {
                i += 1;
                wait_pid = args[i].parse::<u32>().unwrap_or(0);
            }
            "--reopen-settings" => reopen_settings = true,
            "--cleanup-old-portable" if i + 1 < args.len() => {
                i += 1;
                cleanup_old_files.push(PathBuf::from(&args[i]));
            }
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
            _ => {}
        }
        i += 1;
    }

    // Headless zero-GPUI Portable atomic self-swap (zero registry/AppData writes).
    if apply_portable_update {
        if let Some(target) = update_target {
            let _ = updater::run_portable_update_helper(&target, wait_pid, reopen_settings);
        }
        return;
    }

    if !cleanup_old_files.is_empty() {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(700));
            for p in cleanup_old_files {
                updater::cleanup_portable_update_file(&p);
            }
        });
    }

    let profile = RuntimeProfile::resolve(AppMode::Portable, config_override, debug_cli);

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
