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
    if let Ok(json) = serde_json::to_string(state)
        && fs::write(&tmp, json).is_ok()
        && fs::rename(&tmp, &path).is_err()
    {
        let _ = fs::remove_file(&path);
        let _ = fs::rename(&tmp, &path);
    }
}

pub fn read_runtime_state(app_dir: &Path) -> Option<RuntimeState> {
    let path = runtime_state_path(app_dir);
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Returns `true` if the daemon reported state recently relative to the configured poll interval
/// (`max(15s, poll_interval * 2 + 5s)`), preventing false disconnect flickers when polling > 15s.
pub fn is_daemon_state_fresh_for(state: &RuntimeState, poll_interval_secs: u64) -> bool {
    if state.daemon_pid == 0 || state.updated_unix_ms == 0 {
        return false;
    }
    let window_ms = poll_interval_secs
        .saturating_mul(2)
        .saturating_add(5)
        .max(15)
        .saturating_mul(1_000);
    now_unix_ms().saturating_sub(state.updated_unix_ms) <= window_ms
}

/// Returns `true` if the daemon reported state within the default 15-second window.
#[allow(dead_code)]
pub fn is_daemon_state_fresh(state: &RuntimeState) -> bool {
    is_daemon_state_fresh_for(state, 5)
}

#[cfg(target_os = "windows")]
pub fn send_daemon_command(cmd: u32, wparam: usize) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW, PostMessageW};
    use windows::core::PCWSTR;

    let wide: Vec<u16> = OsStr::new(TRAY_WND_CLASS)
        .encode_wide()
        .chain(Some(0))
        .collect();
    // SAFETY: `wide` is a valid null-terminated UTF-16 class name; PostMessageW takes scalar args only.
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR(wide.as_ptr()), PCWSTR::null())
            && !hwnd.0.is_null()
        {
            return PostMessageW(Some(hwnd), cmd, WPARAM(wparam), LPARAM(0)).is_ok();
        }
        // Fallback: search message-only windows in case an older instance is running.
        let hwnd_msg = HWND((-3isize) as *mut core::ffi::c_void);
        if let Ok(hwnd) = FindWindowExW(
            Some(hwnd_msg),
            None,
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
        ) && !hwnd.0.is_null()
        {
            return PostMessageW(Some(hwnd), cmd, WPARAM(wparam), LPARAM(0)).is_ok();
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

        // 45s old is stale for default 5s poll (15s window), but fresh for 30s poll (65s window).
        let mut mid = parsed.clone();
        mid.updated_unix_ms = now.saturating_sub(45_000);
        assert!(!is_daemon_state_fresh(&mid));
        assert!(is_daemon_state_fresh_for(&mid, 30));

        let mut stale = parsed;
        stale.updated_unix_ms = now.saturating_sub(90_000);
        assert!(!is_daemon_state_fresh_for(&stale, 30));
    }

    #[test]
    fn write_and_read_runtime_state_on_disk_is_atomic() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "stillguard_ipc_test_{}_{}",
            std::process::id(),
            now_unix_ms()
        ));
        fs::create_dir_all(&tmp_dir).expect("create test temp dir");
        let st = RuntimeState {
            daemon_pid: 777,
            is_manual_paused: false,
            status_text: "Protecting".to_string(),
            updated_unix_ms: now_unix_ms(),
            ..RuntimeState::default()
        };
        write_runtime_state(&tmp_dir, &st);
        assert!(!tmp_dir.join("runtime_state.json.tmp").exists());
        let loaded = read_runtime_state(&tmp_dir).expect("read runtime_state.json");
        assert_eq!(loaded, st);
        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
