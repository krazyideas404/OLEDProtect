// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Lightweight zero-VRAM IPC bridge between the Win32 background tray daemon and the GPUI Settings UI.
// Uses atomic runtime_state.json + Win32 PostMessageW (WM_APP + N) so tray.rs stays 0 MB GPU VRAM.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const TRAY_WND_CLASS: &str = "StillGuardTrayHostWnd";

pub const WM_SG_PAUSE_HOURS: u32 = 0x8001; // WM_APP + 1
pub const WM_SG_RESUME: u32 = 0x8002; // WM_APP + 2
pub const WM_SG_MINIMIZE_NOW: u32 = 0x8003; // WM_APP + 3
pub const WM_SG_RELOAD_CONFIG: u32 = 0x8004; // WM_APP + 4

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct RuntimeState {
    pub daemon_pid: u32,
    pub is_manual_paused: bool,
    pub paused_until_unix_secs: Option<u64>,
    pub status_text: String,
    pub idle_secs: f64,
    pub os_idle_secs: f64,
    pub filtered_phantom_count: u64,
    pub last_sweep_unix_secs: Option<u64>,
    pub last_sweep_count: usize,
    pub updated_unix_ms: u64,
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn runtime_state_path(app_dir: &Path) -> PathBuf {
    app_dir.join("runtime_state.json")
}

/// Atomically writes `runtime_state.json` via a temp file + rename so concurrent readers
/// never observe torn JSON.
pub fn write_runtime_state(app_dir: &Path, state: &RuntimeState) {
    let path = runtime_state_path(app_dir);
    let tmp = app_dir.join("runtime_state.json.tmp");
    if let Ok(json) = serde_json::to_string(state) {
        if fs::write(&tmp, json).is_ok() {
            if fs::rename(&tmp, &path).is_err() {
                let _ = fs::remove_file(&path);
                let _ = fs::rename(&tmp, &path);
            }
        }
    }
}

pub fn read_runtime_state(app_dir: &Path) -> Option<RuntimeState> {
    let path = runtime_state_path(app_dir);
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Returns `true` if the daemon reported state recently (within 15 seconds).
pub fn is_daemon_state_fresh(state: &RuntimeState) -> bool {
    if state.daemon_pid == 0 || state.updated_unix_ms == 0 {
        return false;
    }
    now_unix_ms().saturating_sub(state.updated_unix_ms) <= 15_000
}

#[cfg(target_os = "windows")]
pub fn send_daemon_command(cmd: u32, wparam: usize) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
    use windows::core::PCWSTR;

    let wide: Vec<u16> = OsStr::new(TRAY_WND_CLASS)
        .encode_wide()
        .chain(Some(0))
        .collect();
    // SAFETY: `wide` is a valid null-terminated UTF-16 class name; PostMessageW takes scalar args only.
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR(wide.as_ptr()), PCWSTR::null()) {
            if !hwnd.0.is_null() {
                return PostMessageW(Some(hwnd), cmd, WPARAM(wparam), LPARAM(0)).is_ok();
            }
        }
        // Fallback: search message-only windows in case an older instance is running.
        let hwnd_msg = HWND((-3isize) as *mut core::ffi::c_void);
        if let Ok(hwnd) = windows::Win32::UI::WindowsAndMessaging::FindWindowExW(
            Some(hwnd_msg),
            None,
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
        ) {
            if !hwnd.0.is_null() {
                return PostMessageW(Some(hwnd), cmd, WPARAM(wparam), LPARAM(0)).is_ok();
            }
        }
    }
    false
}

#[cfg(not(target_os = "windows"))]
pub fn send_daemon_command(_cmd: u32, _wparam: usize) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_state_roundtrips_and_freshness_works() {
        let now = now_unix_ms();
        let st = RuntimeState {
            daemon_pid: 4242,
            is_manual_paused: true,
            paused_until_unix_secs: Some(now_unix_secs() + 3600),
            status_text: "Paused (60m left)".to_string(),
            idle_secs: 12.5,
            os_idle_secs: 0.05,
            filtered_phantom_count: 88,
            last_sweep_unix_secs: None,
            last_sweep_count: 0,
            updated_unix_ms: now,
        };
        let json = serde_json::to_string(&st).expect("serialize runtime state");
        let parsed: RuntimeState = serde_json::from_str(&json).expect("deserialize runtime state");
        assert_eq!(st, parsed);
        assert!(is_daemon_state_fresh(&parsed));

        let mut stale = parsed;
        stale.updated_unix_ms = now.saturating_sub(60_000);
        assert!(!is_daemon_state_fresh(&stale));
    }
}
