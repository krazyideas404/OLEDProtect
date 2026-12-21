// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Native Windows API integration for StillGuard (Idle time, XInput, DirectInput,
// Core Audio WASAPI, ConsentStore webcam/mic, Taskbar Auto-Hide, Window sweeping).

use crate::config::name_in_list;
use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ActiveAudioSessionInfo {
    #[allow(dead_code)]
    pub process_id: u32,
    pub process_name: String,
    pub peak_level: f32,
    pub is_system_sounds: bool,
}

#[derive(Debug, Clone)]
pub struct WindowItemInfo {
    pub handle: isize,
    #[allow(dead_code)]
    pub process_id: u32,
    pub process_name: String,
    #[allow(dead_code)]
    pub class_name: String,
    pub title: String,
    #[allow(dead_code)]
    pub has_minimize_box: bool,
}

#[derive(Debug, Clone)]
pub struct ForegroundInfo {
    #[allow(dead_code)]
    pub handle: isize,
    #[allow(dead_code)]
    pub process_id: u32,
    pub process_name: String,
    #[allow(dead_code)]
    pub class_name: String,
    pub title: String,
    pub is_fullscreen: bool,
}

/// Stateful filter that separates genuine human mouse/keyboard activity from
/// phantom 0-pixel synthetic moves, 1-3 px optical mouse jitter, vendor HID spam,
/// and software-injected keep-awake keystrokes.
#[derive(Debug, Default)]
pub struct RawInputFilter {
    acc_dx: i32,
    acc_dy: i32,
    last_rel_ms: u64,
    last_abs: Option<(i32, i32)>,
}

impl RawInputFilter {
    pub const REL_THRESHOLD_PX: i32 = 4;
    pub const ABS_THRESHOLD_UNITS: i32 = 16;
    pub const ACCUM_WINDOW_MS: u64 = 600;

    /// Returns `true` if a raw mouse packet represents genuine human activity.
    pub fn accept_mouse(
        &mut self,
        now_ms: u64,
        button_flags: u16,
        is_absolute: bool,
        dx_or_x: i32,
        dy_or_y: i32,
    ) -> bool {
        if button_flags != 0 {
            self.acc_dx = 0;
            self.acc_dy = 0;
            self.last_rel_ms = now_ms;
            return true;
        }

        if is_absolute {
            let prev = self.last_abs;
            self.last_abs = Some((dx_or_x, dy_or_y));
            if let Some((px, py)) = prev {
                let dist = (dx_or_x - px).abs() + (dy_or_y - py).abs();
                return dist >= Self::ABS_THRESHOLD_UNITS;
            }
            return false;
        }

        // Relative movement: ignore 0-pixel phantom packets completely
        if dx_or_x == 0 && dy_or_y == 0 {
            return false;
        }

        if now_ms.saturating_sub(self.last_rel_ms) > Self::ACCUM_WINDOW_MS {
            self.acc_dx = 0;
            self.acc_dy = 0;
        }
        self.last_rel_ms = now_ms;
        self.acc_dx = self.acc_dx.saturating_add(dx_or_x);
        self.acc_dy = self.acc_dy.saturating_add(dy_or_y);

        if self.acc_dx.abs() + self.acc_dy.abs() >= Self::REL_THRESHOLD_PX {
            self.acc_dx = 0;
            self.acc_dy = 0;
            return true;
        }
        false
    }

    /// Returns `true` if a raw keyboard packet represents genuine human activity.
    pub fn accept_keyboard(vkey: u16, is_key_up: bool, is_injected: bool) -> bool {
        // Ignore key-release events so spurious/stuck break packets never reset idle
        if is_key_up {
            return false;
        }
        // Ignore null or vendor dummy HID virtual keys
        if vkey == 0 || vkey == 0xFF {
            return false;
        }
        // Ignore software-injected keep-awake keys (F13-F24, standalone Shift/Ctrl/Alt/NumLock/ScrollLock)
        if is_injected
            && ((0x7C..=0x87).contains(&vkey)
                || matches!(vkey, 0x10 | 0x11 | 0x12 | 0x90 | 0x91 | 0xA0..=0xA5))
        {
            return false;
        }
        true
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::OsStr;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Once, OnceLock, mpsc};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
        POINT, RECT, WPARAM,
    };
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
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::Win32::System::Power::{CallNtPowerInformation, SystemExecutionState};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_VALUE_TYPE, RegCloseKey,
        RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::System::Threading::{
        AttachThreadInput, CreateMutexW, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::Input::XboxController::{XINPUT_GAMEPAD, XINPUT_STATE, XInputGetState};
    use windows::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
        RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE, RegisterRawInputDevices,
    };
    use windows::Win32::UI::Shell::{
        ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
        SHQueryUserNotificationState,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, EnumWindows, FLASHW_STOP, FLASHWINFO,
        FindWindowW, FlashWindowEx, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetCursorPos,
        GetForegroundWindow, GetMessageW, GetWindow, GetWindowLongW, GetWindowRect,
        GetWindowTextW, GetWindowThreadProcessId, HWND_MESSAGE, IsHungAppWindow, IsIconic,
        IsWindowVisible, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MSG, MessageBoxW, PostMessageW,
        RegisterClassW, SPI_GETCLIENTAREAANIMATION, SW_FORCEMINIMIZE, SW_MINIMIZE, SW_RESTORE,
        SW_SHOWMINNOACTIVE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetForegroundWindow, ShowWindow,
        ShowWindowAsync, SystemParametersInfoW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE,
        WM_COMMAND, WM_INPUT, WNDCLASSW, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_MINIMIZEBOX,
    };
    use windows::core::{BOOL, Interface, PCSTR, PCWSTR, PWSTR};

    const JOY_RETURNALL: u32 = 0x0000_00FF;

    /// RAII guard for a named Win32 mutex; closes the mutex handle on drop.
    pub struct InstanceGuard {
        handle: HANDLE,
    }

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            if !self.handle.0.is_null() {
                // SAFETY: `self.handle` is a valid Win32 mutex HANDLE exclusively owned by this guard.
                unsafe {
                    let _ = CloseHandle(self.handle);
                }
            }
        }
    }

    static START_RAW_TRACKER: Once = Once::new();
    static TRACKER_EPOCH: OnceLock<Instant> = OnceLock::new();
    static TRACKER_ACTIVE: AtomicBool = AtomicBool::new(false);
    static LAST_REAL_INPUT_MS: AtomicU64 = AtomicU64::new(0);
    static FILTERED_PHANTOM_COUNT: AtomicU64 = AtomicU64::new(0);
    static LAST_CURSOR_PACKED: AtomicU64 = AtomicU64::new(0);
    static LAST_CURSOR_MOVE_MS: AtomicU64 = AtomicU64::new(0);
    static HAS_CURSOR_SNAPSHOT: AtomicBool = AtomicBool::new(false);

    thread_local! {
        static RAW_FILTER: RefCell<RawInputFilter> = RefCell::new(RawInputFilter::default());
    }

    fn elapsed_since_epoch_ms() -> u64 {
        let epoch = TRACKER_EPOCH.get_or_init(Instant::now);
        epoch.elapsed().as_millis() as u64
    }

    fn sync_cursor_snapshot() {
        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid stack-allocated POINT passed to GetCursorPos.
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            LAST_CURSOR_PACKED.store(pack_cursor(pt), Ordering::Release);
            LAST_CURSOR_MOVE_MS.store(elapsed_since_epoch_ms(), Ordering::Release);
            HAS_CURSOR_SNAPSHOT.store(true, Ordering::Release);
        }
    }

    fn mark_real_input_now() {
        LAST_REAL_INPUT_MS.store(elapsed_since_epoch_ms(), Ordering::Release);
        sync_cursor_snapshot();
    }

    fn pack_cursor(pt: POINT) -> u64 {
        ((pt.x as u32 as u64) << 32) | (pt.y as u32 as u64)
    }

    fn unpack_cursor(packed: u64) -> (i32, i32) {
        ((packed >> 32) as u32 as i32, (packed & 0xFFFF_FFFF) as u32 as i32)
    }

    fn poll_cursor_delta_and_mark() {
        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid stack-allocated POINT passed to GetCursorPos.
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return;
        }
        let now_ms = elapsed_since_epoch_ms();
        let packed = pack_cursor(pt);
        if !HAS_CURSOR_SNAPSHOT.swap(true, Ordering::AcqRel) {
            LAST_CURSOR_PACKED.store(packed, Ordering::Release);
            LAST_CURSOR_MOVE_MS.store(now_ms, Ordering::Release);
            return;
        }
        let prev_packed = LAST_CURSOR_PACKED.load(Ordering::Acquire);
        if packed == prev_packed {
            LAST_CURSOR_MOVE_MS.store(now_ms, Ordering::Release);
            return;
        }
        let (px, py) = unpack_cursor(prev_packed);
        let dist = (pt.x - px).abs() + (pt.y - py).abs();
        if dist >= RawInputFilter::REL_THRESHOLD_PX {
            LAST_CURSOR_PACKED.store(packed, Ordering::Release);
            LAST_CURSOR_MOVE_MS.store(now_ms, Ordering::Release);
            mark_real_input_now();
        } else {
            let anchor_ms = LAST_CURSOR_MOVE_MS.load(Ordering::Acquire);
            if now_ms.saturating_sub(anchor_ms) > RawInputFilter::ACCUM_WINDOW_MS {
                // Decay stale sub-threshold anchor so slow 1px/10s sensor drift cannot accumulate across minutes.
                LAST_CURSOR_PACKED.store(packed, Ordering::Release);
                LAST_CURSOR_MOVE_MS.store(now_ms, Ordering::Release);
            }
        }
    }

    unsafe extern "system" fn raw_input_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_INPUT {
            let mut raw = RAWINPUT::default();
            let mut size = size_of::<RAWINPUT>() as u32;
            // SAFETY: `raw` is a properly aligned stack buffer sized by `size` for GetRawInputData.
            let res = unsafe {
                GetRawInputData(
                    HRAWINPUT(lparam.0 as *mut core::ffi::c_void),
                    RID_INPUT,
                    Some((&mut raw as *mut RAWINPUT).cast()),
                    &mut size,
                    size_of::<RAWINPUTHEADER>() as u32,
                )
            };
            if res != u32::MAX && res >= size_of::<RAWINPUTHEADER>() as u32 {
                let now_ms = elapsed_since_epoch_ms();
                if raw.header.dwType == RIM_TYPEMOUSE.0 {
                    // SAFETY: `raw.header.dwType == RIM_TYPEMOUSE` guarantees the `mouse` union field is active.
                    let mouse = unsafe { raw.data.mouse };
                    // SAFETY: `usButtonFlags` is the standard mouse button-flags view in the RAWMOUSE union.
                    let btn_flags = unsafe { mouse.Anonymous.Anonymous.usButtonFlags };
                    let is_abs = (mouse.usFlags.0 & 1) != 0;
                    let accepted = RAW_FILTER.with(|cell| {
                        cell.borrow_mut().accept_mouse(
                            now_ms,
                            btn_flags,
                            is_abs,
                            mouse.lLastX,
                            mouse.lLastY,
                        )
                    });
                    if accepted {
                        mark_real_input_now();
                    } else {
                        FILTERED_PHANTOM_COUNT.fetch_add(1, Ordering::Relaxed);
                    }
                } else if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
                    // SAFETY: `raw.header.dwType == RIM_TYPEKEYBOARD` guarantees the `keyboard` union field is active.
                    let kb = unsafe { raw.data.keyboard };
                    let is_key_up = (kb.Flags & 1) != 0;
                    let is_injected = raw.header.hDevice.0.is_null();
                    if RawInputFilter::accept_keyboard(kb.VKey, is_key_up, is_injected) {
                        mark_real_input_now();
                    } else if !is_key_up {
                        FILTERED_PHANTOM_COUNT.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            // Fall through to DefWindowProcW so Windows performs mandatory WM_INPUT cleanup.
        }
        // SAFETY: Standard Win32 default window procedure forwarding for unhandled messages and WM_INPUT cleanup.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// Starts the dedicated background Win32 Raw Input message-only sink so StillGuard
    /// tracks genuine mouse/keyboard input and ignores phantom 0-pixel / HID spam that
    /// defeats Windows' GetLastInputInfo(). Safe to call multiple times.
    pub fn start_real_input_tracker() {
        START_RAW_TRACKER.call_once(|| {
            let _ = TRACKER_EPOCH.get_or_init(Instant::now);
            LAST_REAL_INPUT_MS.store(0, Ordering::Release);
            poll_cursor_delta_and_mark();

            let (tx, rx) = mpsc::sync_channel::<bool>(1);
            let _ = std::thread::Builder::new()
                .name("stillguard-raw-input".to_string())
                .spawn(move || {
                    // SAFETY: Registers a message-only Win32 Raw Input window class and runs a
                    // dedicated Win32 message loop on this thread with valid stack/UTF-16 pointers.
                    unsafe {
                    let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
                    let class_name = to_wide("StillGuardRawInputSinkWnd");
                    let wc = WNDCLASSW {
                        lpfnWndProc: Some(raw_input_wnd_proc),
                        hInstance: hinst,
                        lpszClassName: PCWSTR(class_name.as_ptr()),
                        ..Default::default()
                    };
                    let _ = RegisterClassW(&wc);

                    let hwnd = CreateWindowExW(
                        WINDOW_EX_STYLE::default(),
                        PCWSTR(class_name.as_ptr()),
                        PCWSTR(class_name.as_ptr()),
                        WINDOW_STYLE::default(),
                        0,
                        0,
                        0,
                        0,
                        Some(HWND_MESSAGE),
                        None,
                        Some(hinst),
                        None,
                    );

                    let Ok(hwnd) = hwnd else {
                        let _ = tx.send(false);
                        return;
                    };

                    let devices = [
                        RAWINPUTDEVICE {
                            usUsagePage: 0x01,
                            usUsage: 0x02, // Mouse
                            dwFlags: RIDEV_INPUTSINK,
                            hwndTarget: hwnd,
                        },
                        RAWINPUTDEVICE {
                            usUsagePage: 0x01,
                            usUsage: 0x06, // Keyboard
                            dwFlags: RIDEV_INPUTSINK,
                            hwndTarget: hwnd,
                        },
                    ];

                    let ok =
                        RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32).is_ok();
                    TRACKER_ACTIVE.store(ok, Ordering::Release);
                    let _ = tx.send(ok);
                    if !ok {
                        return;
                    }

                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    }
                });

            let _ = rx.recv_timeout(Duration::from_millis(250));
        });
    }

    pub fn is_raw_input_tracker_active() -> bool {
        TRACKER_ACTIVE.load(Ordering::Acquire)
    }

    pub fn get_filtered_phantom_input_count() -> u64 {
        FILTERED_PHANTOM_COUNT.load(Ordering::Relaxed)
    }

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
        "TaskListThumbnailWnd",
        "ForegroundStaging",
        "ApplicationFrameInputSinkWindow",
        "Windows.UI.Input.InputSite.WindowClass",
    ];

    pub fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn from_wide_slice(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    pub fn attach_parent_console() {
        // SAFETY: AttachConsole with ATTACH_PARENT_PROCESS is safe to call even without a parent console.
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }

    pub fn try_focus_existing_settings_window() -> bool {
        let mut found = HWND::default();
        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` points to stack `found: HWND` alive for the synchronous `EnumWindows` call.
            let found_slot = unsafe { &mut *(lparam.0 as *mut HWND) };
            // SAFETY: Standard Win32 visibility and PID inspection on `hwnd`.
            unsafe {
                if !IsWindowVisible(hwnd).as_bool() {
                    return BOOL(1);
                }
                if get_window_title(hwnd) != "StillGuard" {
                    return BOOL(1);
                }
                let cls = get_window_class(hwnd);
                if cls.eq_ignore_ascii_case("CabinetWClass")
                    || cls.eq_ignore_ascii_case("ExploreWClass")
                {
                    return BOOL(1);
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                let proc_name = get_process_name_safe(pid);
                if proc_name.eq_ignore_ascii_case("stillguard") {
                    *found_slot = hwnd;
                    return BOOL(0);
                }
            }
            BOOL(1)
        }
        // SAFETY: `found` lives on the stack for the entire synchronous `EnumWindows` invocation.
        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM((&mut found as *mut HWND) as isize));
            if !found.0.is_null() {
                if IsIconic(found).as_bool() {
                    let _ = ShowWindow(found, SW_RESTORE);
                }
                return SetForegroundWindow(found).as_bool();
            }
        }
        false
    }

    pub fn acquire_settings_instance_guard() -> Option<InstanceGuard> {
        let name = to_wide(r"Local\StillGuard_SettingsWindow");
        // SAFETY: `name` is a valid null-terminated UTF-16 mutex name; the returned HANDLE is closed or owned by InstanceGuard.
        let handle = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) }.ok()?;
        // SAFETY: GetLastError reads the calling thread's error state immediately after CreateMutexW.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // SAFETY: `handle` is a valid mutex HANDLE returned by CreateMutexW and is closed before returning None.
            unsafe {
                let _ = CloseHandle(handle);
            }
            let _ = try_focus_existing_settings_window();
            return None;
        }
        Some(InstanceGuard { handle })
    }

    pub fn is_win11_mica_supported() -> bool {
        #[repr(C)]
        struct RtlOsVersionInfoW {
            dw_os_version_info_size: u32,
            dw_major_version: u32,
            dw_minor_version: u32,
            dw_build_number: u32,
            dw_platform_id: u32,
            sz_csd_version: [u16; 128],
        }
        type RtlGetVersionFn = unsafe extern "system" fn(*mut RtlOsVersionInfoW) -> i32;

        let module_name = to_wide("ntdll.dll");
        // SAFETY: `ntdll.dll` is always loaded in every Win32 process; `RtlGetVersion` has the
        // documented `NTSTATUS (WINAPI *)(PRTL_OSVERSIONINFOW)` ABI and writes only into `info`.
        unsafe {
            let Ok(hmod) = GetModuleHandleW(PCWSTR(module_name.as_ptr())) else {
                return true;
            };
            let Some(proc) = GetProcAddress(hmod, PCSTR(c"RtlGetVersion".as_ptr().cast::<u8>())) else {
                return true;
            };
            let rtl_get_version: RtlGetVersionFn =
                std::mem::transmute::<unsafe extern "system" fn() -> isize, RtlGetVersionFn>(proc);
            let mut info = RtlOsVersionInfoW {
                dw_os_version_info_size: size_of::<RtlOsVersionInfoW>() as u32,
                dw_major_version: 0,
                dw_minor_version: 0,
                dw_build_number: 0,
                dw_platform_id: 0,
                sz_csd_version: [0u16; 128],
            };
            if rtl_get_version(&mut info) == 0 {
                return info.dw_major_version > 10
                    || (info.dw_major_version == 10 && info.dw_build_number >= 22_621);
            }
        }
        true
    }

    pub fn is_transparency_enabled() -> bool {
        read_reg_u32(
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "EnableTransparency",
        )
        .map(|v| v != 0)
        .unwrap_or(true)
    }

    pub fn is_reduced_motion_enabled() -> bool {
        let mut animations_enabled = BOOL(1);
        // SAFETY: `animations_enabled` is a valid stack `BOOL` out-parameter for SPI_GETCLIENTAREAANIMATION.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&mut animations_enabled as *mut BOOL).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
            )
            .is_ok()
        };
        ok && !animations_enabled.as_bool()
    }

    /// Raw Windows OS idle time reported by `GetLastInputInfo`.
    /// Note: Some USB HID hubs, controllers, or keep-awake tools reset this every ~50ms
    /// even when the user isn't touching mouse or keyboard.
    pub fn get_os_last_input_seconds() -> f64 {
        // SAFETY: `lii` is initialized with `cbSize = size_of::<LASTINPUTINFO>()` before calling GetLastInputInfo.
        unsafe {
            let mut lii = LASTINPUTINFO {
                cbSize: size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            if !GetLastInputInfo(&mut lii).as_bool() {
                return 0.0;
            }
            let now = GetTickCount();
            let diff = now.wrapping_sub(lii.dwTime) as i32;
            if diff <= 0 {
                return 0.0;
            }
            f64::from(diff) / 1000.0
        }
    }

    /// Filtered real-input idle seconds using Win32 Raw Input (mouse + keyboard) + cursor
    /// movement fallback when the Raw Input sink is active, falling back to `GetLastInputInfo`.
    pub fn get_input_idle_seconds() -> f64 {
        if TRACKER_ACTIVE.load(Ordering::Acquire) {
            poll_cursor_delta_and_mark();
            let now_ms = elapsed_since_epoch_ms();
            let last_ms = LAST_REAL_INPUT_MS.load(Ordering::Acquire);
            return (now_ms.saturating_sub(last_ms) as f64) / 1000.0;
        }
        get_os_last_input_seconds()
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
                // SAFETY: `state` is a valid zero-initialized XINPUT_STATE out-parameter for user index `i < 4`.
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
            // SAFETY: joyGetNumDevs takes no parameters and returns the number of supported joystick slots.
            let max_devs = unsafe { joyGetNumDevs() }.min(16);
            let struct_size = size_of::<JOYINFOEX>() as u32;
            for i in 0..max_devs {
                let mut cur = JOYINFOEX {
                    dwSize: struct_size,
                    dwFlags: JOY_RETURNALL,
                    ..Default::default()
                };
                // SAFETY: `cur` has `dwSize = size_of::<JOYINFOEX>()` and is a valid out-parameter.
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
        // SAFETY: SHQueryUserNotificationState writes into its own return value with no pointer preconditions.
        unsafe { SHQueryUserNotificationState().map(|s| s.0).unwrap_or(0) }
    }

    pub fn get_system_execution_state() -> u32 {
        let mut state: u32 = 0;
        // SAFETY: `state` is a valid 4-byte stack buffer sized by `size_of::<u32>()` for SystemExecutionState.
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
        if let Some(bytes) = read_reg_binary(HKEY_CURRENT_USER, STUCK_RECTS_SUBKEY, "Settings")
            && bytes.len() > 8
        {
            return (bytes[8] & 0x01) != 0;
        }
        // SAFETY: `class` is null-terminated UTF-16 and `abd` is initialized with `cbSize`.
        unsafe {
            let class = to_wide("Shell_TrayWnd");
            if let Ok(hwnd) = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null())
                && !hwnd.0.is_null()
            {
                let mut abd = APPBARDATA {
                    cbSize: size_of::<APPBARDATA>() as u32,
                    hWnd: hwnd,
                    ..Default::default()
                };
                let state = SHAppBarMessage(ABM_GETSTATE, &mut abd);
                return (state & (ABS_AUTOHIDE as usize)) != 0;
            }
        }
        false
    }

    pub fn set_taskbar_auto_hide(enable: bool) {
        // SAFETY: `class` is null-terminated UTF-16 and `abd` is initialized with `cbSize`.
        unsafe {
            let class = to_wide("Shell_TrayWnd");
            if let Ok(hwnd) = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null())
                && !hwnd.0.is_null()
            {
                let mut abd = APPBARDATA {
                    cbSize: size_of::<APPBARDATA>() as u32,
                    hWnd: hwnd,
                    lParam: LPARAM(if enable { ABS_AUTOHIDE as isize } else { 0 }),
                    ..Default::default()
                };
                let _ = SHAppBarMessage(ABM_SETSTATE, &mut abd);
            }
        }

        if let Some(mut data) = read_reg_binary(HKEY_CURRENT_USER, STUCK_RECTS_SUBKEY, "Settings")
            && data.len() > 8
        {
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

    fn read_reg_u32(root: HKEY, subkey: &str, value_name: &str) -> Option<u32> {
        let sk = to_wide(subkey);
        let vn = to_wide(value_name);
        // SAFETY: `sk` and `vn` are null-terminated UTF-16 strings; `val` is a 4-byte stack buffer
        // sized by `len`, and `hkey` is always closed before returning.
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sk.as_ptr()), Some(0), KEY_READ, &mut hkey).is_err() {
                return None;
            }
            let mut val: u32 = 0;
            let mut len = size_of::<u32>() as u32;
            let mut ty = REG_VALUE_TYPE::default();
            let ok = RegQueryValueExW(
                hkey,
                PCWSTR(vn.as_ptr()),
                None,
                Some(&mut ty),
                Some((&mut val as *mut u32).cast()),
                Some(&mut len),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            if ok && len == size_of::<u32>() as u32 {
                Some(val)
            } else {
                None
            }
        }
    }

    fn read_reg_binary(root: HKEY, subkey: &str, value_name: &str) -> Option<Vec<u8>> {
        // SAFETY: `sk` and `vn` are null-terminated UTF-16 strings; `buf` is allocated to the queried
        // byte length before the second RegQueryValueExW call, and `hkey` is always closed.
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
        // SAFETY: `sk` and `vn` are null-terminated UTF-16 strings; `data` slice is valid for the
        // duration of RegSetValueExW, and `hkey` is always closed before returning.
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
        // SAFETY: `hkey` is an open registry key borrowed from the caller; `val` is an 8-byte stack buffer.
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
            if ok && len == size_of::<u64>() as u32 {
                Some(val)
            } else {
                None
            }
        }
    }

    fn enum_subkeys(hkey: HKEY) -> Vec<String> {
        let mut out = Vec::new();
        // SAFETY: `hkey` is a valid open registry key; `name_buf` is a 512-u16 stack buffer sized by `name_len`.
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
        // SAFETY: Opens process with limited query rights, writes into stack `buf` bounded by `len`,
        // and closes `handle` unconditionally.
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
        // SAFETY: `PROCESSENTRY32W` is a plain-old-data C struct valid when zeroed with `dwSize` set,
        // and the ToolHelp snapshot handle is closed before returning.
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
        // SAFETY: Initializes COM on the calling thread, balances CoUninitialize when CoInitializeEx
        // succeeded, and drops all COM interfaces before CoUninitialize runs.
        unsafe {
            let com_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let should_uninit = com_hr.is_ok();

            if let Ok(enumerator) =
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                && let Ok(devices) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            {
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
        // SAFETY: Opens HKCU ConsentStore keys read-only using null-terminated UTF-16 subkeys and
        // closes every opened HKEY handle before returning.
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
                                if let Some(ref set) = *running_cache
                                    && set.contains(&exe.to_lowercase())
                                {
                                    active.push(exe);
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
        // SAFETY: `cloaked` is a valid 4-byte stack buffer matching `size_of::<i32>()` for DWMWA_CLOAKED.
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
        // SAFETY: `buf` is a mutable UTF-16 slice valid for the duration of GetClassNameW.
        let n = unsafe { GetClassNameW(hwnd, &mut buf) };
        if n > 0 {
            String::from_utf16_lossy(&buf[..n as usize])
        } else {
            String::new()
        }
    }

    fn get_window_title(hwnd: HWND) -> String {
        let mut buf = [0u16; 512];
        // SAFETY: `buf` is a mutable UTF-16 slice valid for the duration of GetWindowTextW.
        let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
        if n > 0 {
            String::from_utf16_lossy(&buf[..n as usize])
        } else {
            String::new()
        }
    }

    pub fn get_foreground_window_info() -> Option<ForegroundInfo> {
        // SAFETY: Standard Win32 window inspection calls; returned HWND and HMONITOR are null-checked
        // and stack structs (`rect`, `mi`) have valid sizes.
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
            // SAFETY: `lparam` carries a valid `&mut Vec<WindowItemInfo>` pointer alive for the
            // synchronous duration of `EnumWindows` on the same thread.
            let list = unsafe { &mut *(lparam.0 as *mut Vec<WindowItemInfo>) };
            // SAFETY: Standard Win32 window style/visibility/rect inspection on `hwnd`.
            unsafe {
                if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                    return BOOL(1);
                }
                let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                if (ex_style & WS_EX_TOOLWINDOW.0) != 0 || (ex_style & WS_EX_NOACTIVATE.0) != 0 {
                    return BOOL(1);
                }
                let is_app_window = (ex_style & WS_EX_APPWINDOW.0) != 0;
                if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
                    // Include owned windows that explicitly appear on the taskbar (WS_EX_APPWINDOW)
                    // or whose owner is hidden (e.g., Steam Chat / Friends popouts & CEF apps).
                    if !owner.0.is_null() && !is_app_window && IsWindowVisible(owner).as_bool() {
                        return BOOL(1);
                    }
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
                    || (rect.right - rect.left) <= 10
                    || (rect.bottom - rect.top) <= 10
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
        // SAFETY: `list` outlives the synchronous EnumWindows call and is exclusively accessed by `enum_cb`.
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
            // SAFETY: `lparam` points to the caller's stack `SearchState` alive for the synchronous EnumWindows call.
            let state = unsafe { &mut *(lparam.0 as *mut SearchState<'_>) };
            // SAFETY: Standard Win32 visibility/title queries on `hwnd`.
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
        // SAFETY: `state` outlives the synchronous EnumWindows call and is exclusively mutated by `cb`.
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut state as *mut _ as isize));
        }
        state.matched
    }

    fn stop_window_flash(hwnd: HWND) {
        let fi = FLASHWINFO {
            cbSize: size_of::<FLASHWINFO>() as u32,
            hwnd,
            dwFlags: FLASHW_STOP,
            uCount: 0,
            dwTimeout: 0,
        };
        // SAFETY: `fi` is a valid stack FLASHWINFO initialized with `cbSize`.
        unsafe {
            let _ = FlashWindowEx(&fi);
        }
    }

    pub fn minimize_window(handle: isize) -> bool {
        let hwnd = HWND(handle as *mut _);
        stop_window_flash(hwnd);
        // SAFETY: ShowWindowAsync safely ignores invalid/stale HWNDs without blocking the caller.
        unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE).as_bool() }
    }

    /// Fallback minimizer for stubborn frameless CEF/Electron windows (e.g. Steam Chat)
    /// that ignore standard `Win+M` / `SW_MINIMIZE` requests.
    pub fn force_minimize_window(handle: isize) -> bool {
        let hwnd = HWND(handle as *mut _);
        stop_window_flash(hwnd);
        // SAFETY: ShowWindowAsync safely posts minimize transitions without blocking on target apps.
        unsafe {
            let a = ShowWindowAsync(hwnd, SW_SHOWMINNOACTIVE).as_bool();
            let b = ShowWindowAsync(hwnd, SW_FORCEMINIMIZE).as_bool();
            a || b
        }
    }

    /// Stops pending/flashing orange taskbar attention highlights (`FLASHW_TRAY`) on all
    /// top-level app windows (including already-minimized windows like Steam Chat or Discord),
    /// then focuses the desktop (`Progman`) and re-asserts taskbar auto-hide so Windows
    /// cleanly slides the taskbar down (and closes any open Start/notification flyouts).
    pub fn clear_taskbar_flashes_and_dismiss(dismiss_taskbar: bool) {
        unsafe extern "system" fn stop_flash_cb(hwnd: HWND, _lparam: LPARAM) -> BOOL {
            // SAFETY: Inspects window visibility/class and clears taskbar flash state on `hwnd`.
            unsafe {
                // Note: Minimized (IsIconic) taskbar windows still report IsWindowVisible == true.
                if !IsWindowVisible(hwnd).as_bool() {
                    return BOOL(1);
                }
                let cls = get_window_class(hwnd);
                if is_shell_class(&cls) {
                    return BOOL(1);
                }
                stop_window_flash(hwnd);
            }
            BOOL(1)
        }

        // SAFETY: Enumerates top-level windows to clear flashes, guards AttachThreadInput with
        // `!IsHungAppWindow(fg)` to prevent hangs, detaches before returning, and re-asserts auto-hide.
        unsafe {
            let _ = EnumWindows(Some(stop_flash_cb), LPARAM(0));

            if dismiss_taskbar {
                // Move focus cleanly to the desktop (dismisses Start Menu / taskbar focus
                // without generating any synthetic mouse or keyboard input). Briefly attach
                // to the current foreground thread (if not hung) so Windows allows SetForegroundWindow
                // from the background tray process.
                let progman = to_wide("Progman");
                if let Ok(desk) = FindWindowW(PCWSTR(progman.as_ptr()), PCWSTR::null())
                    && !desk.0.is_null()
                {
                    let fg = GetForegroundWindow();
                    let cur_tid = GetCurrentThreadId();
                    let fg_tid = if !fg.0.is_null() {
                        GetWindowThreadProcessId(fg, None)
                    } else {
                        0
                    };
                    let attached = fg_tid != 0
                        && fg_tid != cur_tid
                        && !IsHungAppWindow(fg).as_bool()
                        && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
                    let _ = SetForegroundWindow(desk);
                    if attached {
                        let _ = AttachThreadInput(cur_tid, fg_tid, false);
                    }
                }

                // Re-assert ABS_AUTOHIDE on Shell_TrayWnd so Explorer slides the taskbar down
                // once flashing alerts are cleared.
                let tray = to_wide("Shell_TrayWnd");
                if let Ok(tray_hwnd) = FindWindowW(PCWSTR(tray.as_ptr()), PCWSTR::null())
                    && !tray_hwnd.0.is_null()
                {
                    let mut abd = APPBARDATA {
                        cbSize: size_of::<APPBARDATA>() as u32,
                        hWnd: tray_hwnd,
                        lParam: LPARAM(ABS_AUTOHIDE as isize),
                        ..Default::default()
                    };
                    let _ = SHAppBarMessage(ABM_SETSTATE, &mut abd);
                }
            }
        }
    }

    pub fn try_shell_minimize_all() -> bool {
        // Explorer Shell_TrayWnd WM_COMMAND 419 = native MinimizeAll (Win+M)
        // SAFETY: `class` is null-terminated UTF-16 and PostMessageW passes scalar command ID 419 only.
        unsafe {
            let class = to_wide("Shell_TrayWnd");
            if let Ok(hwnd) = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null())
                && !hwnd.0.is_null()
            {
                return PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(419), LPARAM(0)).is_ok();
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
        // SAFETY: `t` and `m` are valid null-terminated UTF-16 strings alive for MessageBoxW.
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

    pub struct InstanceGuard;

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
    pub fn try_focus_existing_settings_window() -> bool {
        false
    }
    pub fn acquire_settings_instance_guard() -> Option<InstanceGuard> {
        Some(InstanceGuard)
    }
    pub fn is_win11_mica_supported() -> bool {
        false
    }
    pub fn is_transparency_enabled() -> bool {
        true
    }
    pub fn is_reduced_motion_enabled() -> bool {
        false
    }
    pub fn start_real_input_tracker() {}
    pub fn is_raw_input_tracker_active() -> bool {
        false
    }
    pub fn get_filtered_phantom_input_count() -> u64 {
        0
    }
    pub fn get_os_last_input_seconds() -> f64 {
        0.0
    }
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
    pub fn force_minimize_window(_: isize) -> bool {
        false
    }
    pub fn clear_taskbar_flashes_and_dismiss(_: bool) {}
    pub fn try_shell_minimize_all() -> bool {
        false
    }
    pub fn open_file_in_notepad(_: &Path) {}
    pub fn open_folder_in_explorer(_: &Path) {}
    pub fn show_message_box(_: &str, _: &str, _: bool) {}
}

pub use win_impl::*;

#[cfg(test)]
mod tests {
    use super::RawInputFilter;

    #[test]
    fn mouse_filter_ignores_zero_pixel_and_micro_jitter() {
        let mut f = RawInputFilter::default();
        // Repeated 0-pixel phantom packets never trigger activity
        for t in (0..5000).step_by(50) {
            assert!(!f.accept_mouse(t, 0, false, 0, 0));
        }
        // Alternating +1 / -1 optical jitter cancels out and never triggers activity
        for i in 0..20u64 {
            let dx = if i % 2 == 0 { 1 } else { -1 };
            assert!(!f.accept_mouse(5000 + i * 50, 0, false, dx, 0));
        }
        // Real deliberate movement >= 4px triggers immediately
        assert!(f.accept_mouse(7000, 0, false, 3, 2));
        // Any mouse button click or wheel triggers immediately even with 0px delta
        assert!(f.accept_mouse(7100, 0x0001, false, 0, 0));
    }

    #[test]
    fn mouse_filter_resets_small_drift_after_window() {
        let mut f = RawInputFilter::default();
        assert!(!f.accept_mouse(1000, 0, false, 2, 0));
        // More than 600ms later, small drift resets instead of accumulating indefinitely
        assert!(!f.accept_mouse(2000, 0, false, 2, 0));
        // Continuous movement within 600ms accumulates and triggers
        assert!(f.accept_mouse(2100, 0, false, 2, 0));
    }

    #[test]
    fn keyboard_filter_ignores_phantom_and_keep_awake_keys() {
        // Key-up never triggers
        assert!(!RawInputFilter::accept_keyboard(0x41, true, false));
        // Dummy/vendor virtual keys never trigger
        assert!(!RawInputFilter::accept_keyboard(0, false, false));
        assert!(!RawInputFilter::accept_keyboard(0xFF, false, false));
        // Software-injected keep-awake keys (F15, Shift, ScrollLock) ignored
        assert!(!RawInputFilter::accept_keyboard(0x7E, false, true));
        assert!(!RawInputFilter::accept_keyboard(0x10, false, true));
        assert!(!RawInputFilter::accept_keyboard(0x91, false, true));
        // Real hardware typing triggers
        assert!(RawInputFilter::accept_keyboard(0x41, false, false)); // 'A'
        assert!(RawInputFilter::accept_keyboard(0x0D, false, false)); // Enter
        assert!(RawInputFilter::accept_keyboard(0x10, false, false)); // Physical Shift
        // Remote desktop real typing triggers
        assert!(RawInputFilter::accept_keyboard(0x41, false, true));
    }
}
