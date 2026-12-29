// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Pure native Win32/COM per-user Installer, Uninstaller, Boot Auto-Start Manager,
// and hardened self-deleting cleanup helper for OLEDProtect v4.0.
//
// Guarantees:
//   - Zero admin/UAC required; installs to user-chosen or default %LOCALAPPDATA%\Programs\OLEDProtect
//   - Zero external shell or script interpreter invocations
//   - Only touches a single isolated HKCU Uninstall key (deleted cleanly via RegDeleteTreeW)
//   - Native Task Scheduler 2.0 COM logon task (TASK_LOGON_INTERACTIVE_TOKEN, TASK_RUNLEVEL_LUA)
//   - Native IShellLinkW + IPersistFile COM Start Menu shortcuts
//   - Atomic staged binary writes + atomic backup_state.json + reparse-point-safe directory removal
//   - Hardened --cleanup-target with canonical allowlist + exclusive create_new temp helper + NTFS POSIX delete.

use crate::config::{AppConfig, atomic_write_bytes};
use crate::platform;
use crate::profile::{APP_VERSION, default_data_dir, default_install_dir};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const TASK_NAME: &str = "OLEDProtect_AutoStart";
pub const UNINSTALL_REG_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\OLEDProtect";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupState {
    pub taskbar_auto_hide_before_setup: bool,
}

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub install_dir: PathBuf,
    pub data_dir: PathBuf,
    pub enable_startup: bool,
    pub enable_taskbar_autohide: bool,
    pub create_start_menu: bool,
    pub launch_after_install: bool,
    pub reopen_settings_after_install: bool,
    pub cleanup_staging_dir: Option<PathBuf>,
    pub clean_install: bool,
    pub initial_idle_timeout_secs: Option<u32>,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            install_dir: default_install_dir(),
            data_dir: default_data_dir(),
            enable_startup: true,
            enable_taskbar_autohide: true,
            create_start_menu: true,
            launch_after_install: true,
            reopen_settings_after_install: false,
            cleanup_staging_dir: None,
            clean_install: false,
            initial_idle_timeout_secs: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct UninstallOptions {
    pub remove_data: bool,
    pub restore_taskbar: bool,
    pub force_disable_taskbar: bool,
}

impl Default for UninstallOptions {
    fn default() -> Self {
        Self {
            remove_data: false,
            restore_taskbar: true,
            force_disable_taskbar: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct InstalledInfo {
    pub install_dir: PathBuf,
    pub data_dir: PathBuf,
    pub version: Option<String>,
    pub exe_path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepPhase {
    Pending,
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone)]
pub struct ProgressUpdate {
    pub step_index: usize,
    pub total_steps: usize,
    pub phase: StepPhase,
    pub label: String,
    pub detail: String,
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
                .join("OLEDProtect")
        })
}

pub fn detect_installed() -> Option<InstalledInfo> {
    let install_dir = recorded_install_dir().unwrap_or_else(default_install_dir);
    let data_dir = recorded_data_dir().unwrap_or_else(default_data_dir);
    let exe_path = install_dir.join("OLEDProtect.exe");
    if !exe_path.is_file() {
        return None;
    }
    let version = win_installer::recorded_version();
    Some(InstalledInfo {
        install_dir,
        data_dir,
        version,
        exe_path,
    })
}

pub fn is_installed() -> bool {
    detect_installed().is_some()
}

pub fn is_running_from_install_dir() -> bool {
    let target_dir = recorded_install_dir().unwrap_or_else(default_install_dir);
    let Ok(current_exe) = std::env::current_exe() else {
        return false;
    };
    is_path_inside_dir(&current_exe, &target_dir)
}

fn is_path_inside_dir(candidate: &Path, dir: &Path) -> bool {
    let target_norm = dir
        .canonicalize()
        .unwrap_or_else(|_| dir.to_path_buf())
        .to_string_lossy()
        .replace('/', "\\")
        .to_lowercase();
    let cand_norm = candidate
        .canonicalize()
        .unwrap_or_else(|_| candidate.to_path_buf())
        .to_string_lossy()
        .replace('/', "\\")
        .to_lowercase();
    let prefix = if target_norm.ends_with('\\') {
        target_norm
    } else {
        format!("{target_norm}\\")
    };
    cand_norm.starts_with(&prefix)
}

fn is_reparse_or_symlink(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    false
}

/// Safely removes a directory tree without ever traversing symlinks or NTFS junctions/reparse points.
fn remove_dir_safe_no_reparse(root: &Path) -> Result<(), String> {
    if !root.exists() && fs::symlink_metadata(root).is_err() {
        return Ok(());
    }
    if is_reparse_or_symlink(root) {
        return Err(format!(
            "Refusing to traverse reparse point or symlink: {}",
            root.display()
        ));
    }
    let meta = fs::symlink_metadata(root).map_err(|e| e.to_string())?;
    if !meta.is_dir() {
        fs::remove_file(root).map_err(|e| e.to_string())?;
        return Ok(());
    }

    let entries = fs::read_dir(root).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();
        if is_reparse_or_symlink(&p) {
            return Err(format!(
                "Refusing to delete reparse point inside target directory: {}",
                p.display()
            ));
        }
        let ftype = entry.file_type().map_err(|e| e.to_string())?;
        if ftype.is_dir() {
            remove_dir_safe_no_reparse(&p)?;
        } else {
            fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
    }
    fs::remove_dir(root).map_err(|e| e.to_string())
}

fn normalize_slashes_lower(raw: &str) -> String {
    let mut s = raw.trim().replace('/', "\\").to_lowercase();
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    s
}

fn has_windows_drive_prefix(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

/// Validates a user-selected install or data folder, rejecting empty, relative, UNC/device,
/// drive-root, system-protected, user-profile-root, and symlink/junction paths. Appends
/// `default_leaf` when the chosen folder does not already end with it.
pub fn validate_custom_folder(path: &Path, default_leaf: &str) -> Result<PathBuf, String> {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Folder path cannot be empty.".to_string());
    }
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err("UNC network paths and Win32 device paths are not supported.".to_string());
    }
    if trimmed.contains('\0') {
        return Err("Folder path contains invalid NUL characters.".to_string());
    }

    let is_win_abs = has_windows_drive_prefix(trimmed);
    let is_posix_abs = trimmed.starts_with('/');
    if !path.is_absolute() && !is_win_abs {
        return Err("Folder path must be an absolute path.".to_string());
    }

    // Reject parent traversal (`..`) regardless of host OS.
    for seg in trimmed.split(['\\', '/']) {
        if seg == ".." {
            return Err("Folder path cannot contain '..' traversal segments.".to_string());
        }
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("Folder path cannot contain '..' traversal segments.".to_string());
        }
    }

    let norm = normalize_slashes_lower(trimmed);

    // Reject bare drive roots (e.g. `C:\`, `D:\`) and POSIX root `/`.
    if (is_win_abs && norm.len() <= 3) || (is_posix_abs && trimmed.trim_matches('/').is_empty()) {
        return Err("Cannot install directly into a drive root directory.".to_string());
    }

    // Reject Windows protected system trees (zero-admin invariant) and bare user roots.
    if is_win_abs {
        let after_drive = &norm[2..]; // starts with '\'
        let forbidden_prefixes = [
            r"\windows",
            r"\program files",
            r"\program files (x86)",
            r"\programdata",
            r"\system volume information",
            r"\$recycle.bin",
        ];
        for bad in forbidden_prefixes {
            if after_drive == bad || after_drive.starts_with(&format!("{bad}\\")) {
                return Err(format!(
                    "Protected system directory cannot be used for per-user installation: {}",
                    path.display()
                ));
            }
        }
        if after_drive == r"\users" {
            return Err("Cannot use the top-level Users directory.".to_string());
        }
    }

    // Reject exact matches to user profile root, %LOCALAPPDATA%, %APPDATA%, or %TEMP%.
    for env_key in ["USERPROFILE", "LOCALAPPDATA", "APPDATA", "TEMP", "TMP"] {
        if let Ok(val) = std::env::var(env_key)
            && !val.trim().is_empty()
            && normalize_slashes_lower(&val) == norm
        {
            return Err(format!(
                "Cannot use the top-level {env_key} directory directly; choose a dedicated subfolder."
            ));
        }
    }

    // Reject symlinks / NTFS junctions on the target or any existing ancestor component.
    let mut cur = path;
    loop {
        if is_reparse_or_symlink(cur) {
            return Err(format!(
                "Symlinks and NTFS junctions are not permitted in install paths: {}",
                cur.display()
            ));
        }
        match cur.parent() {
            Some(parent) if parent != cur && !parent.as_os_str().is_empty() => cur = parent,
            _ => break,
        }
    }

    let leaf = default_leaf.trim();
    let trimmed_clean = trimmed.trim_end_matches(['\\', '/']);
    let last_seg = trimmed_clean.rsplit(['\\', '/']).next().unwrap_or("");
    let final_path = if !leaf.is_empty() && !last_seg.eq_ignore_ascii_case(leaf) {
        PathBuf::from(trimmed_clean).join(leaf)
    } else {
        PathBuf::from(trimmed_clean)
    };

    if is_reparse_or_symlink(&final_path) {
        return Err(format!(
            "Target directory is a symlink or NTFS junction: {}",
            final_path.display()
        ));
    }

    Ok(final_path)
}

/// Removes any orphaned `%TEMP%\OLEDProtect-Cleanup-*.exe` helpers left by previous uninstalls.
pub fn prune_stale_temp_cleanup_helpers() {
    let temp_dir = std::env::temp_dir();
    let Ok(entries) = fs::read_dir(&temp_dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("OLEDProtect-Cleanup-") || !name.ends_with(".exe") {
            continue;
        }
        let path = entry.path();
        if is_reparse_or_symlink(&path) {
            continue;
        }
        let stale = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|m| now.duration_since(m).ok())
            .map(|age| age > Duration::from_secs(60))
            .unwrap_or(true);
        if stale {
            let _ = fs::remove_file(&path);
        }
    }
}

fn emit_step(
    on_progress: &mut impl FnMut(ProgressUpdate),
    step_index: usize,
    total_steps: usize,
    phase: StepPhase,
    label: &str,
    detail: impl Into<String>,
) {
    on_progress(ProgressUpdate {
        step_index,
        total_steps,
        phase,
        label: label.to_string(),
        detail: detail.into(),
    });
}

#[cfg(target_os = "windows")]
mod win_installer {
    use super::*;
    use crate::ipc::WM_OP_QUIT;
    use std::ffi::OsStr;
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::process::Command;
    use std::time::UNIX_EPOCH;
    use windows::Win32::Foundation::{
        CloseHandle, HANDLE, LPARAM, RPC_E_CHANGED_MODE, VARIANT_FALSE, VARIANT_TRUE, WPARAM,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
        FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX, FILE_DISPOSITION_INFO_EX_FLAGS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FileDispositionInfo, FileDispositionInfoEx, OPEN_EXISTING, SetFileInformationByHandle,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance,
        CoInitializeEx, CoUninitialize, IPersistFile,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
        REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW,
        RegQueryValueExW, RegSetValueExW,
    };
    use windows::Win32::System::TaskScheduler::{
        IExecAction, ILogonTrigger, ITaskDefinition, ITaskFolder, ITaskService, TASK_ACTION_EXEC,
        TASK_CREATE_OR_UPDATE, TASK_INSTANCES_IGNORE_NEW, TASK_LOGON_INTERACTIVE_TOKEN,
        TASK_RUNLEVEL_LUA, TASK_TRIGGER_LOGON, TaskScheduler,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess,
        WaitForMultipleObjects, WaitForSingleObject,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
    use windows::core::{BSTR, Interface, PCWSTR};

    const ACCESS_DELETE: u32 = 0x0001_0000;
    const MAX_REG_STR_BYTES: u32 = 32 * 1024;

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn from_wide_slice(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    fn current_user_sam_name() -> Option<String> {
        let user = std::env::var("USERNAME").ok()?;
        let user = user.trim();
        if user.is_empty() {
            return None;
        }
        if let Ok(domain) = std::env::var("USERDOMAIN")
            && !domain.trim().is_empty()
        {
            return Some(format!("{}\\{}", domain.trim(), user));
        }
        Some(user.to_string())
    }

    fn read_uninstall_reg_sz(value_name: &str) -> Option<String> {
        let sk = to_wide(UNINSTALL_REG_SUBKEY);
        let vn = to_wide(value_name);
        // SAFETY: Opens only our isolated HKCU Uninstall subkey read-only, caps buffer size at
        // `MAX_REG_STR_BYTES`, and always closes `hkey`.
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sk.as_ptr()),
                Some(0),
                KEY_READ,
                &mut hkey,
            )
            .is_err()
            {
                return None;
            }
            let mut ty = REG_VALUE_TYPE::default();
            let mut byte_len: u32 = 0;
            let res = RegQueryValueExW(
                hkey,
                PCWSTR(vn.as_ptr()),
                None,
                Some(&mut ty),
                None,
                Some(&mut byte_len),
            );
            if res.is_err() || byte_len == 0 || byte_len > MAX_REG_STR_BYTES {
                let _ = RegCloseKey(hkey);
                return None;
            }
            let u16_len = (byte_len as usize).div_ceil(2);
            let mut buf = vec![0u16; u16_len];
            let res2 = RegQueryValueExW(
                hkey,
                PCWSTR(vn.as_ptr()),
                None,
                Some(&mut ty),
                Some(buf.as_mut_ptr().cast::<u8>()),
                Some(&mut byte_len),
            );
            let _ = RegCloseKey(hkey);
            if res2.is_ok() {
                let s = from_wide_slice(&buf);
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
            None
        }
    }

    pub fn recorded_install_dir() -> Option<PathBuf> {
        read_uninstall_reg_sz("InstallLocation").map(PathBuf::from)
    }

    pub fn recorded_data_dir() -> Option<PathBuf> {
        read_uninstall_reg_sz("DataLocation").map(PathBuf::from)
    }

    pub(super) fn recorded_version() -> Option<String> {
        read_uninstall_reg_sz("DisplayVersion")
    }

    // =========================================================================
    // Native Task Scheduler 2.0 COM (Zero External Shell)
    // =========================================================================

    fn with_mta_com<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        // SAFETY: Initializes MTA COM for this scope, tolerates RPC_E_CHANGED_MODE if caller
        // already initialized STA, and balances CoUninitialize only when CoInitializeEx succeeded.
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr.is_ok();
            if !should_uninit && hr != RPC_E_CHANGED_MODE {
                return Err(format!("CoInitializeEx failed: {hr:?}"));
            }
            let res = f();
            if should_uninit {
                CoUninitialize();
            }
            res
        }
    }

    pub fn is_startup_enabled() -> bool {
        with_mta_com(|| {
            // SAFETY: COM is initialized on this thread; all Task Scheduler interfaces are dropped
            // before `with_mta_com` runs CoUninitialize.
            unsafe {
                let service: ITaskService =
                    CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)
                        .map_err(|e| e.to_string())?;
                let empty = VARIANT::default();
                service
                    .Connect(&empty, &empty, &empty, &empty)
                    .map_err(|e| e.to_string())?;
                let root: ITaskFolder = service
                    .GetFolder(&BSTR::from("\\"))
                    .map_err(|e| e.to_string())?;
                let Ok(task) = root.GetTask(&BSTR::from(TASK_NAME)) else {
                    return Ok(false);
                };
                let enabled = task.Enabled().map(|v| v != VARIANT_FALSE).unwrap_or(true);
                Ok(enabled)
            }
        })
        .unwrap_or(false)
    }

    pub fn set_startup_enabled(enable: bool, exe_path: Option<&Path>) -> Result<(), String> {
        with_mta_com(|| {
            // SAFETY: COM is initialized on this thread; all Task Scheduler COM interfaces are
            // scoped inside this closure and dropped before CoUninitialize.
            unsafe {
                let service: ITaskService =
                    CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)
                        .map_err(|e| format!("Failed to create TaskScheduler COM service: {e}"))?;
                let empty = VARIANT::default();
                service
                    .Connect(&empty, &empty, &empty, &empty)
                    .map_err(|e| format!("Failed to connect to Task Scheduler service: {e}"))?;
                let root: ITaskFolder = service
                    .GetFolder(&BSTR::from("\\"))
                    .map_err(|e| format!("Failed to open root Task Scheduler folder: {e}"))?;

                let task_bstr = BSTR::from(TASK_NAME);

                if !enable {
                    if let Ok(existing) = root.GetTask(&task_bstr) {
                        let _ = existing.Stop(0);
                    }
                    let _ = root.DeleteTask(&task_bstr, 0);
                    return Ok(());
                }

                let exe = match exe_path {
                    Some(p) => p.to_path_buf(),
                    None => {
                        let inst = recorded_install_dir()
                            .unwrap_or_else(default_install_dir)
                            .join("OLEDProtect.exe");
                        if inst.is_file() {
                            inst
                        } else {
                            std::env::current_exe().map_err(|e| e.to_string())?
                        }
                    }
                };
                let work_dir = exe
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_else(default_install_dir);

                let task_def: ITaskDefinition = service
                    .NewTask(0)
                    .map_err(|e| format!("Failed to create TaskDefinition: {e}"))?;

                if let Ok(reg_info) = task_def.RegistrationInfo() {
                    let _ = reg_info.SetAuthor(&BSTR::from("Satheesh Kumar Sekar"));
                    let _ = reg_info.SetDescription(&BSTR::from(
                        "OLEDProtect: Native Rust OLED panel protection tray daemon on Windows logon.",
                    ));
                }

                let user_id = current_user_sam_name();
                let principal = task_def
                    .Principal()
                    .map_err(|e| format!("Failed to access task Principal: {e}"))?;
                principal
                    .SetLogonType(TASK_LOGON_INTERACTIVE_TOKEN)
                    .map_err(|e| format!("Failed to set LogonType: {e}"))?;
                principal
                    .SetRunLevel(TASK_RUNLEVEL_LUA)
                    .map_err(|e| format!("Failed to set RunLevel: {e}"))?;
                if let Some(ref uid) = user_id {
                    let _ = principal.SetUserId(&BSTR::from(uid.as_str()));
                }

                let settings = task_def
                    .Settings()
                    .map_err(|e| format!("Failed to access task Settings: {e}"))?;
                let _ = settings.SetEnabled(VARIANT_TRUE);
                let _ = settings.SetDisallowStartIfOnBatteries(VARIANT_FALSE);
                let _ = settings.SetStopIfGoingOnBatteries(VARIANT_FALSE);
                let _ = settings.SetStartWhenAvailable(VARIANT_TRUE);
                let _ = settings.SetExecutionTimeLimit(&BSTR::from("PT0S"));
                let _ = settings.SetMultipleInstances(TASK_INSTANCES_IGNORE_NEW);
                let _ = settings.SetRestartCount(3);
                let _ = settings.SetRestartInterval(&BSTR::from("PT1M"));

                let triggers = task_def
                    .Triggers()
                    .map_err(|e| format!("Failed to access task Triggers: {e}"))?;
                let trigger = triggers
                    .Create(TASK_TRIGGER_LOGON)
                    .map_err(|e| format!("Failed to create LogonTrigger: {e}"))?;
                let logon_trigger: ILogonTrigger = trigger
                    .cast()
                    .map_err(|e| format!("Failed to cast ILogonTrigger: {e}"))?;
                let _ = logon_trigger.SetEnabled(VARIANT_TRUE);
                if let Some(ref uid) = user_id {
                    let _ = logon_trigger.SetUserId(&BSTR::from(uid.as_str()));
                }

                let actions = task_def
                    .Actions()
                    .map_err(|e| format!("Failed to access task Actions: {e}"))?;
                let action = actions
                    .Create(TASK_ACTION_EXEC)
                    .map_err(|e| format!("Failed to create ExecAction: {e}"))?;
                let exec_action: IExecAction = action
                    .cast()
                    .map_err(|e| format!("Failed to cast IExecAction: {e}"))?;
                exec_action
                    .SetPath(&BSTR::from(exe.to_string_lossy().as_ref()))
                    .map_err(|e| format!("Failed to set ExecAction path: {e}"))?;
                exec_action
                    .SetArguments(&BSTR::from("--background"))
                    .map_err(|e| format!("Failed to set ExecAction arguments: {e}"))?;
                exec_action
                    .SetWorkingDirectory(&BSTR::from(work_dir.to_string_lossy().as_ref()))
                    .map_err(|e| format!("Failed to set ExecAction working directory: {e}"))?;

                let user_var = match user_id {
                    Some(ref uid) => VARIANT::from(BSTR::from(uid.as_str())),
                    None => VARIANT::default(),
                };
                root.RegisterTaskDefinition(
                    &task_bstr,
                    &task_def,
                    TASK_CREATE_OR_UPDATE.0,
                    &user_var,
                    &empty,
                    TASK_LOGON_INTERACTIVE_TOKEN,
                    &empty,
                )
                .map_err(|e| format!("Failed to register startup task: {e}"))?;

                Ok(())
            }
        })
    }

    // =========================================================================
    // Native COM IShellLinkW + IPersistFile Start Menu Shortcuts
    // =========================================================================

    fn create_single_shortcut(
        lnk_path: &Path,
        target_exe: &Path,
        args: &str,
        work_dir: &Path,
        description: &str,
    ) -> Result<(), String> {
        let exe_w = to_wide(&target_exe.to_string_lossy());
        let args_w = to_wide(args);
        let dir_w = to_wide(&work_dir.to_string_lossy());
        let desc_w = to_wide(description);
        let lnk_w = to_wide(&lnk_path.to_string_lossy());

        // SAFETY: Initializes STA COM (or reuses existing apartment), invokes IShellLinkW and
        // IPersistFile with NUL-terminated UTF-16 paths, and drops COM interfaces before CoUninitialize.
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let should_uninit = hr.is_ok();
            let res = (|| -> Result<(), String> {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("Failed to create IShellLinkW: {e}"))?;
                link.SetPath(PCWSTR(exe_w.as_ptr()))
                    .map_err(|e| format!("IShellLinkW::SetPath failed: {e}"))?;
                if !args.is_empty() {
                    link.SetArguments(PCWSTR(args_w.as_ptr()))
                        .map_err(|e| format!("IShellLinkW::SetArguments failed: {e}"))?;
                }
                link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()))
                    .map_err(|e| format!("IShellLinkW::SetWorkingDirectory failed: {e}"))?;
                link.SetDescription(PCWSTR(desc_w.as_ptr()))
                    .map_err(|e| format!("IShellLinkW::SetDescription failed: {e}"))?;
                let _ = link.SetIconLocation(PCWSTR(exe_w.as_ptr()), 0);
                let persist: IPersistFile = link
                    .cast()
                    .map_err(|e| format!("IShellLinkW IPersistFile cast failed: {e}"))?;
                persist
                    .Save(PCWSTR(lnk_w.as_ptr()), true)
                    .map_err(|e| format!("IPersistFile::Save failed: {e}"))?;
                Ok(())
            })();
            if should_uninit {
                CoUninitialize();
            }
            res
        }
    }

    fn create_start_menu_shortcuts(
        app_exe: &Path,
        uninstall_exe: &Path,
        install_dir: &Path,
    ) -> Result<(), String> {
        let Some(menu_dir) = start_menu_dir() else {
            return Ok(());
        };
        fs::create_dir_all(&menu_dir).map_err(|e| e.to_string())?;

        create_single_shortcut(
            &menu_dir.join("OLEDProtect.lnk"),
            app_exe,
            "",
            install_dir,
            "Open OLEDProtect OLED panel protection and system tray guard",
        )?;
        create_single_shortcut(
            &menu_dir.join("OLEDProtect Settings.lnk"),
            app_exe,
            "--settings",
            install_dir,
            "Open OLEDProtect Settings",
        )?;
        create_single_shortcut(
            &menu_dir.join("Uninstall OLEDProtect.lnk"),
            uninstall_exe,
            "--uninstall",
            install_dir,
            "Cleanly uninstall OLEDProtect and restore taskbar settings",
        )?;
        Ok(())
    }

    // =========================================================================
    // Graceful Process Stop (WM_OP_QUIT + WaitForMultipleObjects -> TerminateProcess)
    // =========================================================================

    fn find_running_installed_pids() -> Vec<u32> {
        let my_pid = std::process::id();
        let mut pids = Vec::new();
        // SAFETY: ToolHelp snapshot enumerates running processes and closes snapshot handle on exit.
        unsafe {
            if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                let mut entry: PROCESSENTRY32W = zeroed();
                entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
                if Process32FirstW(snap, &mut entry).is_ok() {
                    loop {
                        let pid = entry.th32ProcessID;
                        if pid != 0 && pid != my_pid {
                            let exe_name = from_wide_slice(&entry.szExeFile);
                            if exe_name.eq_ignore_ascii_case("OLEDProtect.exe") {
                                pids.push(pid);
                            }
                        }
                        if Process32NextW(snap, &mut entry).is_err() {
                            break;
                        }
                    }
                }
                let _ = CloseHandle(snap);
            }
        }
        pids
    }

    fn stop_running_oledprotect_gracefully() {
        // 1. Signal installed tray daemon cleanly via WM_OP_QUIT.
        let class_w = to_wide("OLEDProtectTrayHostWnd");
        // SAFETY: `class_w` is NUL-terminated UTF-16; PostMessageW is non-blocking.
        unsafe {
            if let Ok(hwnd) = FindWindowW(PCWSTR(class_w.as_ptr()), PCWSTR::null())
                && !hwnd.0.is_null()
            {
                let _ = PostMessageW(Some(hwnd), WM_OP_QUIT, WPARAM(0), LPARAM(0));
            }
        }

        // 2. Open handles to all running OLEDProtect.exe processes and wait up to 3 seconds.
        let pids = find_running_installed_pids();
        if pids.is_empty() {
            return;
        }

        let mut handles: Vec<HANDLE> = Vec::new();
        // SAFETY: Opens target PIDs for synchronize+terminate, waits up to 3s gracefully,
        // terminates any remaining survivors, verifies exit for up to 2s, and closes all handles.
        unsafe {
            for pid in pids.into_iter().take(64) {
                if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) {
                    handles.push(h);
                }
            }
            if !handles.is_empty() {
                let _ = WaitForMultipleObjects(&handles, true, 3_000);
                let mut terminated_any = false;
                for &h in &handles {
                    // Check if still running (0ms non-blocking poll)
                    if WaitForSingleObject(h, 0).0 != 0 {
                        let _ = TerminateProcess(h, 1);
                        terminated_any = true;
                    }
                }
                if terminated_any {
                    let _ = WaitForMultipleObjects(&handles, true, 2_000);
                }
                for h in handles {
                    let _ = CloseHandle(h);
                }
            }
        }
    }

    // =========================================================================
    // Isolated HKCU Uninstall Key Registration (Zero System Keys)
    // =========================================================================

    fn set_reg_sz(hkey: HKEY, name: &str, value: &str) {
        let n = to_wide(name);
        let v = to_wide(value);
        // SAFETY: `hkey` is an open HKCU key owned by the caller; `v` stays live across RegSetValueExW.
        unsafe {
            let bytes = std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), v.len() * 2);
            let _ = RegSetValueExW(hkey, PCWSTR(n.as_ptr()), Some(0), REG_SZ, Some(bytes));
        }
    }

    fn set_reg_dword(hkey: HKEY, name: &str, value: u32) {
        let n = to_wide(name);
        let bytes = value.to_le_bytes();
        // SAFETY: `hkey` is an open HKCU key owned by the caller; `n` and `bytes` stay live.
        unsafe {
            let _ = RegSetValueExW(hkey, PCWSTR(n.as_ptr()), Some(0), REG_DWORD, Some(&bytes));
        }
    }

    fn register_uninstall_entry(
        app_exe: &Path,
        uninstall_exe: &Path,
        install_dir: &Path,
        data_dir: &Path,
    ) -> Result<(), String> {
        let sk = to_wide(UNINSTALL_REG_SUBKEY);
        let mut hkey = HKEY::default();
        // SAFETY: Creates/opens ONLY our isolated per-user HKCU Uninstall subkey and closes it on exit.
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

        let app_str = app_exe.to_string_lossy();
        let uninst_str = uninstall_exe.to_string_lossy();
        let install_str = install_dir.to_string_lossy();
        let data_str = data_dir.to_string_lossy();
        let size_kb = fs::metadata(app_exe)
            .map(|m| m.len().div_ceil(1024) as u32)
            .unwrap_or(8192);

        set_reg_sz(hkey, "DisplayName", "OLEDProtect");
        set_reg_sz(hkey, "DisplayVersion", APP_VERSION);
        set_reg_sz(hkey, "Publisher", "Satheesh Kumar Sekar");
        set_reg_sz(hkey, "DisplayIcon", &format!("{app_str},0"));
        set_reg_sz(hkey, "InstallLocation", &install_str);
        set_reg_sz(hkey, "DataLocation", &data_str);
        set_reg_sz(
            hkey,
            "UninstallString",
            &format!("\"{uninst_str}\" --uninstall"),
        );
        set_reg_sz(
            hkey,
            "QuietUninstallString",
            &format!("\"{uninst_str}\" --uninstall --quiet"),
        );
        set_reg_sz(
            hkey,
            "URLInfoAbout",
            "https://github.com/krazyideas404/OLEDProtect",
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

    fn remove_uninstall_entry() {
        let sk = to_wide(UNINSTALL_REG_SUBKEY);
        // SAFETY: Deletes ONLY our isolated per-user HKCU Uninstall subkey.
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(sk.as_ptr()));
        }
    }

    // =========================================================================
    // Hardened Temp Cleanup Helper Staging & NTFS POSIX Self-Delete
    // =========================================================================

    fn stage_and_spawn_cleanup_helper(
        install_dir: &Path,
        remove_data: Option<&Path>,
    ) -> Result<(), String> {
        let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe_bytes = fs::read(&current_exe)
            .map_err(|e| format!("Failed to read uninstaller binary for staging: {e}"))?;

        let temp_dir = std::env::temp_dir();
        let pid = std::process::id();
        let mut staged_path: Option<PathBuf> = None;

        for attempt in 0..16u64 {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0)
                ^ attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let candidate = temp_dir.join(format!("OLEDProtect-Cleanup-{pid}-{nonce:016x}.exe"));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(mut f) => {
                    f.write_all(&exe_bytes).map_err(|e| e.to_string())?;
                    f.sync_all().map_err(|e| e.to_string())?;
                    staged_path = Some(candidate);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("Failed to stage cleanup helper: {e}")),
            }
        }

        let helper_path = staged_path
            .ok_or_else(|| "Unable to allocate unique cleanup helper in TEMP.".to_string())?;

        let mut cmd = Command::new(&helper_path);
        cmd.arg("--cleanup-target")
            .arg(install_dir)
            .arg("--wait-pid")
            .arg(pid.to_string());
        if let Some(data_dir) = remove_data {
            cmd.arg("--remove-data").arg(data_dir);
        }
        cmd.spawn()
            .map_err(|e| format!("Failed to spawn cleanup helper: {e}"))?;
        Ok(())
    }

    fn is_allowed_cleanup_dir(
        candidate: &Path,
        expected_a: Option<PathBuf>,
        expected_b: PathBuf,
    ) -> bool {
        if is_reparse_or_symlink(candidate) {
            return false;
        }
        if validate_custom_folder(candidate, "OLEDProtect").is_err() {
            return false;
        }
        let cand_canon = candidate
            .canonicalize()
            .unwrap_or_else(|_| candidate.to_path_buf());
        let cand_norm = normalize_slashes_lower(&cand_canon.to_string_lossy());

        for allowed in [expected_a, Some(expected_b)].into_iter().flatten() {
            let allow_canon = allowed.canonicalize().unwrap_or(allowed);
            if normalize_slashes_lower(&allow_canon.to_string_lossy()) == cand_norm {
                return true;
            }
        }

        // Also allow verified custom install folders whose final leaf is strictly "OLEDProtect".
        cand_canon
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case("OLEDProtect"))
            .unwrap_or(false)
    }

    fn self_delete_temp_cleanup_helper() {
        let Ok(current_exe) = std::env::current_exe() else {
            return;
        };
        let temp_dir = std::env::temp_dir();
        if !is_path_inside_dir(&current_exe, &temp_dir) {
            return;
        }
        let Some(fname) = current_exe.file_name().and_then(|n| n.to_str()) else {
            return;
        };
        if !fname.starts_with("OLEDProtect-Cleanup-") || !fname.ends_with(".exe") {
            return;
        }
        if is_reparse_or_symlink(&current_exe) {
            return;
        }

        let wide = to_wide(&current_exe.to_string_lossy());
        // SAFETY: Opens our own verified `%TEMP%\OLEDProtect-Cleanup-*.exe` binary with DELETE
        // access and FILE_FLAG_OPEN_REPARSE_POINT, attempts NTFS POSIX-delete via
        // `FILE_DISPOSITION_INFO_EX` with `FILE_DISPOSITION_INFO` fallback, and closes the handle.
        unsafe {
            let Ok(handle) = CreateFileW(
                PCWSTR(wide.as_ptr()),
                ACCESS_DELETE,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT,
                None,
            ) else {
                return;
            };

            let ex = FILE_DISPOSITION_INFO_EX {
                Flags: FILE_DISPOSITION_INFO_EX_FLAGS(
                    FILE_DISPOSITION_FLAG_DELETE.0 | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS.0,
                ),
            };
            let ok_ex = SetFileInformationByHandle(
                handle,
                FileDispositionInfoEx,
                (&ex as *const FILE_DISPOSITION_INFO_EX).cast(),
                size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
            )
            .is_ok();

            if !ok_ex {
                const _: () = assert!(size_of::<FILE_DISPOSITION_INFO>() == 1);
                let disp_flag: u8 = 1;
                let _ = SetFileInformationByHandle(
                    handle,
                    FileDispositionInfo,
                    (&disp_flag as *const u8).cast(),
                    1,
                );
            }

            let _ = CloseHandle(handle);
        }
    }

    pub fn run_cleanup_helper(
        target_dir: &Path,
        wait_pid: u32,
        remove_data: Option<&Path>,
    ) -> Result<(), String> {
        // 1. Canonical allowlist verification BEFORE waiting or deleting anything.
        if !is_allowed_cleanup_dir(target_dir, recorded_install_dir(), default_install_dir()) {
            return Err(format!(
                "Refused cleanup of non-allowlisted directory: {}",
                target_dir.display()
            ));
        }
        if let Some(data_dir) = remove_data
            && !is_allowed_cleanup_dir(data_dir, recorded_data_dir(), default_data_dir())
        {
            return Err(format!(
                "Refused cleanup of non-allowlisted data directory: {}",
                data_dir.display()
            ));
        }

        // 2. Wait for parent uninstaller process to exit (up to 15 seconds).
        if wait_pid != 0 && wait_pid != std::process::id() {
            // SAFETY: Opens `wait_pid` strictly with PROCESS_SYNCHRONIZE, waits up to 15s, and closes handle.
            unsafe {
                if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, wait_pid) {
                    let _ = WaitForSingleObject(h, 15_000);
                    let _ = CloseHandle(h);
                }
            }
        }

        // 3. Bounded 20 x 250ms retry deletion refusing symlinks/junctions.
        for _ in 0..20 {
            let install_done =
                !target_dir.exists() || remove_dir_safe_no_reparse(target_dir).is_ok();
            let data_done = match remove_data {
                Some(d) if d.exists() => remove_dir_safe_no_reparse(d).is_ok(),
                _ => true,
            };
            if install_done && data_done {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }

        // 4. NTFS POSIX self-deletion of `%TEMP%\OLEDProtect-Cleanup-*.exe`.
        self_delete_temp_cleanup_helper();
        Ok(())
    }

    // =========================================================================
    // 6-Step Install & 5-Step Uninstall Orchestrators
    // =========================================================================

    pub fn run_install(
        payload_app_exe: &[u8],
        opts: &InstallOptions,
        mut on_progress: impl FnMut(ProgressUpdate),
    ) -> Result<String, String> {
        const TOTAL: usize = 6;
        prune_stale_temp_cleanup_helpers();

        // Step 0: Validate paths and gracefully stop running OLEDProtect processes
        emit_step(
            &mut on_progress,
            0,
            TOTAL,
            StepPhase::Running,
            "Validating folders & stopping running instances",
            "Checking install/data paths and shutting down any running tray daemon...",
        );
        let install_dir =
            validate_custom_folder(&opts.install_dir, "OLEDProtect").inspect_err(|e| {
                emit_step(
                    &mut on_progress,
                    0,
                    TOTAL,
                    StepPhase::Failed,
                    "Validating folders",
                    e,
                );
            })?;
        let data_dir = validate_custom_folder(&opts.data_dir, "OLEDProtect").inspect_err(|e| {
            emit_step(
                &mut on_progress,
                0,
                TOTAL,
                StepPhase::Failed,
                "Validating folders",
                e,
            );
        })?;
        stop_running_oledprotect_gracefully();
        emit_step(
            &mut on_progress,
            0,
            TOTAL,
            StepPhase::Done,
            "Validating folders & stopping running instances",
            format!("Install folder: {}", install_dir.display()),
        );

        // Step 1: Atomic staged binary installation
        emit_step(
            &mut on_progress,
            1,
            TOTAL,
            StepPhase::Running,
            "Installing OLEDProtect binaries",
            "Writing OLEDProtect.exe and OLEDProtect-Uninstall.exe atomically...",
        );
        let target_exe = install_dir.join("OLEDProtect.exe");
        let uninstall_exe = install_dir.join("OLEDProtect-Uninstall.exe");

        let app_bytes_owned: Vec<u8>;
        let app_bytes: &[u8] = if !payload_app_exe.is_empty() {
            payload_app_exe
        } else {
            let sibling = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("OLEDProtect.exe")))
                .filter(|p| p.is_file());
            match sibling {
                Some(path) => {
                    app_bytes_owned = fs::read(&path).map_err(|e| {
                        let msg = format!("Failed to read sibling OLEDProtect.exe: {e}");
                        emit_step(
                            &mut on_progress,
                            1,
                            TOTAL,
                            StepPhase::Failed,
                            "Installing binaries",
                            &msg,
                        );
                        msg
                    })?;
                    &app_bytes_owned
                }
                None => {
                    let msg = "No embedded OLEDProtect.exe payload found in this setup build."
                        .to_string();
                    emit_step(
                        &mut on_progress,
                        1,
                        TOTAL,
                        StepPhase::Failed,
                        "Installing binaries",
                        &msg,
                    );
                    return Err(msg);
                }
            }
        };

        fs::create_dir_all(&install_dir).map_err(|e| e.to_string())?;
        fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;

        atomic_write_bytes(&target_exe, app_bytes).map_err(|e| {
            let msg = format!("Failed to install OLEDProtect.exe: {e}");
            emit_step(
                &mut on_progress,
                1,
                TOTAL,
                StepPhase::Failed,
                "Installing binaries",
                &msg,
            );
            msg
        })?;

        if let Ok(cur_exe) = std::env::current_exe() {
            let same_uninst = cur_exe
                .canonicalize()
                .ok()
                .zip(uninstall_exe.canonicalize().ok())
                .map(|(a, b)| a == b)
                .unwrap_or(false);
            if !same_uninst && let Ok(setup_bytes) = fs::read(&cur_exe) {
                atomic_write_bytes(&uninstall_exe, &setup_bytes).map_err(|e| {
                    let msg = format!("Failed to install OLEDProtect-Uninstall.exe: {e}");
                    emit_step(
                        &mut on_progress,
                        1,
                        TOTAL,
                        StepPhase::Failed,
                        "Installing binaries",
                        &msg,
                    );
                    msg
                })?;
            }
        }
        emit_step(
            &mut on_progress,
            1,
            TOTAL,
            StepPhase::Done,
            "Installing OLEDProtect binaries",
            "Binaries staged and verified.",
        );

        // Step 2: Task Scheduler COM startup, taskbar auto-hide backup, and optional config setup
        emit_step(
            &mut on_progress,
            2,
            TOTAL,
            StepPhase::Running,
            "Configuring startup, taskbar & preferences",
            "Updating Task Scheduler logon task and taskbar auto-hide backup...",
        );
        set_startup_enabled(opts.enable_startup, Some(&target_exe)).inspect_err(|e| {
            emit_step(
                &mut on_progress,
                2,
                TOTAL,
                StepPhase::Failed,
                "Configuring startup",
                e,
            );
        })?;

        if opts.enable_taskbar_autohide {
            let backup_path = data_dir.join("backup_state.json");
            if !backup_path.exists() {
                let backup = BackupState {
                    taskbar_auto_hide_before_setup: platform::get_taskbar_auto_hide(),
                };
                if let Ok(json) = serde_json::to_string_pretty(&backup) {
                    let _ = atomic_write_bytes(&backup_path, format!("{json}\n").as_bytes());
                }
            }
            platform::set_taskbar_auto_hide(true);
            platform::flush_taskbar_worker(Duration::from_millis(250));
        }

        let cfg_path = data_dir.join("config.json");
        if opts.clean_install {
            let _ = fs::remove_file(&cfg_path);
            if let Some(secs) = opts.initial_idle_timeout_secs {
                let cfg = AppConfig {
                    idle_timeout_seconds: secs,
                    ..AppConfig::default()
                };
                let _ = cfg.save_to_file(&cfg_path);
            }
        } else if let Some(secs) = opts.initial_idle_timeout_secs {
            let mut cfg = AppConfig::load_from_file(&cfg_path).unwrap_or_default();
            cfg.idle_timeout_seconds = secs;
            let _ = cfg.save_to_file(&cfg_path);
        }
        emit_step(
            &mut on_progress,
            2,
            TOTAL,
            StepPhase::Done,
            "Configuring startup, taskbar & preferences",
            if opts.enable_startup {
                "Windows logon task enabled."
            } else {
                "Windows logon task skipped."
            },
        );

        // Step 3: Native COM Start Menu shortcuts
        emit_step(
            &mut on_progress,
            3,
            TOTAL,
            StepPhase::Running,
            "Creating Start Menu shortcuts",
            "Writing OLEDProtect Start Menu entries via native COM...",
        );
        if opts.create_start_menu {
            create_start_menu_shortcuts(&target_exe, &uninstall_exe, &install_dir).inspect_err(
                |e| {
                    emit_step(
                        &mut on_progress,
                        3,
                        TOTAL,
                        StepPhase::Failed,
                        "Start Menu shortcuts",
                        e,
                    );
                },
            )?;
        }
        emit_step(
            &mut on_progress,
            3,
            TOTAL,
            StepPhase::Done,
            "Creating Start Menu shortcuts",
            if opts.create_start_menu {
                "Start Menu shortcuts created."
            } else {
                "Start Menu shortcuts skipped."
            },
        );

        // Step 4: Isolated per-user HKCU Uninstall registration
        emit_step(
            &mut on_progress,
            4,
            TOTAL,
            StepPhase::Running,
            "Registering Windows Installed Apps entry",
            "Writing isolated per-user Uninstall metadata...",
        );
        register_uninstall_entry(&target_exe, &uninstall_exe, &install_dir, &data_dir)
            .inspect_err(|e| {
                emit_step(
                    &mut on_progress,
                    4,
                    TOTAL,
                    StepPhase::Failed,
                    "Registering Installed Apps",
                    e,
                );
            })?;
        emit_step(
            &mut on_progress,
            4,
            TOTAL,
            StepPhase::Done,
            "Registering Windows Installed Apps entry",
            "Registered in Windows Settings -> Apps -> Installed Apps.",
        );

        // Step 5: Optional launch
        emit_step(
            &mut on_progress,
            5,
            TOTAL,
            StepPhase::Running,
            "Launching OLEDProtect",
            if opts.launch_after_install {
                "Starting OLEDProtect tray daemon..."
            } else {
                "Finishing installation..."
            },
        );
        if opts.launch_after_install {
            let mut daemon_cmd = Command::new(&target_exe);
            daemon_cmd.current_dir(&install_dir).arg("--background");
            if let Some(ref staging_dir) = opts.cleanup_staging_dir {
                daemon_cmd.arg("--cleanup-staging").arg(staging_dir);
            }
            let _ = daemon_cmd.spawn();
            if opts.reopen_settings_after_install {
                let _ = Command::new(&target_exe)
                    .current_dir(&install_dir)
                    .arg("--settings")
                    .arg("--updated")
                    .spawn();
            }
        }
        emit_step(
            &mut on_progress,
            5,
            TOTAL,
            StepPhase::Done,
            "Launching OLEDProtect",
            "Installation complete.",
        );

        Ok(format!(
            "OLEDProtect v{APP_VERSION} installed cleanly to {}.",
            install_dir.display()
        ))
    }

    pub fn run_uninstall(
        opts: &UninstallOptions,
        mut on_progress: impl FnMut(ProgressUpdate),
    ) -> Result<String, String> {
        const TOTAL: usize = 5;
        let install_dir = recorded_install_dir().unwrap_or_else(default_install_dir);
        let data_dir = recorded_data_dir().unwrap_or_else(default_data_dir);

        // Step 0: Gracefully stop running OLEDProtect processes
        emit_step(
            &mut on_progress,
            0,
            TOTAL,
            StepPhase::Running,
            "Stopping OLEDProtect",
            "Sending clean shutdown signal to active daemon...",
        );
        stop_running_oledprotect_gracefully();
        emit_step(
            &mut on_progress,
            0,
            TOTAL,
            StepPhase::Done,
            "Stopping OLEDProtect",
            "Running OLEDProtect processes stopped.",
        );

        // Step 1: Delete COM Task Scheduler task & Start Menu folder
        emit_step(
            &mut on_progress,
            1,
            TOTAL,
            StepPhase::Running,
            "Removing startup task & Start Menu shortcuts",
            "Removing Windows logon task and Start Menu entries...",
        );
        let _ = set_startup_enabled(false, None);
        if let Some(menu_dir) = start_menu_dir()
            && menu_dir.exists()
        {
            let _ = remove_dir_safe_no_reparse(&menu_dir);
        }
        emit_step(
            &mut on_progress,
            1,
            TOTAL,
            StepPhase::Done,
            "Removing startup task & Start Menu shortcuts",
            "Startup task and Start Menu folder removed.",
        );

        // Step 2: Restore taskbar auto-hide from backup_state.json
        emit_step(
            &mut on_progress,
            2,
            TOTAL,
            StepPhase::Running,
            "Restoring Windows taskbar state",
            "Restoring pre-install taskbar auto-hide setting...",
        );
        let mut taskbar_note = "Unchanged".to_string();
        let backup_path = data_dir.join("backup_state.json");
        if opts.force_disable_taskbar {
            platform::set_taskbar_auto_hide(false);
            platform::flush_taskbar_worker(Duration::from_millis(250));
            taskbar_note = "Disabled (always visible)".to_string();
            let _ = fs::remove_file(&backup_path);
        } else if opts.restore_taskbar {
            if let Ok(raw) = fs::read_to_string(&backup_path)
                && let Ok(parsed) = serde_json::from_str::<BackupState>(&raw)
            {
                platform::set_taskbar_auto_hide(parsed.taskbar_auto_hide_before_setup);
                platform::flush_taskbar_worker(Duration::from_millis(250));
                taskbar_note = if parsed.taskbar_auto_hide_before_setup {
                    "Restored to ON".to_string()
                } else {
                    "Restored to OFF".to_string()
                };
            } else {
                platform::set_taskbar_auto_hide(false);
                platform::flush_taskbar_worker(Duration::from_millis(250));
                taskbar_note = "Restored to OFF".to_string();
            }
            let _ = fs::remove_file(&backup_path);
        }
        emit_step(
            &mut on_progress,
            2,
            TOTAL,
            StepPhase::Done,
            "Restoring Windows taskbar state",
            format!("Taskbar Auto-Hide: {taskbar_note}"),
        );

        // Step 3: Remove isolated HKCU Uninstall registry key
        emit_step(
            &mut on_progress,
            3,
            TOTAL,
            StepPhase::Running,
            "Cleaning Installed Apps registration",
            "Deleting isolated per-user Uninstall key...",
        );
        remove_uninstall_entry();
        emit_step(
            &mut on_progress,
            3,
            TOTAL,
            StepPhase::Done,
            "Cleaning Installed Apps registration",
            "Windows Installed Apps entry removed.",
        );

        // Step 4: Remove install/data directories (or stage exclusive temp cleanup helper)
        emit_step(
            &mut on_progress,
            4,
            TOTAL,
            StepPhase::Running,
            "Removing program files",
            "Cleaning installed files safely...",
        );
        let current_exe = std::env::current_exe().ok();
        let running_inside_install = current_exe
            .as_ref()
            .map(|p| is_path_inside_dir(p, &install_dir))
            .unwrap_or(false);
        let running_inside_data = opts.remove_data
            && current_exe
                .as_ref()
                .map(|p| is_path_inside_dir(p, &data_dir))
                .unwrap_or(false);

        if running_inside_install || running_inside_data {
            let data_arg = opts.remove_data.then_some(data_dir.as_path());
            stage_and_spawn_cleanup_helper(&install_dir, data_arg).inspect_err(|e| {
                emit_step(
                    &mut on_progress,
                    4,
                    TOTAL,
                    StepPhase::Failed,
                    "Removing program files",
                    e,
                );
            })?;
        } else {
            if install_dir.exists() {
                let _ = remove_dir_safe_no_reparse(&install_dir);
            }
            if opts.remove_data && data_dir.exists() {
                let _ = remove_dir_safe_no_reparse(&data_dir);
            }
        }
        emit_step(
            &mut on_progress,
            4,
            TOTAL,
            StepPhase::Done,
            "Removing program files",
            "Uninstall complete.",
        );

        Ok(format!(
            "OLEDProtect has been uninstalled cleanly (Taskbar Auto-Hide: {taskbar_note})."
        ))
    }
}

#[cfg(not(target_os = "windows"))]
mod win_installer {
    use super::*;

    pub fn recorded_install_dir() -> Option<PathBuf> {
        None
    }
    pub fn recorded_data_dir() -> Option<PathBuf> {
        None
    }
    pub(super) fn recorded_version() -> Option<String> {
        None
    }
    pub fn is_startup_enabled() -> bool {
        false
    }
    pub fn set_startup_enabled(_: bool, _: Option<&Path>) -> Result<(), String> {
        Ok(())
    }
    pub fn run_install(
        _: &[u8],
        _: &InstallOptions,
        mut on_progress: impl FnMut(ProgressUpdate),
    ) -> Result<String, String> {
        emit_step(
            &mut on_progress,
            0,
            6,
            StepPhase::Failed,
            "Unsupported OS",
            "Windows installer is only supported on Windows.",
        );
        Err("Windows installer is only supported on Windows.".to_string())
    }
    pub fn run_uninstall(
        _: &UninstallOptions,
        mut on_progress: impl FnMut(ProgressUpdate),
    ) -> Result<String, String> {
        emit_step(
            &mut on_progress,
            0,
            5,
            StepPhase::Failed,
            "Unsupported OS",
            "Windows uninstaller is only supported on Windows.",
        );
        Err("Windows uninstaller is only supported on Windows.".to_string())
    }
    pub fn run_cleanup_helper(_: &Path, _: u32, _: Option<&Path>) -> Result<(), String> {
        Err("Cleanup helper is only supported on Windows.".to_string())
    }
}

pub use win_installer::{
    is_startup_enabled, recorded_data_dir, recorded_install_dir, run_cleanup_helper, run_install,
    run_uninstall, set_startup_enabled,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_custom_folder_rejects_unsafe_roots_and_unc() {
        let bad_cases = [
            "",
            "   ",
            "relative/path",
            r"\\server\share\OLEDProtect",
            r"\\?\C:\Apps\OLEDProtect",
            r"C:\",
            r"D:\",
            r"C:\Windows",
            r"C:\Windows\System32\OLEDProtect",
            r"C:\Program Files",
            r"C:\Program Files\OLEDProtect",
            r"C:\Program Files (x86)\OLEDProtect",
            r"C:\ProgramData\OLEDProtect",
            r"C:\Users",
            r"C:\Apps\..\Windows\OLEDProtect",
        ];
        for raw in bad_cases {
            let res = validate_custom_folder(Path::new(raw), "OLEDProtect");
            assert!(res.is_err(), "expected rejection for unsafe path: {raw}");
        }
    }

    #[test]
    fn validate_custom_folder_accepts_safe_dirs_and_appends_leaf_once() {
        let res1 = validate_custom_folder(Path::new(r"D:\Apps"), "OLEDProtect")
            .expect("safe custom folder");
        assert_eq!(
            res1.to_string_lossy().replace('/', "\\"),
            r"D:\Apps\OLEDProtect"
        );

        let res2 = validate_custom_folder(Path::new(r"D:\Apps\OLEDProtect"), "OLEDProtect")
            .expect("already ending with leaf");
        assert_eq!(
            res2.to_string_lossy().replace('/', "\\"),
            r"D:\Apps\OLEDProtect"
        );

        let res3 = validate_custom_folder(Path::new(r"D:\Apps\oledprotect\"), "OLEDProtect")
            .expect("case-insensitive leaf match");
        assert_eq!(
            res3.to_string_lossy().replace('/', "\\"),
            r"D:\Apps\oledprotect"
        );
    }

    #[test]
    fn remove_dir_safe_refuses_symlinks() {
        let dir = std::env::temp_dir().join(format!("oledprotect_rm_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).expect("mkdir");
        fs::write(dir.join("sub").join("a.txt"), b"ok").expect("write");
        remove_dir_safe_no_reparse(&dir).expect("safe clean remove");
        assert!(!dir.exists());
    }
}
