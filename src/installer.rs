// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Clean, zero-admin per-user Windows Installer, Uninstaller & Boot Auto-Start Manager.
//
// Design guarantees (same safe per-user pattern used by VS Code, Discord, and Spotify):
//   - Installs into %LOCALAPPDATA%\Programs\StillGuard (no Administrator/UAC required)
//   - Never writes to HKLM or modifies any system registry keys
//   - Registers ONLY a single isolated per-user Uninstall key under
//     HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\StillGuard
//     so Windows Settings -> Apps -> Installed Apps can uninstall cleanly
//   - Configures Windows boot/logon startup via Windows Task Scheduler (StillGuard_AutoStart)
//     in the interactive user session (no fragile HKCU\Run registry clutter)
//   - Backs up pre-install taskbar auto-hide state to backup_state.json and restores it on uninstall

use crate::config::AppConfig;
use crate::platform;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const TASK_NAME: &str = "StillGuard_AutoStart";
pub const LEGACY_TASK_NAME: &str = "OLED_Protection_AutoMinimize";
pub const UNINSTALL_REG_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\StillGuard";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupState {
    pub taskbar_auto_hide_before_setup: bool,
}

pub fn install_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.trim().is_empty()
    {
        return PathBuf::from(local).join("Programs").join("StillGuard");
    }
    crate::config::resolve_app_dir()
}

pub fn installed_exe_path() -> PathBuf {
    install_dir().join("StillGuard.exe")
}

pub fn start_menu_dir() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|a| {
            PathBuf::from(a)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("StillGuard")
        })
}

pub fn is_installed() -> bool {
    installed_exe_path().exists()
}

/// Returns `true` if the currently executing binary lives inside `%LOCALAPPDATA%\Programs\StillGuard`
/// using canonicalized case-insensitive prefix matching for Windows path safety.
pub fn is_running_from_install_dir() -> bool {
    let target_dir = install_dir();
    let Ok(current_exe) = std::env::current_exe() else {
        return false;
    };
    let target_norm = target_dir
        .canonicalize()
        .unwrap_or(target_dir)
        .to_string_lossy()
        .to_lowercase();
    let exe_norm = current_exe
        .canonicalize()
        .unwrap_or(current_exe)
        .to_string_lossy()
        .to_lowercase();
    let prefix = if target_norm.ends_with('\\') || target_norm.ends_with('/') {
        target_norm
    } else {
        format!("{target_norm}\\")
    };
    exe_norm.starts_with(&prefix)
}

#[cfg(target_os = "windows")]
mod win_installer {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW,
    };
    use windows::core::PCWSTR;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn run_hidden_powershell(script: &str) -> Result<String, String> {
        let output = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                script,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to invoke powershell.exe: {e}"))?;

        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            Err(if !stderr.is_empty() { stderr } else { stdout })
        }
    }

    fn ps_escape(s: &str) -> String {
        s.replace('\'', "''")
    }

    pub fn is_startup_enabled() -> bool {
        let script = format!(
            "if (Get-ScheduledTask -TaskName '{}' -ErrorAction SilentlyContinue) {{ 'ON' }} else {{ 'OFF' }}",
            ps_escape(TASK_NAME)
        );
        run_hidden_powershell(&script)
            .map(|out| out.eq_ignore_ascii_case("ON"))
            .unwrap_or(false)
    }

    pub fn set_startup_enabled(enable: bool, target_exe: Option<&Path>) -> Result<(), String> {
        if enable {
            let exe = match target_exe {
                Some(p) => p.to_path_buf(),
                None => {
                    let inst = installed_exe_path();
                    if inst.exists() {
                        inst
                    } else {
                        std::env::current_exe().map_err(|e| e.to_string())?
                    }
                }
            };
            let work_dir = exe
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(install_dir);

            let script = format!(
                concat!(
                    "$ErrorActionPreference = 'Stop';",
                    "$user = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name;",
                    "$action = New-ScheduledTaskAction -Execute '{}' -WorkingDirectory '{}';",
                    "$trigger = New-ScheduledTaskTrigger -AtLogOn -User $user;",
                    "$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -StartWhenAvailable;",
                    "$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited;",
                    "foreach ($old in @('{}', '{}')) {{ if (Get-ScheduledTask -TaskName $old -ErrorAction SilentlyContinue) {{ Unregister-ScheduledTask -TaskName $old -Confirm:$false }} }};",
                    "Register-ScheduledTask -TaskName '{}' -Description 'StillGuard: Native Rust/GPUI OLED panel protection tray app that minimizes idle windows on Windows logon.' -Action $action -Trigger $trigger -Settings $settings -Principal $principal | Out-Null"
                ),
                ps_escape(&exe.to_string_lossy()),
                ps_escape(&work_dir.to_string_lossy()),
                ps_escape(TASK_NAME),
                ps_escape(LEGACY_TASK_NAME),
                ps_escape(TASK_NAME),
            );
            run_hidden_powershell(&script)?;
        } else {
            let script = format!(
                "foreach ($t in @('{}', '{}')) {{ if (Get-ScheduledTask -TaskName $t -ErrorAction SilentlyContinue) {{ try {{ Stop-ScheduledTask -TaskName $t -ErrorAction SilentlyContinue }} catch {{}}; Unregister-ScheduledTask -TaskName $t -Confirm:$false }} }}",
                ps_escape(TASK_NAME),
                ps_escape(LEGACY_TASK_NAME),
            );
            run_hidden_powershell(&script)?;
        }
        Ok(())
    }

    fn stop_other_stillguard_processes() {
        let my_pid = std::process::id();
        let script = format!(
            concat!(
                "foreach ($name in @('StillGuard', 'OledProtect')) {{ ",
                "  foreach ($p in @(Get-Process -Name $name -ErrorAction SilentlyContinue)) {{ ",
                "    if ($p.Id -ne {}) {{ try {{ Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }} catch {{}} }} ",
                "  }} ",
                "}}"
            ),
            my_pid
        );
        let _ = run_hidden_powershell(&script);
        std::thread::sleep(std::time::Duration::from_millis(350));
    }

    fn create_start_menu_shortcuts(target_exe: &Path, work_dir: &Path) -> Result<(), String> {
        let Some(menu_dir) = start_menu_dir() else {
            return Ok(());
        };
        fs::create_dir_all(&menu_dir).map_err(|e| e.to_string())?;

        let exe_s = ps_escape(&target_exe.to_string_lossy());
        let dir_s = ps_escape(&work_dir.to_string_lossy());
        let menu_s = ps_escape(&menu_dir.to_string_lossy());

        let script = format!(
            concat!(
                "$ws = New-Object -ComObject WScript.Shell;",
                "function Make-Link($name, $args, $desc) {{",
                "  $s = $ws.CreateShortcut((Join-Path '{}' ($name + '.lnk')));",
                "  $s.TargetPath = '{}';",
                "  if ($args) {{ $s.Arguments = $args }};",
                "  $s.WorkingDirectory = '{}';",
                "  $s.Description = $desc;",
                "  $s.Save();",
                "}};",
                "Make-Link 'StillGuard' '' 'Start StillGuard OLED protection in the system tray';",
                "Make-Link 'StillGuard Settings' '--settings' 'Open StillGuard OLED protection settings';",
                "Make-Link 'Uninstall StillGuard' '--uninstall' 'Cleanly uninstall StillGuard and restore taskbar settings';"
            ),
            menu_s, exe_s, dir_s
        );
        run_hidden_powershell(&script)?;
        Ok(())
    }

    fn set_reg_sz(hkey: HKEY, name: &str, value: &str) {
        let n = to_wide(name);
        let v = to_wide(value);
        // SAFETY: `hkey` is an open HKCU key owned by the caller; `v` is null-terminated UTF-16
        // whose byte length is `v.len() * 2` and remains live across RegSetValueExW.
        unsafe {
            let bytes = std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), v.len() * 2);
            let _ = RegSetValueExW(hkey, PCWSTR(n.as_ptr()), Some(0), REG_SZ, Some(bytes));
        }
    }

    fn set_reg_dword(hkey: HKEY, name: &str, value: u32) {
        let n = to_wide(name);
        let bytes = value.to_le_bytes();
        // SAFETY: `hkey` is an open HKCU key owned by the caller; `n` and `bytes` remain live across RegSetValueExW.
        unsafe {
            let _ = RegSetValueExW(hkey, PCWSTR(n.as_ptr()), Some(0), REG_DWORD, Some(&bytes));
        }
    }

    fn register_windows_installed_app(target_exe: &Path, target_dir: &Path) -> Result<(), String> {
        let sk = to_wide(UNINSTALL_REG_SUBKEY);
        let mut hkey = HKEY::default();
        // SAFETY: Creates/opens only the isolated per-user HKCU Uninstall subkey using a valid
        // null-terminated UTF-16 path and closes `hkey` before returning.
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sk.as_ptr()),
                Some(0),
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
            .ok()
            .map_err(|e| format!("Failed to create per-user Uninstall entry: {e}"))?;
        }

        let exe_str = target_exe.to_string_lossy();
        let dir_str = target_dir.to_string_lossy();
        let uninstall_cmd = format!("\"{exe_str}\" --uninstall");
        let quiet_uninstall_cmd = format!("\"{exe_str}\" --uninstall --quiet");
        let size_kb = fs::metadata(target_exe)
            .map(|m| m.len().div_ceil(1024) as u32)
            .unwrap_or(8192);

        set_reg_sz(hkey, "DisplayName", "StillGuard");
        set_reg_sz(hkey, "DisplayVersion", APP_VERSION);
        set_reg_sz(hkey, "Publisher", "Satheesh Kumar Sekar");
        set_reg_sz(hkey, "DisplayIcon", &format!("{exe_str},0"));
        set_reg_sz(hkey, "InstallLocation", &dir_str);
        set_reg_sz(hkey, "UninstallString", &uninstall_cmd);
        set_reg_sz(hkey, "QuietUninstallString", &quiet_uninstall_cmd);
        set_reg_sz(
            hkey,
            "URLInfoAbout",
            "https://github.com/krazyideas404/StillGuard",
        );
        set_reg_dword(hkey, "NoModify", 1);
        set_reg_dword(hkey, "NoRepair", 1);
        set_reg_dword(hkey, "EstimatedSize", size_kb);

        // SAFETY: `hkey` was opened by RegCreateKeyExW above and is closed once here.
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        Ok(())
    }

    fn remove_windows_installed_app_entry() {
        let sk = to_wide(UNINSTALL_REG_SUBKEY);
        // SAFETY: Deletes only our isolated per-user HKCU Uninstall subkey using a null-terminated UTF-16 path.
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(sk.as_ptr()));
        }
    }

    fn schedule_deferred_dir_cleanup(target_dir: &Path, parent_pid: u32) {
        let script_path =
            std::env::temp_dir().join(format!("stillguard_cleanup_{parent_pid}.ps1"));
        let target_escaped = ps_escape(&target_dir.to_string_lossy());
        let script_escaped = ps_escape(&script_path.to_string_lossy());
        let script_body = format!(
            concat!(
                "$parentPid = {}\r\n",
                "$target = '{}'\r\n",
                "$self = '{}'\r\n",
                "try {{ Wait-Process -Id $parentPid -Timeout 30 -ErrorAction SilentlyContinue }} catch {{}}\r\n",
                "for ($i = 0; $i -lt 20; $i++) {{\r\n",
                "    if (-not (Test-Path -LiteralPath $target)) {{ break }}\r\n",
                "    try {{\r\n",
                "        Remove-Item -LiteralPath $target -Recurse -Force -ErrorAction Stop\r\n",
                "        if (-not (Test-Path -LiteralPath $target)) {{ break }}\r\n",
                "    }} catch {{}}\r\n",
                "    Start-Sleep -Milliseconds 300\r\n",
                "}}\r\n",
                "Remove-Item -LiteralPath $self -Force -ErrorAction SilentlyContinue\r\n",
            ),
            parent_pid, target_escaped, script_escaped
        );
        if fs::write(&script_path, script_body).is_ok() {
            let _ = Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(&script_path)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }

    pub fn install(skip_taskbar: bool, no_start: bool, quiet: bool) -> Result<String, String> {
        let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let target_dir = install_dir();
        let target_exe = target_dir.join("StillGuard.exe");

        // 1. Stop any running StillGuard / legacy OledProtect instances so we can update cleanly
        stop_other_stillguard_processes();

        // 2. Copy executable into %LOCALAPPDATA%\Programs\StillGuard (skip if already running from there)
        fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
        let same_path = current_exe
            .canonicalize()
            .ok()
            .zip(target_exe.canonicalize().ok())
            .map(|(a, b)| a == b)
            .unwrap_or(false);
        if !same_path {
            fs::copy(&current_exe, &target_exe)
                .map_err(|e| format!("Could not copy StillGuard.exe to {}: {e}", target_exe.display()))?;
        }

        // 3. Preserve existing installed config.json, or migrate from source folder, or write defaults
        let target_cfg = target_dir.join("config.json");
        if !target_cfg.exists() {
            let sibling_cfg = current_exe
                .parent()
                .map(|p| p.join("config.json"))
                .filter(|p| p.exists());
            if let Some(src_cfg) = sibling_cfg {
                let _ = fs::copy(src_cfg, &target_cfg);
            } else {
                let _ = AppConfig::default().save_to_file(&target_cfg);
            }
        }

        // 4. Backup original taskbar auto-hide state once and enable auto-hide
        let backup_path = target_dir.join("backup_state.json");
        if !skip_taskbar {
            let was_auto_hide = platform::get_taskbar_auto_hide();
            if !backup_path.exists() {
                let backup = BackupState {
                    taskbar_auto_hide_before_setup: was_auto_hide,
                };
                if let Ok(json) = serde_json::to_string_pretty(&backup) {
                    let _ = fs::write(&backup_path, json);
                }
            }
            platform::set_taskbar_auto_hide(true);
        }

        // 5. Register per-user Windows boot/logon auto-start Scheduled Task
        set_startup_enabled(true, Some(&target_exe))?;

        // 6. Create Start Menu shortcuts
        create_start_menu_shortcuts(&target_exe, &target_dir)?;

        // 7. Register single isolated HKCU Uninstall entry for Windows Installed Apps
        register_windows_installed_app(&target_exe, &target_dir)?;

        // 8. Start StillGuard tray daemon from the installed location
        if !no_start {
            let _ = Command::new(&target_exe)
                .current_dir(&target_dir)
                .spawn();
        }

        let msg = format!(
            "StillGuard v{APP_VERSION} installed cleanly.\n\n\
             Location      : {}\n\
             Windows Boot  : Enabled (per-user logon task '{TASK_NAME}')\n\
             Start Menu    : StillGuard & StillGuard Settings\n\
             Uninstall     : Windows Settings -> Apps -> Installed Apps -> StillGuard",
            target_dir.display()
        );
        if !quiet {
            println!("{msg}");
        }
        Ok(msg)
    }

    pub fn uninstall(
        force_disable_taskbar: bool,
        keep_taskbar: bool,
        quiet: bool,
    ) -> Result<String, String> {
        let target_dir = install_dir();
        let current_exe = std::env::current_exe().ok();

        // 1. Stop any running StillGuard / legacy OledProtect instances
        stop_other_stillguard_processes();

        // 2. Remove Scheduled Task(s)
        let _ = set_startup_enabled(false, None);

        // 3. Restore Windows Taskbar Auto-Hide to original backed-up state
        let mut taskbar_note = "Unchanged (kept as-is)".to_string();
        if !keep_taskbar {
            let backup_path = target_dir.join("backup_state.json");
            let alt_backup = current_exe
                .as_ref()
                .and_then(|p| p.parent())
                .map(|d| d.join("backup_state.json"));

            if force_disable_taskbar {
                platform::set_taskbar_auto_hide(false);
                taskbar_note = "Set to OFF (always visible)".to_string();
            } else {
                let found_backup = if backup_path.exists() {
                    Some(backup_path)
                } else {
                    alt_backup.filter(|p| p.exists())
                };
                if let Some(bp) = found_backup {
                    if let Ok(raw) = fs::read_to_string(&bp) {
                        if let Ok(parsed) = serde_json::from_str::<BackupState>(&raw) {
                            platform::set_taskbar_auto_hide(parsed.taskbar_auto_hide_before_setup);
                            taskbar_note = format!(
                                "Restored to original pre-install state ({})",
                                if parsed.taskbar_auto_hide_before_setup {
                                    "ON"
                                } else {
                                    "OFF"
                                }
                            );
                        } else {
                            platform::set_taskbar_auto_hide(false);
                            taskbar_note = "Restored to OFF".to_string();
                        }
                    }
                    let _ = fs::remove_file(bp);
                } else {
                    platform::set_taskbar_auto_hide(false);
                    taskbar_note = "Set to OFF (always visible)".to_string();
                }
            }
        }

        // 4. Remove Start Menu shortcut folder
        if let Some(menu_dir) = start_menu_dir()
            && menu_dir.exists()
        {
            let _ = fs::remove_dir_all(&menu_dir);
        }

        // 5. Remove ONLY our isolated per-user Uninstall registry key
        remove_windows_installed_app_entry();

        // 6. Clean up %LOCALAPPDATA%\Programs\StillGuard immediately if running externally;
        //    if running from inside the install dir, defer until AFTER any modal dialog so
        //    Wait-Process cleanly deletes the folder once this process exits.
        let running_inside = is_running_from_install_dir();
        if target_dir.exists() && !running_inside {
            let _ = fs::remove_dir_all(&target_dir);
        }

        let summary = format!(
            "StillGuard has been completely uninstalled.\n\n\
             - Startup task removed\n\
             - Start Menu shortcuts & Installed Apps entry removed\n\
             - Taskbar Auto-Hide: {taskbar_note}\n\
             - No system registry keys were modified."
        );
        if !quiet {
            println!("{summary}");
            platform::show_message_box("StillGuard Uninstalled", &summary, false);
        }
        if running_inside && target_dir.exists() {
            schedule_deferred_dir_cleanup(&target_dir, std::process::id());
        }
        Ok(summary)
    }
}

#[cfg(not(target_os = "windows"))]
mod win_installer {
    use super::*;

    pub fn is_startup_enabled() -> bool {
        false
    }
    pub fn set_startup_enabled(_: bool, _: Option<&Path>) -> Result<(), String> {
        Ok(())
    }
    pub fn install(_: bool, _: bool, _: bool) -> Result<String, String> {
        Err("Windows installer is only supported on Windows.".to_string())
    }
    pub fn uninstall(_: bool, _: bool, _: bool) -> Result<String, String> {
        Err("Windows uninstaller is only supported on Windows.".to_string())
    }
}

pub use win_installer::*;
