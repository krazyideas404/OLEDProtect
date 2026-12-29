// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect-Setup.exe — Self-contained native Rust installer/uninstaller entrypoint.
// Headless CLI flags (`--cleanup-target`, `--install`, `--uninstall --quiet`) execute in pure
// Win32 with ZERO GPUI / DirectX initialization; interactive mode launches the Pure #000000 OLED
// GPUI Setup & Uninstall Wizard.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use oledprotect_core::installer::{self, InstallOptions, StepPhase, UninstallOptions};
use oledprotect_core::platform;
use oledprotect_core::profile::{default_data_dir, default_install_dir};
use std::path::PathBuf;
use std::process::ExitCode;

include!(concat!(env!("OUT_DIR"), "/embedded_payload.rs"));

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // 1. Self-cleanup helper path: runs purely in Win32 with ZERO GPUI init and must NOT prune
    //    other temp helpers while waiting on its parent process.
    if let Some(target_dir) = flag_value(&args, "--cleanup-target") {
        let wait_pid = flag_value(&args, "--wait-pid")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0);
        let remove_data = flag_value(&args, "--remove-data").map(PathBuf::from);
        let _ = installer::run_cleanup_helper(
            &PathBuf::from(target_dir),
            wait_pid,
            remove_data.as_deref(),
        );
        return ExitCode::SUCCESS;
    }

    // Best-effort cleanup of any stale temp cleanup helpers left by prior uninstalls.
    installer::prune_stale_temp_cleanup_helpers();

    let has_install = has_flag(&args, "--install");
    let has_update = has_flag(&args, "--update");
    let has_uninstall = has_flag(&args, "--uninstall");
    let is_quiet = has_flag(&args, "--quiet");

    // 2. Headless CLI install or in-app --update (ZERO GPUI init)
    if has_install || has_update {
        if !is_quiet {
            platform::attach_parent_console();
        }
        if !HAS_EMBEDDED_PAYLOAD && EMBEDDED_APP_EXE.is_empty() {
            eprintln!(
                "OLEDProtect-Setup: no embedded OLEDProtect.exe payload in this development build."
            );
            return ExitCode::FAILURE;
        }

        if let Some(wait_pid) = flag_value(&args, "--wait-pid").and_then(|v| v.parse::<u32>().ok())
        {
            oledprotect_core::updater::wait_for_pid_exit(wait_pid, 15_000);
        }

        let install_dir = flag_value(&args, "--install-dir")
            .map(PathBuf::from)
            .unwrap_or_else(default_install_dir);
        let data_dir = flag_value(&args, "--data-dir")
            .map(PathBuf::from)
            .unwrap_or_else(default_data_dir);

        let enable_startup = if has_update {
            installer::is_startup_enabled()
        } else {
            !has_flag(&args, "--no-start")
        };
        let enable_taskbar_autohide = if has_update {
            false
        } else {
            !has_flag(&args, "--skip-taskbar")
        };
        let cleanup_staging_dir = flag_value(&args, "--cleanup-staging").map(PathBuf::from);
        let reopen_settings_after_install = has_flag(&args, "--reopen-settings");

        let opts = InstallOptions {
            install_dir,
            data_dir,
            enable_startup,
            enable_taskbar_autohide,
            create_start_menu: true,
            launch_after_install: !has_flag(&args, "--no-start"),
            reopen_settings_after_install,
            cleanup_staging_dir,
            clean_install: !has_update && has_flag(&args, "--clean"),
            initial_idle_timeout_secs: None,
        };

        let result = installer::run_install(EMBEDDED_APP_EXE, &opts, |upd| {
            if !is_quiet {
                let tag = match upd.phase {
                    StepPhase::Pending => "...",
                    StepPhase::Running => ">>>",
                    StepPhase::Done => " OK",
                    StepPhase::Failed => "ERR",
                };
                if !upd.detail.trim().is_empty() {
                    println!(
                        "[{tag}] ({}/{}) {} — {}",
                        upd.step_index + 1,
                        upd.total_steps,
                        upd.label,
                        upd.detail
                    );
                } else {
                    println!(
                        "[{tag}] ({}/{}) {}",
                        upd.step_index + 1,
                        upd.total_steps,
                        upd.label
                    );
                }
            }
        });

        return match result {
            Ok(msg) => {
                if !is_quiet {
                    println!("{msg}");
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("OLEDProtect install failed: {err}");
                ExitCode::FAILURE
            }
        };
    }

    // 3. Headless CLI uninstall (ZERO GPUI init)
    if has_uninstall && is_quiet {
        platform::attach_parent_console();
        let force_disable = has_flag(&args, "--force-disable-taskbar");
        let keep_taskbar = has_flag(&args, "--keep-taskbar");
        let remove_data = has_flag(&args, "--remove-data");

        let opts = UninstallOptions {
            restore_taskbar: !keep_taskbar,
            force_disable_taskbar: force_disable,
            remove_data,
        };

        return match installer::run_uninstall(&opts, |_upd| {}) {
            Ok(_) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("OLEDProtect uninstall failed: {err}");
                ExitCode::FAILURE
            }
        };
    }

    // 4. Interactive NVIDIA-inspired GPUI Setup / Uninstall Wizard
    let _ = HAS_EMBEDDED_PAYLOAD;
    oledprotect_ui::launch_setup_window(EMBEDDED_APP_EXE, has_uninstall);
    ExitCode::SUCCESS
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a.eq_ignore_ascii_case(flag))
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    for (idx, arg) in args.iter().enumerate() {
        if arg.eq_ignore_ascii_case(flag) {
            return args.get(idx + 1).cloned();
        }
        let prefix = format!("{flag}=");
        if arg.len() > prefix.len() && arg[..prefix.len()].eq_ignore_ascii_case(&prefix) {
            return Some(arg[prefix.len()..].to_string());
        }
    }
    None
}
