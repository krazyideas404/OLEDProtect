// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect Portable — Standalone zero-OS-footprint executable (0 MB VRAM tray daemon +
// on-demand GPUI Settings window; zero registry writes, zero Task Scheduler, zero Start Menu).
// CLI flags (POSIX only):
//   --settings        Open the GPU-accelerated Settings window (frees 100% VRAM on close)
//   --debug           Enable opt-in rotating debug log next to the executable
//   --dry-run         Attach parent console and print live OLED protection diagnostics
//   --no-tray         Run daemon headlessly without adding a system tray icon
//   --config <path>   Override portable config JSON path

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use oledprotect_core::engine::MonitorEngine;
use oledprotect_core::platform;
use oledprotect_core::profile::{AppMode, RuntimeProfile};
use oledprotect_core::tray;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    let mut open_settings = false;
    let mut debug_cli = false;
    let mut dry_run = false;
    let mut no_tray = false;
    let mut config_override: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--settings" => open_settings = true,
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

    let profile = RuntimeProfile::resolve(AppMode::Portable, config_override, debug_cli);

    if dry_run {
        platform::attach_parent_console();
        let mut engine = MonitorEngine::new(profile);
        engine.print_dry_diagnostics();
        return;
    }

    if open_settings {
        oledprotect_ui::launch_settings_window(profile);
        return;
    }

    tray::run_daemon(profile, no_tray);
}
