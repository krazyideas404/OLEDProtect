// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Native Windows API integration for StillGuard (Idle time, XInput, DirectInput,
// Core Audio WASAPI, ConsentStore webcam/mic, Taskbar Auto-Hide, Window sweeping).

use crate::config::name_in_list;
use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ActiveAudioSessionInfo {
    pub process_id: u32,
    pub process_name: String,
    pub peak_level: f32,
    pub is_system_sounds: bool,
}

#[derive(Debug, Clone)]
pub struct WindowItemInfo {
    pub handle: isize,
    pub process_id: u32,
    pub process_name: String,
    pub class_name: String,
    pub title: String,
    pub has_minimize_box: bool,
}

#[derive(Debug, Clone)]
pub struct ForegroundInfo {
    pub handle: isize,
    pub process_id: u32,
    pub process_name: String,
    pub class_name: String,
    pub title: String,
    pub is_fullscreen: bool,
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use std::ffi::OsStr;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::process::Command;
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
        IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
    };
    use windows::Win32::Media::Multimedia::{JOYINFOEX, joyGetNumDevs, joyGetPosEx};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Power::{CallNtPowerInformation, SystemExecutionState};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_VALUE_TYPE, RegCloseKey,
        RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::Input::XboxController::{XINPUT_GAMEPAD, XINPUT_STATE, XInputGetState};
    use windows::Win32::UI::Shell::{
        ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
        SHQueryUserNotificationState,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowW, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW,
        GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, MB_ICONERROR, MB_ICONINFORMATION,
        MB_OK, MessageBoxW, PostMessageW, SW_MINIMIZE, ShowWindowAsync, WM_COMMAND,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_MINIMIZEBOX,
    };
    use windows::core::{BOOL, Interface, PCWSTR, PWSTR};

    const JOY_RETURNALL: u32 = 0x0000_00FF;

    const STUCK_RECTS_SUBKEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3";

    const SHELL_CLASSES: &[&str] = &[
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "NotifyIconOverflowWindow",
        "TopLevelWindowForOverflowXamlIsland",
        "Windows.UI.Core.CoreWindow",
        "Xaml_WindowedPopupClass",
        "Shell_InputSwitchTopLevelWindow",
        "EdgeUiInputTopWndClass",
        "DV2ControlHost",
    ];

    pub fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn from_wide_slice(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    pub fn attach_parent_console() {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }

    pub fn get_input_idle_seconds() -> f64 {
        unsafe {
            let mut lii = LASTINPUTINFO {
                cbSize: size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            if !GetLastInputInfo(&mut lii).as_bool() {
                return 0.0;
            }
            let now = GetTickCount();
            let elapsed_ms = now.wrapping_sub(lii.dwTime);
            f64::from(elapsed_ms) / 1000.0
        }
    }

    pub struct ControllerTracker {
        last_xinput: [XINPUT_GAMEPAD; 4],
        xinput_init: [bool; 4],
        last_joy: [JOYINFOEX; 16],
        joy_init: [bool; 16],
    }

    impl ControllerTracker {
        pub fn new() -> Self {
            Self {
                last_xinput: [XINPUT_GAMEPAD::default(); 4],
                xinput_init: [false; 4],
                last_joy: [JOYINFOEX::default(); 16],
                joy_init: [false; 16],
            }
        }

        pub fn has_any_activity(&mut self, check_xinput: bool, check_direct_input: bool) -> bool {
            let a = check_xinput && self.has_xinput_activity();
            let b = check_direct_input && self.has_direct_input_activity();
            a || b
        }

        fn has_xinput_activity(&mut self) -> bool {
            const STICK_DELTA: i32 = 2500;
            const TRIGGER_DELTA: i32 = 20;
            let mut active = false;
            for i in 0..4u32 {
                let mut state = XINPUT_STATE::default();
                let res = unsafe { XInputGetState(i, &mut state) };
                let idx = i as usize;
                if res == 0 {
                    let cur = state.Gamepad;
                    if self.xinput_init[idx] {
                        let prev = self.last_xinput[idx];
                        let changed = cur.wButtons != prev.wButtons
                            || (i32::from(cur.bLeftTrigger) - i32::from(prev.bLeftTrigger)).abs()
                                > TRIGGER_DELTA
                            || (i32::from(cur.bRightTrigger) - i32::from(prev.bRightTrigger)).abs()
                                > TRIGGER_DELTA
                            || (i32::from(cur.sThumbLX) - i32::from(prev.sThumbLX)).abs()
                                > STICK_DELTA
                            || (i32::from(cur.sThumbLY) - i32::from(prev.sThumbLY)).abs()
                                > STICK_DELTA
                            || (i32::from(cur.sThumbRX) - i32::from(prev.sThumbRX)).abs()
                                > STICK_DELTA
                            || (i32::from(cur.sThumbRY) - i32::from(prev.sThumbRY)).abs()
                                > STICK_DELTA;
                        if changed {
                            active = true;
                            self.last_xinput[idx] = cur;
                        }
                    } else {
                        self.last_xinput[idx] = cur;
                        self.xinput_init[idx] = true;
                    }
                } else {
                    self.xinput_init[idx] = false;
                }
            }
            active
        }

        fn has_direct_input_activity(&mut self) -> bool {
            const AXIS_DELTA: i64 = 2048;
            let mut active = false;
            let max_devs = unsafe { joyGetNumDevs() }.min(16);
            let struct_size = size_of::<JOYINFOEX>() as u32;
            for i in 0..max_devs {
                let mut cur = JOYINFOEX {
                    dwSize: struct_size,
                    dwFlags: JOY_RETURNALL,
                    ..Default::default()
                };
                let res = unsafe { joyGetPosEx(i, &mut cur) };
                let idx = i as usize;
                if res == 0 {
                    if self.joy_init[idx] {
                        let prev = self.last_joy[idx];
                        let changed = cur.dwButtons != prev.dwButtons
                            || cur.dwPOV != prev.dwPOV
                            || (i64::from(cur.dwXpos) - i64::from(prev.dwXpos)).abs() > AXIS_DELTA
                            || (i64::from(cur.dwYpos) - i64::from(prev.dwYpos)).abs() > AXIS_DELTA
                            || (i64::from(cur.dwZpos) - i64::from(prev.dwZpos)).abs() > AXIS_DELTA
                            || (i64::from(cur.dwRpos) - i64::from(prev.dwRpos)).abs() > AXIS_DELTA
                            || (i64::from(cur.dwUpos) - i64::from(prev.dwUpos)).abs() > AXIS_DELTA
                            || (i64::from(cur.dwVpos) - i64::from(prev.dwVpos)).abs() > AXIS_DELTA;
                        if changed {
                            active = true;
                            self.last_joy[idx] = cur;
                        }
                    } else {
                        self.last_joy[idx] = cur;
                        self.joy_init[idx] = true;
                    }
                } else {
                    self.joy_init[idx] = false;
                }
            }
            active
        }
    }

    pub fn get_user_notification_state() -> i32 {
        unsafe { SHQueryUserNotificationState().map(|s| s.0).unwrap_or(0) }
    }

    pub fn get_system_execution_state() -> u32 {
        let mut state: u32 = 0;
        let status = unsafe {
            CallNtPowerInformation(
                SystemExecutionState,
                None,
                0,
                Some((&mut state as *mut u32).cast()),
                size_of::<u32>() as u32,
            )
        };
        if status.0 == 0 { state } else { 0 }
    }

    pub fn get_taskbar_auto_hide() -> bool {
        if let Some(bytes) = read_reg_binary(HKEY_CURRENT_USER, STUCK_RECTS_SUBKEY, "Settings") {
            if bytes.len() > 8 {
                return (bytes[8] & 0x01) != 0;
            }
        }
        unsafe {
            let class = to_wide("Shell_TrayWnd");
            if let Ok(hwnd) = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) {
                if !hwnd.0.is_null() {
                    let mut abd = APPBARDATA {
                        cbSize: size_of::<APPBARDATA>() as u32,
                        hWnd: hwnd,
                        ..Default::default()
                    };
                    let state = SHAppBarMessage(ABM_GETSTATE, &mut abd);
                    return (state & (ABS_AUTOHIDE as usize)) != 0;
                }
            }
        }
        false
    }

    pub fn set_taskbar_auto_hide(enable: bool) {
        unsafe {
            let class = to_wide("Shell_TrayWnd");
            if let Ok(hwnd) = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) {
                if !hwnd.0.is_null() {
                    let mut abd = APPBARDATA {
                        cbSize: size_of::<APPBARDATA>() as u32,
                        hWnd: hwnd,
                        lParam: LPARAM(if enable { ABS_AUTOHIDE as isize } else { 0 }),
                        ..Default::default()
                    };
                    let _ = SHAppBarMessage(ABM_SETSTATE, &mut abd);
                }
            }
        }

        if let Some(mut data) = read_reg_binary(HKEY_CURRENT_USER, STUCK_RECTS_SUBKEY, "Settings") {
            if data.len() > 8 {
                let desired = if enable {
                    data[8] | 0x01
                } else {
                    data[8] & 0xFE
                };
                if data[8] != desired {
                    data[8] = desired;
                    let _ = write_reg_binary(HKEY_CURRENT_USER, STUCK_RECTS_SUBKEY, "Settings", &data);
                }
            }
        }
    }

    fn read_reg_binary(root: HKEY, subkey: &str, value_name: &str) -> Option<Vec<u8>> {
        unsafe {
            let sk = to_wide(subkey);
            let vn = to_wide(value_name);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sk.as_ptr()), Some(0), KEY_READ, &mut hkey).is_err() {
                return None;
            }
            let mut data_type = REG_VALUE_TYPE::default();
            let mut len: u32 = 0;
            let res = RegQueryValueExW(
                hkey,
                PCWSTR(vn.as_ptr()),
                None,
                Some(&mut data_type),
                None,
                Some(&mut len),
            );
            if res.is_err() || len == 0 {
                let _ = RegCloseKey(hkey);
                return None;
            }
            let mut buf = vec![0u8; len as usize];
            let res2 = RegQueryValueExW(
                hkey,
                PCWSTR(vn.as_ptr()),
                None,
                Some(&mut data_type),
                Some(buf.as_mut_ptr()),
                Some(&mut len),
            );
            let _ = RegCloseKey(hkey);
            if res2.is_ok() {
                buf.truncate(len as usize);
                Some(buf)
            } else {
                None
            }
        }
    }

    fn write_reg_binary(root: HKEY, subkey: &str, value_name: &str, data: &[u8]) -> bool {
        unsafe {
            let sk = to_wide(subkey);
            let vn = to_wide(value_name);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sk.as_ptr()), Some(0), KEY_SET_VALUE, &mut hkey).is_err()
            {
                return false;
            }
            let ok = RegSetValueExW(hkey, PCWSTR(vn.as_ptr()), Some(0), REG_BINARY, Some(data))
                .is_ok();
            let _ = RegCloseKey(hkey);
            ok
        }
    }

    fn read_reg_u64(hkey: HKEY, value_name: &str) -> Option<u64> {
        unsafe {
            let vn = to_wide(value_name);
            let mut val: u64 = 0;
            let mut len = size_of::<u64>() as u32;
            let mut ty = REG_VALUE_TYPE::default();
            let ok = RegQueryValueExW(
                hkey,
                PCWSTR(vn.as_ptr()),
                None,
                Some(&mut ty),
                Some((&mut val as *mut u64).cast()),
                Some(&mut len),
            )
            .is_ok();
            if ok { Some(val) } else { None }
        }
    }

    fn enum_subkeys(hkey: HKEY) -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let mut idx = 0u32;
            loop {
                let mut name_buf = [0u16; 512];
                let mut name_len = name_buf.len() as u32;
                let res = RegEnumKeyExW(
                    hkey,
                    idx,
                    Some(PWSTR(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    None,
                    None,
                    None,
                );
                if res.is_err() {
                    break;
                }
                out.push(String::from_utf16_lossy(&name_buf[..name_len as usize]));
                idx += 1;
            }
        }
        out
    }

    pub fn get_process_name_safe(pid: u32) -> String {
        if pid == 0 {
            return "System".to_string();
        }
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut buf = [0u16; 1024];
                let mut len = buf.len() as u32;
                let ok = QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok();
                let _ = CloseHandle(handle);
                if ok && len > 0 {
                    let full = String::from_utf16_lossy(&buf[..len as usize]);
                    if let Some(stem) = Path::new(&full).file_stem().and_then(|s| s.to_str()) {
                        return stem.to_string();
                    }
                }
            }
        }
        format!("pid:{pid}")
    }

    pub fn get_running_process_names() -> HashSet<String> {
        let mut set = HashSet::new();
        unsafe {
            if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                let mut entry: PROCESSENTRY32W = zeroed();
                entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
                if Process32FirstW(snap, &mut entry).is_ok() {
                    loop {
                        let raw = from_wide_slice(&entry.szExeFile);
                        let clean = crate::config::clean_process_name(&raw);
                        if !clean.is_empty() {
                            set.insert(clean.to_lowercase());
                        }
                        if Process32NextW(snap, &mut entry).is_err() {
                            break;
                        }
                    }
                }
                let _ = CloseHandle(snap);
            }
        }
        set
    }

    pub fn get_active_audio_sessions() -> Vec<ActiveAudioSessionInfo> {
        let mut results = Vec::new();
        unsafe {
            let com_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let should_uninit = com_hr.is_ok();

            if let Ok(enumerator) =
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            {
                if let Ok(devices) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                    let count = devices.GetCount().unwrap_or(0);
                    for d in 0..count {
                        let Ok(device) = devices.Item(d) else {
                            continue;
                        };
                        let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                        else {
                            continue;
                        };
                        let Ok(session_enum) = mgr.GetSessionEnumerator() else {
                            continue;
                        };
                        let scount = session_enum.GetCount().unwrap_or(0);
                        for s in 0..scount {
                            let Ok(ctrl) = session_enum.GetSession(s) else {
                                continue;
                            };
                            if ctrl.GetState().ok() != Some(AudioSessionStateActive) {
                                continue;
                            }
                            let mut pid = 0u32;
                            let mut is_sys = false;
                            if let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() {
                                pid = ctrl2.GetProcessId().unwrap_or(0);
                                is_sys = ctrl2.IsSystemSoundsSession().0 == 0;
                            }
                            let peak = ctrl
                                .cast::<IAudioMeterInformation>()
                                .ok()
                                .and_then(|m| m.GetPeakValue().ok())
                                .unwrap_or(0.0);

                            results.push(ActiveAudioSessionInfo {
                                process_id: pid,
                                process_name: get_process_name_safe(pid),
                                peak_level: peak,
                                is_system_sounds: is_sys,
                            });
                        }
                    }
                }
            }

            if should_uninit {
                CoUninitialize();
            }
        }
        results
    }

    pub fn get_active_consent_store_apps(
        capability: &str,
        ignore_list: &[String],
        running_cache: &mut Option<HashSet<String>>,
    ) -> Vec<String> {
        let mut active = Vec::new();
        let subkey_path = format!(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{capability}"
        );
        unsafe {
            let sk = to_wide(&subkey_path);
            let mut base_key = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sk.as_ptr()),
                Some(0),
                KEY_READ,
                &mut base_key,
            )
            .is_err()
            {
                return active;
            }

            for name in enum_subkeys(base_key) {
                if name.eq_ignore_ascii_case("NonPackaged") {
                    let np_w = to_wide(&name);
                    let mut np_key = HKEY::default();
                    if RegOpenKeyExW(base_key, PCWSTR(np_w.as_ptr()), Some(0), KEY_READ, &mut np_key)
                        .is_ok()
                    {
                        for np_name in enum_subkeys(np_key) {
                            let app_w = to_wide(&np_name);
                            let mut app_key = HKEY::default();
                            if RegOpenKeyExW(
                                np_key,
                                PCWSTR(app_w.as_ptr()),
                                Some(0),
                                KEY_READ,
                                &mut app_key,
                            )
                            .is_ok()
                            {
                                let is_active = is_consent_key_active(app_key);
                                let _ = RegCloseKey(app_key);
                                if !is_active {
                                    continue;
                                }
                                let exe_raw = np_name.rsplit('#').next().unwrap_or(&np_name);
                                let exe = crate::config::clean_process_name(exe_raw);
                                if name_in_list(&exe, ignore_list) {
                                    continue;
                                }
                                if running_cache.is_none() {
                                    *running_cache = Some(get_running_process_names());
                                }
                                if let Some(ref set) = *running_cache {
                                    if set.contains(&exe.to_lowercase()) {
                                        active.push(exe);
                                    }
                                }
                            }
                        }
                        let _ = RegCloseKey(np_key);
                    }
                } else {
                    let app_w = to_wide(&name);
                    let mut app_key = HKEY::default();
                    if RegOpenKeyExW(
                        base_key,
                        PCWSTR(app_w.as_ptr()),
                        Some(0),
                        KEY_READ,
                        &mut app_key,
                    )
                    .is_ok()
                    {
                        let is_active = is_consent_key_active(app_key);
                        let _ = RegCloseKey(app_key);
                        if !is_active {
                            continue;
                        }
                        let lower_name = name.to_lowercase();
                        let ignored = ignore_list.iter().any(|ign| {
                            let ign = ign.trim();
                            !ign.is_empty() && lower_name.contains(&ign.to_lowercase())
                        });
                        if !ignored {
                            active.push(name);
                        }
                    }
                }
            }
            let _ = RegCloseKey(base_key);
        }
        active
    }

    fn is_consent_key_active(hkey: HKEY) -> bool {
        match (
            read_reg_u64(hkey, "LastUsedTimeStart"),
            read_reg_u64(hkey, "LastUsedTimeStop"),
        ) {
            (Some(start), Some(stop)) => start > 0 && stop == 0,
            _ => false,
        }
    }

    fn is_shell_class(cls: &str) -> bool {
        SHELL_CLASSES.iter().any(|c| c.eq_ignore_ascii_case(cls))
    }

    fn is_window_cloaked(hwnd: HWND) -> bool {
        let mut cloaked: i32 = 0;
        unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut i32).cast(),
                size_of::<i32>() as u32,
            )
            .is_ok()
                && cloaked != 0
        }
    }

    fn get_window_class(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetClassNameW(hwnd, &mut buf) };
        if n > 0 {
            String::from_utf16_lossy(&buf[..n as usize])
        } else {
            String::new()
        }
    }

    fn get_window_title(hwnd: HWND) -> String {
        let mut buf = [0u16; 512];
        let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
        if n > 0 {
            String::from_utf16_lossy(&buf[..n as usize])
        } else {
            String::new()
        }
    }

    pub fn get_foreground_window_info() -> Option<ForegroundInfo> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let cls = get_window_class(hwnd);
            let title = get_window_title(hwnd);
            let mut is_fullscreen = false;

            if !is_shell_class(&cls) && !IsIconic(hwnd).as_bool() && IsWindowVisible(hwnd).as_bool()
            {
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect).is_ok() {
                    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                    if !monitor.0.is_null() {
                        let mut mi = MONITORINFO {
                            cbSize: size_of::<MONITORINFO>() as u32,
                            ..Default::default()
                        };
                        if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                            const TOL: i32 = 2;
                            if rect.left <= mi.rcMonitor.left + TOL
                                && rect.top <= mi.rcMonitor.top + TOL
                                && rect.right >= mi.rcMonitor.right - TOL
                                && rect.bottom >= mi.rcMonitor.bottom - TOL
                            {
                                is_fullscreen = true;
                            }
                        }
                    }
                }
            }

            Some(ForegroundInfo {
                handle: hwnd.0 as isize,
                process_id: pid,
                process_name: get_process_name_safe(pid),
                class_name: cls,
                title,
                is_fullscreen,
            })
        }
    }

    pub fn get_visible_app_windows() -> Vec<WindowItemInfo> {
        let mut list: Vec<WindowItemInfo> = Vec::new();
        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let list = unsafe { &mut *(lparam.0 as *mut Vec<WindowItemInfo>) };
            unsafe {
                if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                    return BOOL(1);
                }
                if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
                    if !owner.0.is_null() {
                        return BOOL(1);
                    }
                }
                let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                if (ex_style & WS_EX_TOOLWINDOW.0) != 0 || (ex_style & WS_EX_NOACTIVATE.0) != 0 {
                    return BOOL(1);
                }
                if is_window_cloaked(hwnd) {
                    return BOOL(1);
                }
                let cls = get_window_class(hwnd);
                if is_shell_class(&cls) {
                    return BOOL(1);
                }
                let title = get_window_title(hwnd);
                if title.trim().is_empty() {
                    return BOOL(1);
                }
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect).is_err()
                    || (rect.right - rect.left) <= 1
                    || (rect.bottom - rect.top) <= 1
                {
                    return BOOL(1);
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                list.push(WindowItemInfo {
                    handle: hwnd.0 as isize,
                    process_id: pid,
                    process_name: get_process_name_safe(pid),
                    class_name: cls,
                    title,
                    has_minimize_box: (style & WS_MINIMIZEBOX.0) != 0,
                });
            }
            BOOL(1)
        }
        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM(&mut list as *mut _ as isize));
        }
        list
    }

    pub fn find_visible_window_title_matching(patterns: &[String]) -> Option<String> {
        if patterns.is_empty() {
            return None;
        }
        struct SearchState<'a> {
            patterns: &'a [String],
            matched: Option<String>,
        }
        unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let state = unsafe { &mut *(lparam.0 as *mut SearchState<'_>) };
            unsafe {
                if !IsWindowVisible(hwnd).as_bool()
                    || IsIconic(hwnd).as_bool()
                    || is_window_cloaked(hwnd)
                {
                    return BOOL(1);
                }
                let title = get_window_title(hwnd);
                if crate::config::title_matches_any(&title, state.patterns) {
                    state.matched = Some(title);
                    return BOOL(0);
                }
            }
            BOOL(1)
        }
        let mut state = SearchState {
            patterns,
            matched: None,
        };
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut state as *mut _ as isize));
        }
        state.matched
    }

    pub fn minimize_window(handle: isize) -> bool {
        unsafe { ShowWindowAsync(HWND(handle as *mut _), SW_MINIMIZE).as_bool() }
    }

    pub fn try_shell_minimize_all() -> bool {
        // Explorer Shell_TrayWnd WM_COMMAND 419 = native MinimizeAll (Win+M)
        unsafe {
            let class = to_wide("Shell_TrayWnd");
            if let Ok(hwnd) = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) {
                if !hwnd.0.is_null() {
                    return PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(419), LPARAM(0)).is_ok();
                }
            }
        }
        false
    }

    pub fn open_file_in_notepad(path: &Path) {
        let _ = Command::new("notepad.exe").arg(path).spawn();
    }

    pub fn open_folder_in_explorer(path: &Path) {
        let _ = Command::new("explorer.exe").arg(path).spawn();
    }

    pub fn show_message_box(title: &str, message: &str, is_error: bool) {
        unsafe {
            let t = to_wide(title);
            let m = to_wide(message);
            let flags = MB_OK | if is_error { MB_ICONERROR } else { MB_ICONINFORMATION };
            let _ = MessageBoxW(None, PCWSTR(m.as_ptr()), PCWSTR(t.as_ptr()), flags);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_impl {
    use super::*;

    pub struct ControllerTracker;
    impl ControllerTracker {
        pub fn new() -> Self {
            Self
        }
        pub fn has_any_activity(&mut self, _: bool, _: bool) -> bool {
            false
        }
    }

    pub fn attach_parent_console() {}
    pub fn get_input_idle_seconds() -> f64 {
        0.0
    }
    pub fn get_user_notification_state() -> i32 {
        0
    }
    pub fn get_system_execution_state() -> u32 {
        0
    }
    pub fn get_taskbar_auto_hide() -> bool {
        false
    }
    pub fn set_taskbar_auto_hide(_: bool) {}
    pub fn get_running_process_names() -> HashSet<String> {
        HashSet::new()
    }
    pub fn get_active_audio_sessions() -> Vec<ActiveAudioSessionInfo> {
        Vec::new()
    }
    pub fn get_active_consent_store_apps(
        _: &str,
        _: &[String],
        _: &mut Option<HashSet<String>>,
    ) -> Vec<String> {
        Vec::new()
    }
    pub fn get_foreground_window_info() -> Option<ForegroundInfo> {
        None
    }
    pub fn get_visible_app_windows() -> Vec<WindowItemInfo> {
        Vec::new()
    }
    pub fn find_visible_window_title_matching(_: &[String]) -> Option<String> {
        None
    }
    pub fn minimize_window(_: isize) -> bool {
        false
    }
    pub fn try_shell_minimize_all() -> bool {
        false
    }
    pub fn open_file_in_notepad(_: &Path) {}
    pub fn open_folder_in_explorer(_: &Path) {}
    pub fn show_message_box(_: &str, _: &str, _: bool) {}
}

pub use win_impl::*;
