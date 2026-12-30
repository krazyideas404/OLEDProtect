// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Native Windows API & COM integration for OLEDProtect v4.0:
//   - Filtered Win32 Raw Input idle tracker with clean WM_QUIT shutdown
//   - Dedicated `wasapi-mta` COM thread with IMMNotificationClient dirty flag + 1s circuit breaker
//   - Single-flight `taskbar-worker` guarded by IsHungAppWindow + 50ms SendMessageTimeoutW
//   - Bounded (pid, creation_filetime) process-name cache & 5s TTL ConsentStore cache
//   - Native COM IFileOpenDialog for Browse .exe and Browse Folder
//   - Live RunningTaskInfo enumerator resolving UWP ApplicationFrameHost child processes
//   - Strictly non-blocking cross-process window operations and safe Win32 message loops.

use crate::config::SavedWindowBounds;
use crate::profile::RuntimeProfile;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Rectangular display work area in screen coordinates (excludes docked taskbar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkAreaRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Clamps saved Settings window bounds safely inside `work_area`, enforcing minimum dimensions
/// so an unplugged monitor or resolution/DPI change can never strand the window off-screen.
pub fn clamp_window_bounds_to_work_area(
    bounds: SavedWindowBounds,
    min_w: u32,
    min_h: u32,
    work_area: WorkAreaRect,
) -> SavedWindowBounds {
    let work_w = work_area.right.saturating_sub(work_area.left).max(1) as u32;
    let work_h = work_area.bottom.saturating_sub(work_area.top).max(1) as u32;
    let eff_min_w = min_w.min(work_w);
    let eff_min_h = min_h.min(work_h);

    let width = bounds.width.clamp(eff_min_w, work_w);
    let height = bounds.height.clamp(eff_min_h, work_h);

    let max_x = work_area
        .right
        .saturating_sub(width as i32)
        .max(work_area.left);
    let max_y = work_area
        .bottom
        .saturating_sub(height as i32)
        .max(work_area.top);

    SavedWindowBounds {
        x: bounds.x.clamp(work_area.left, max_x),
        y: bounds.y.clamp(work_area.top, max_y),
        width,
        height,
        maximized: bounds.maximized,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveAudioSessionInfo {
    pub process_id: u32,
    pub process_name: String,
    pub peak: f32,
    pub is_system_sounds: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForegroundInfo {
    pub handle: isize,
    pub process_id: u32,
    pub process_name: String,
    pub class_name: String,
    pub title: String,
    pub is_fullscreen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowItemInfo {
    pub handle: isize,
    pub process_id: u32,
    pub process_name: String,
    pub class_name: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningTaskInfo {
    pub process_name: String,
    pub display_title: String,
    pub pid: u32,
    pub is_playing_audio: bool,
    pub is_visible: bool,
    pub exe_path: Option<String>,
}

/// Pure in-memory snapshot of Windows taskbar visibility and user interaction state across all
/// displays (`Shell_TrayWnd` + `Shell_SecondaryTrayWnd`). Zero disk or registry writes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TaskbarProbe {
    pub any_popped_up: bool,
    pub cursor_over_taskbar: bool,
    pub shell_flyout_foreground: bool,
    pub taskbar_foreground: bool,
}

const MAX_TRACKED_FLASHING_HWNDS: usize = 64;
static FLASHING_HWNDS: std::sync::OnceLock<std::sync::Mutex<HashSet<isize>>> =
    std::sync::OnceLock::new();

fn flashing_hwnd_set() -> &'static std::sync::Mutex<HashSet<isize>> {
    FLASHING_HWNDS.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

/// Records an HWND reported via `HSHELL_FLASH` as requesting orange taskbar attention.
pub fn record_flashing_hwnd(raw_hwnd: isize) {
    if raw_hwnd == 0 {
        return;
    }
    let mut set = flashing_hwnd_set()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if set.len() >= MAX_TRACKED_FLASHING_HWNDS && !set.contains(&raw_hwnd) {
        set.clear();
    }
    set.insert(raw_hwnd);
}

/// Removes an HWND once it becomes active or is destroyed.
pub fn clear_flashing_hwnd(raw_hwnd: isize) {
    if raw_hwnd == 0 {
        return;
    }
    let mut set = flashing_hwnd_set()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    set.remove(&raw_hwnd);
}

/// Returns `true` when at least one window has been observed flashing via `HSHELL_FLASH`.
pub fn has_tracked_flashing_hwnds() -> bool {
    let set = flashing_hwnd_set()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    !set.is_empty()
}

/// Drains and returns all currently tracked flashing HWNDs.
pub fn drain_tracked_flashing_hwnds() -> Vec<isize> {
    let mut set = flashing_hwnd_set()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    set.drain().collect()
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
        if is_key_up {
            return false;
        }
        if vkey == 0 || vkey == 0xFF {
            return false;
        }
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
    use crate::config::{clean_process_name, name_in_list, title_matches_any};
    use crate::ipc::WM_OP_FOCUS_SETTINGS;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ffi::OsStr;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, ERROR_MORE_DATA, FILETIME, GetLastError, HANDLE,
        HINSTANCE, HWND, LPARAM, LRESULT, POINT, PROPERTYKEY, RECT, WPARAM,
    };
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, MonitorFromWindow,
    };
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        AudioSessionStateActive, DEVICE_STATE, DEVICE_STATE_ACTIVE, EDataFlow, ERole,
        IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, IMMNotificationClient,
        IMMNotificationClient_Impl, MMDeviceEnumerator, eRender,
    };
    use windows::Win32::Media::Multimedia::{JOYINFOEX, joyGetNumDevs, joyGetPosEx};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx,
    };
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Power::{CallNtPowerInformation, SystemExecutionState};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_VALUE_TYPE, RegCloseKey,
        RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::System::Threading::{
        CreateMutexW, GetCurrentThreadId, GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::Input::XboxController::{XINPUT_GAMEPAD, XINPUT_STATE, XInputGetState};
    use windows::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
        RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE, RegisterRawInputDevices,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, FOS_FILEMUSTEXIST,
        FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog,
        IFileOpenDialog, IShellItem, ITaskbarList, SHAppBarMessage, SHCreateItemFromParsingName,
        SHQueryUserNotificationState, SIGDN_FILESYSPATH, TaskbarList,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumChildWindows,
        EnumWindows, FLASHW_STOP, FLASHWINFO, FindWindowW, FlashWindowEx, GW_OWNER, GWL_EXSTYLE,
        GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW, GetWindow, GetWindowLongW,
        GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, HWND_MESSAGE, HWND_NOTOPMOST,
        HWND_TOPMOST, IsHungAppWindow, IsIconic, IsWindow, IsWindowVisible, IsZoomed, MB_ICONERROR,
        MB_ICONINFORMATION, MB_OK, MSG, MessageBoxW, PostMessageW, PostThreadMessageW,
        RegisterClassW, SMTO_ABORTIFHUNG, SMTO_BLOCK, SPI_GETCLIENTAREAANIMATION, SW_FORCEMINIMIZE,
        SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWMINNOACTIVE, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageTimeoutW,
        SetForegroundWindow, SetWindowPos, ShowWindowAsync, SystemParametersInfoW,
        TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CANCELMODE, WM_COMMAND, WM_INPUT,
        WM_NULL, WM_QUIT, WNDCLASSW, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };
    use windows::core::{BOOL, Interface, PCWSTR, PWSTR, implement};

    const JOY_RETURNALL: u32 = 0x0000_00FF;
    const WM_ACTIVATE_MSG: u32 = 0x0006;
    const WM_CLOSE_MSG: u32 = 0x0010;
    const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
    const TASKBAR_CURSOR_PADDING_PX: i32 = 14;
    const MAX_REG_BINARY_BYTES: u32 = 64 * 1024;
    const CONTROLLER_BACKOFF: Duration = Duration::from_secs(12);
    const CONSENT_CACHE_TTL: Duration = Duration::from_secs(5);
    const PROC_CACHE_MAX_ENTRIES: usize = 512;
    const WASAPI_TIMEOUT: Duration = Duration::from_secs(1);

    const STUCK_RECTS_SUBKEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3";

    const TASKBAR_FLYOUT_CLASSES: &[&str] = &[
        "#32768",
        "NotifyIconOverflowWindow",
        "TopLevelWindowForOverflowXamlIsland",
        "Windows.UI.Core.CoreWindow",
        "XamlExplorerHostIslandWindow",
        "Xaml_WindowedPopupClass",
        "Shell_InputSwitchTopLevelWindow",
        "DV2ControlHost",
        "TaskListThumbnailWnd",
    ];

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

    const NOISE_PROCESSES: &[&str] = &[
        "system",
        "idle",
        "registry",
        "memory compression",
        "smss",
        "csrss",
        "wininit",
        "winlogon",
        "services",
        "lsass",
        "svchost",
        "conhost",
        "dwm",
        "fontdrvhost",
        "sihost",
        "ctfmon",
        "runtimebroker",
        "searchhost",
        "startmenuexperiencehost",
        "shellexperiencehost",
        "textinputhost",
        "taskhostw",
        "dllhost",
        "wmiprvse",
        "spoolsv",
        "audiodg",
        "applicationframehost",
        "oledprotect",
        "oledprotect-portable",
        "oledprotect-setup",
        "oledprotect-uninstall",
    ];

    /// RAII guard for a named Win32 mutex; closes the mutex handle on drop.
    pub struct InstanceGuard {
        handle: HANDLE,
    }

    // SAFETY: `InstanceGuard` owns its Win32 mutex HANDLE exclusively and closes it once on Drop.
    unsafe impl Send for InstanceGuard {}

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

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn from_wide_slice(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    pub fn attach_parent_console() {
        // SAFETY: AttachConsole with ATTACH_PARENT_PROCESS is safe even when no parent console exists.
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }

    pub fn show_message_box(title: &str, text: &str, is_error: bool) {
        let t = to_wide(title);
        let m = to_wide(text);
        let flags = MB_OK
            | if is_error {
                MB_ICONERROR
            } else {
                MB_ICONINFORMATION
            };
        // SAFETY: `t` and `m` are valid NUL-terminated UTF-16 buffers alive across MessageBoxW.
        unsafe {
            let _ = MessageBoxW(None, PCWSTR(m.as_ptr()), PCWSTR(t.as_ptr()), flags);
        }
    }

    // =========================================================================
    // Filtered Win32 Raw Input Tracker (with clean WM_QUIT shutdown)
    // =========================================================================

    static TRACKER_EPOCH: OnceLock<Instant> = OnceLock::new();
    static TRACKER_ACTIVE: AtomicBool = AtomicBool::new(false);
    static RAW_INPUT_TID: AtomicU32 = AtomicU32::new(0);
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

    fn pack_cursor(pt: POINT) -> u64 {
        ((pt.x as u32 as u64) << 32) | (pt.y as u32 as u64)
    }

    fn unpack_cursor(packed: u64) -> (i32, i32) {
        (
            (packed >> 32) as u32 as i32,
            (packed & 0xFFFF_FFFF) as u32 as i32,
        )
    }

    fn sync_cursor_snapshot() {
        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid stack-allocated POINT out-parameter for GetCursorPos.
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

    fn poll_cursor_delta_and_mark() {
        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid stack-allocated POINT out-parameter for GetCursorPos.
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
                    // SAFETY: `dwType == RIM_TYPEMOUSE` guarantees the `mouse` union field is active.
                    let mouse = unsafe { raw.data.mouse };
                    // SAFETY: `usButtonFlags` is the standard button-flags member of RAWMOUSE.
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
                    // SAFETY: `dwType == RIM_TYPEKEYBOARD` guarantees the `keyboard` union field is active.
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
            // Fall through to DefWindowProcW so Windows performs mandatory RIM_INPUT cleanup.
        }
        // SAFETY: Standard Win32 default window procedure forwarding for unhandled messages and WM_INPUT cleanup.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    pub fn start_real_input_tracker(wnd_class: &str) {
        if RAW_INPUT_TID.load(Ordering::Acquire) != 0 {
            return;
        }
        let _ = TRACKER_EPOCH.get_or_init(Instant::now);
        LAST_REAL_INPUT_MS.store(0, Ordering::Release);
        poll_cursor_delta_and_mark();

        let class_owned = wnd_class.to_string();
        let (tx, rx) = mpsc::sync_channel::<bool>(1);
        let _ = std::thread::Builder::new()
            .name("oledprotect-raw-input".to_string())
            .spawn(move || {
                // SAFETY: Registers a message-only Win32 Raw Input window class and runs a
                // dedicated Win32 message loop on this thread with valid stack/UTF-16 pointers.
                unsafe {
                    let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
                    let class_name = to_wide(&class_owned);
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

                    let ok = RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32)
                        .is_ok();
                    if ok {
                        RAW_INPUT_TID.store(GetCurrentThreadId(), Ordering::Release);
                    }
                    TRACKER_ACTIVE.store(ok, Ordering::Release);
                    let _ = tx.send(ok);
                    if !ok {
                        let _ = DestroyWindow(hwnd);
                        return;
                    }

                    let mut msg = MSG::default();
                    loop {
                        let r = GetMessageW(&mut msg, None, 0, 0).0;
                        if r <= 0 {
                            break;
                        }
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    TRACKER_ACTIVE.store(false, Ordering::Release);
                    RAW_INPUT_TID.store(0, Ordering::Release);
                    let _ = DestroyWindow(hwnd);
                }
            });

        let _ = rx.recv_timeout(Duration::from_millis(250));
    }

    pub fn stop_real_input_tracker() {
        TRACKER_ACTIVE.store(false, Ordering::Release);
        let tid = RAW_INPUT_TID.swap(0, Ordering::AcqRel);
        if tid != 0 {
            // SAFETY: `tid` is the live Win32 thread ID of our Raw Input loop; WM_QUIT exits GetMessageW cleanly.
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn is_raw_input_tracker_active() -> bool {
        TRACKER_ACTIVE.load(Ordering::Acquire)
    }

    pub fn get_filtered_phantom_input_count() -> u64 {
        FILTERED_PHANTOM_COUNT.load(Ordering::Relaxed)
    }

    pub fn get_os_last_input_seconds() -> f64 {
        // SAFETY: `lii` is initialized with `cbSize = size_of::<LASTINPUTINFO>()` before GetLastInputInfo.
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

    pub fn get_input_idle_seconds() -> f64 {
        if TRACKER_ACTIVE.load(Ordering::Acquire) {
            poll_cursor_delta_and_mark();
            let now_ms = elapsed_since_epoch_ms();
            let last_ms = LAST_REAL_INPUT_MS.load(Ordering::Acquire);
            return (now_ms.saturating_sub(last_ms) as f64) / 1000.0;
        }
        get_os_last_input_seconds()
    }

    // =========================================================================
    // Single-Instance Mutexes & Non-Blocking Settings Focus
    // =========================================================================

    pub fn acquire_single_instance_guard(mutex_name: &str) -> Option<InstanceGuard> {
        let wide = to_wide(mutex_name);
        // SAFETY: `wide` is a valid NUL-terminated UTF-16 mutex name; returned handle is closed or owned by InstanceGuard.
        let handle = unsafe { CreateMutexW(None, true, PCWSTR(wide.as_ptr())) }.ok()?;
        // SAFETY: Reads calling thread's last Win32 error immediately after CreateMutexW.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // SAFETY: `handle` is a valid mutex HANDLE returned by CreateMutexW and is closed before returning None.
            unsafe {
                let _ = CloseHandle(handle);
            }
            return None;
        }
        Some(InstanceGuard { handle })
    }

    pub fn is_named_window_present(class_name: &str) -> bool {
        let wide = to_wide(class_name);
        // SAFETY: `wide` is NUL-terminated UTF-16; FindWindowW is non-blocking and read-only.
        unsafe {
            FindWindowW(PCWSTR(wide.as_ptr()), PCWSTR::null())
                .map(|h| !h.0.is_null())
                .unwrap_or(false)
        }
    }

    fn find_existing_settings_windows(
        window_title: &str,
        expected_process_stem: &str,
    ) -> Vec<HWND> {
        struct SearchCtx<'a> {
            title: &'a str,
            expected_stem: &'a str,
            my_pid: u32,
            found: Vec<HWND>,
        }

        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` points to stack `SearchCtx` alive for the synchronous EnumWindows call.
            let ctx = unsafe { &mut *(lparam.0 as *mut SearchCtx<'_>) };
            // SAFETY: Standard Win32 visibility, hung check, PID, class, and title inspection on `hwnd`.
            unsafe {
                if !IsWindowVisible(hwnd).as_bool() || IsHungAppWindow(hwnd).as_bool() {
                    return BOOL(1);
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid == 0 || pid == ctx.my_pid {
                    return BOOL(1);
                }
                let proc_name = get_process_name_safe(pid);
                if !proc_name.eq_ignore_ascii_case(ctx.expected_stem) {
                    return BOOL(1);
                }
                let cls = get_window_class(hwnd);
                if cls.eq_ignore_ascii_case("CabinetWClass")
                    || cls.eq_ignore_ascii_case("ExploreWClass")
                    || is_shell_class(&cls)
                {
                    return BOOL(1);
                }
                if get_window_title(hwnd) == ctx.title || cls.starts_with("Zed") {
                    ctx.found.push(hwnd);
                }
            }
            BOOL(1)
        }

        let mut ctx = SearchCtx {
            title: window_title,
            expected_stem: expected_process_stem,
            my_pid: std::process::id(),
            found: Vec::new(),
        };

        // SAFETY: `ctx` lives on the stack for the entire synchronous EnumWindows call.
        unsafe {
            let _ = EnumWindows(
                Some(enum_cb),
                LPARAM((&mut ctx as *mut SearchCtx<'_>) as isize),
            );
        }
        ctx.found
    }

    pub fn try_focus_existing_settings_window(
        window_title: &str,
        expected_process_stem: &str,
    ) -> bool {
        let windows = find_existing_settings_windows(window_title, expected_process_stem);
        let Some(&hwnd) = windows.first() else {
            return false;
        };
        // SAFETY: `hwnd` is a verified visible Settings window owned by the same app profile;
        // ShowWindowAsync, PostMessageW, and SetForegroundWindow are non-blocking.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            }
            let _ = PostMessageW(Some(hwnd), WM_OP_FOCUS_SETTINGS, WPARAM(0), LPARAM(0));
            let _ = SetForegroundWindow(hwnd);
        }
        true
    }

    /// Gracefully closes any open GPUI Settings window belonging to this runtime profile by
    /// posting `WM_CLOSE` (allowing GPUI to run `on_window_closed`, flush config, and exit cleanly).
    pub fn close_existing_settings_window(window_title: &str, expected_process_stem: &str) -> bool {
        let windows = find_existing_settings_windows(window_title, expected_process_stem);
        if windows.is_empty() {
            return false;
        }
        for hwnd in windows {
            // SAFETY: Non-blocking WM_CLOSE to verified Settings window owned by our profile.
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE_MSG, WPARAM(0), LPARAM(0));
            }
        }
        true
    }

    fn find_current_process_settings_hwnd(window_title: &str) -> Option<HWND> {
        struct SelfSearchCtx<'a> {
            title: &'a str,
            my_pid: u32,
            found: Option<HWND>,
        }

        // SAFETY: Invoked synchronously by EnumWindows with a valid stack pointer to SelfSearchCtx.
        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` points to `SelfSearchCtx` alive on the caller's stack for EnumWindows.
            unsafe {
                let ctx = &mut *(lparam.0 as *mut SelfSearchCtx<'_>);
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid != ctx.my_pid {
                    return BOOL(1);
                }
                let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                if (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0 {
                    return BOOL(1);
                }
                let cls = get_window_class(hwnd);
                if is_shell_class(&cls) {
                    return BOOL(1);
                }
                if get_window_title(hwnd) == ctx.title || cls.starts_with("Zed") {
                    ctx.found = Some(hwnd);
                    return BOOL(0);
                }
            }
            BOOL(1)
        }

        let mut ctx = SelfSearchCtx {
            title: window_title,
            my_pid: std::process::id(),
            found: None,
        };

        // SAFETY: `ctx` lives on the stack for the entire synchronous EnumWindows call.
        unsafe {
            let _ = EnumWindows(
                Some(enum_cb),
                LPARAM((&mut ctx as *mut SelfSearchCtx<'_>) as isize),
            );
        }
        ctx.found
    }

    /// Toggles Always on Top (`HWND_TOPMOST` / `HWND_NOTOPMOST`) live on this process's
    /// Settings window without restarting or recreating the GPUI window.
    pub fn set_current_process_window_topmost(window_title: &str, topmost: bool) -> bool {
        let Some(hwnd) = find_current_process_settings_hwnd(window_title) else {
            return false;
        };
        let z_order = if topmost {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        // SAFETY: `hwnd` belongs to this process; SetWindowPos updates Z-order non-destructively.
        unsafe {
            SetWindowPos(
                hwnd,
                Some(z_order),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
            .is_ok()
        }
    }

    /// Captures this process's Settings window physical screen geometry when not minimized.
    /// Returns `None` if minimized (`IsIconic`) or if the HWND is not yet available.
    pub fn get_current_process_window_bounds(window_title: &str) -> Option<SavedWindowBounds> {
        let hwnd = find_current_process_settings_hwnd(window_title)?;
        // SAFETY: `hwnd` belongs to this process; reads current iconic/zoomed state and window rect.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                return None;
            }
            let maximized = IsZoomed(hwnd).as_bool();
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_err() {
                return None;
            }
            let width = rect.right.saturating_sub(rect.left);
            let height = rect.bottom.saturating_sub(rect.top);
            if width < 200 || height < 200 {
                return None;
            }
            Some(SavedWindowBounds {
                x: rect.left,
                y: rect.top,
                width: width as u32,
                height: height as u32,
                maximized,
            })
        }
    }

    /// Restores saved Settings window bounds, safely clamped inside the nearest connected
    /// display's work area (`MonitorFromRect(MONITOR_DEFAULTTONEAREST)`).
    pub fn restore_current_process_window_bounds(
        window_title: &str,
        bounds: SavedWindowBounds,
        min_w: u32,
        min_h: u32,
    ) -> bool {
        let Some(hwnd) = find_current_process_settings_hwnd(window_title) else {
            return false;
        };
        let target = RECT {
            left: bounds.x,
            top: bounds.y,
            right: bounds.x.saturating_add(bounds.width as i32),
            bottom: bounds.y.saturating_add(bounds.height as i32),
        };
        // SAFETY: `hwnd` belongs to this process; resolves nearest display work area and applies
        // clamped geometry via SetWindowPos without activating or changing Z-order.
        unsafe {
            let monitor = MonitorFromRect(&target, MONITOR_DEFAULTTONEAREST);
            let clamped = if !monitor.0.is_null() {
                let mut mi = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                    let work = WorkAreaRect {
                        left: mi.rcWork.left,
                        top: mi.rcWork.top,
                        right: mi.rcWork.right,
                        bottom: mi.rcWork.bottom,
                    };
                    super::clamp_window_bounds_to_work_area(bounds, min_w, min_h, work)
                } else {
                    bounds
                }
            } else {
                bounds
            };

            let ok = SetWindowPos(
                hwnd,
                None,
                clamped.x,
                clamped.y,
                clamped.width as i32,
                clamped.height as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .is_ok();
            if ok && clamped.maximized {
                let _ = ShowWindowAsync(hwnd, SW_MAXIMIZE);
            }
            ok
        }
    }

    pub fn acquire_settings_instance_guard(profile: &RuntimeProfile) -> Option<InstanceGuard> {
        match acquire_single_instance_guard(profile.settings_mutex()) {
            Some(guard) => Some(guard),
            None => {
                let _ = try_focus_existing_settings_window(
                    profile.window_title(),
                    profile.expected_process_stem(),
                );
                None
            }
        }
    }

    pub fn is_reduced_motion_enabled() -> bool {
        let mut animations_enabled = BOOL(1);
        // SAFETY: `animations_enabled` is a valid stack BOOL out-parameter for SPI_GETCLIENTAREAANIMATION.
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

    // =========================================================================
    // Controller Tracker (with 12s disconnected-slot backoff & hot-plug reset)
    // =========================================================================

    pub struct ControllerTracker {
        last_xinput: [XINPUT_GAMEPAD; 4],
        xinput_init: [bool; 4],
        xinput_next_probe: [Option<Instant>; 4],
        last_joy: [JOYINFOEX; 16],
        joy_init: [bool; 16],
        joy_next_probe: [Option<Instant>; 16],
    }

    impl Default for ControllerTracker {
        fn default() -> Self {
            Self::new()
        }
    }

    impl ControllerTracker {
        pub fn new() -> Self {
            Self {
                last_xinput: [XINPUT_GAMEPAD::default(); 4],
                xinput_init: [false; 4],
                xinput_next_probe: [None; 4],
                last_joy: [JOYINFOEX::default(); 16],
                joy_init: [false; 16],
                joy_next_probe: [None; 16],
            }
        }

        pub fn reset_backoff(&mut self) {
            self.xinput_next_probe = [None; 4];
            self.joy_next_probe = [None; 16];
        }

        pub fn has_controller_activity(&mut self, check_xinput: bool, check_dinput: bool) -> bool {
            let a = check_xinput && self.has_xinput_activity();
            let b = check_dinput && self.has_direct_input_activity();
            a || b
        }

        fn has_xinput_activity(&mut self) -> bool {
            const STICK_DELTA: i32 = 2500;
            const TRIGGER_DELTA: i32 = 20;
            let now = Instant::now();
            let mut active = false;

            for i in 0..4u32 {
                let idx = i as usize;
                if let Some(next) = self.xinput_next_probe[idx]
                    && now < next
                {
                    continue;
                }
                let mut state = XINPUT_STATE::default();
                // SAFETY: `state` is a valid zero-initialized XINPUT_STATE out-parameter for user index `i < 4`.
                let res = unsafe { XInputGetState(i, &mut state) };
                if res == 0 {
                    self.xinput_next_probe[idx] = None;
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
                    self.xinput_next_probe[idx] = Some(now + CONTROLLER_BACKOFF);
                }
            }
            active
        }

        fn has_direct_input_activity(&mut self) -> bool {
            const AXIS_DELTA: i64 = 2048;
            let now = Instant::now();
            let mut active = false;
            // SAFETY: joyGetNumDevs takes no parameters and returns the count of supported joystick slots.
            let max_devs = unsafe { joyGetNumDevs() }.min(16);
            let struct_size = size_of::<JOYINFOEX>() as u32;

            for i in 0..max_devs {
                let idx = i as usize;
                if let Some(next) = self.joy_next_probe[idx]
                    && now < next
                {
                    continue;
                }
                let mut cur = JOYINFOEX {
                    dwSize: struct_size,
                    dwFlags: JOY_RETURNALL,
                    ..Default::default()
                };
                // SAFETY: `cur` has `dwSize = size_of::<JOYINFOEX>()` and is a valid out-parameter.
                let res = unsafe { joyGetPosEx(i, &mut cur) };
                if res == 0 {
                    self.joy_next_probe[idx] = None;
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
                    self.joy_next_probe[idx] = Some(now + CONTROLLER_BACKOFF);
                }
            }
            active
        }
    }

    pub fn get_user_notification_state() -> i32 {
        // SAFETY: SHQueryUserNotificationState has no pointer preconditions.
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

    // =========================================================================
    // Registry Helpers (64 KB binary cap, ERROR_MORE_DATA safe enumeration)
    // =========================================================================

    fn read_reg_binary(root: HKEY, subkey: &str, value_name: &str) -> Option<Vec<u8>> {
        let sk = to_wide(subkey);
        let vn = to_wide(value_name);
        // SAFETY: `sk` and `vn` are valid NUL-terminated UTF-16 paths; `len` is capped at
        // `MAX_REG_BINARY_BYTES` (64 KB) prior to allocation, and `hkey` is always closed.
        unsafe {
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
            if res.is_err() || len == 0 || len > MAX_REG_BINARY_BYTES {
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
        let sk = to_wide(subkey);
        let vn = to_wide(value_name);
        // SAFETY: `sk` and `vn` are valid NUL-terminated UTF-16 strings; `data` stays live
        // across RegSetValueExW, and `hkey` is always closed.
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sk.as_ptr()), Some(0), KEY_SET_VALUE, &mut hkey).is_err()
            {
                return false;
            }
            let ok =
                RegSetValueExW(hkey, PCWSTR(vn.as_ptr()), Some(0), REG_BINARY, Some(data)).is_ok();
            let _ = RegCloseKey(hkey);
            ok
        }
    }

    fn read_reg_u64(hkey: HKEY, value_name: &str) -> Option<u64> {
        let vn = to_wide(value_name);
        // SAFETY: `hkey` is a valid open registry handle; `val` is an 8-byte stack buffer.
        unsafe {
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
                if res == ERROR_MORE_DATA {
                    idx += 1;
                    continue;
                }
                if res.is_err() {
                    break;
                }
                out.push(String::from_utf16_lossy(&name_buf[..name_len as usize]));
                idx += 1;
            }
        }
        out
    }

    // =========================================================================
    // Taskbar Auto-Hide: Fast StuckRects3 Read + Single-Flight Guarded Worker
    // =========================================================================

    #[derive(Debug, Clone)]
    enum TaskbarOp {
        Set(bool),
        EnsureHidden,
        ClearFlashesAndDismiss {
            flashing_hwnds: Vec<isize>,
        },
        CycleAutoHide {
            flashing_hwnds: Vec<isize>,
            clear_all_tabs: bool,
        },
    }

    struct TaskbarWorkerState {
        pending: Option<TaskbarOp>,
        in_flight: bool,
    }

    struct TaskbarWorker {
        state: Mutex<TaskbarWorkerState>,
        cv: Condvar,
    }

    static TASKBAR_WORKER: OnceLock<Arc<TaskbarWorker>> = OnceLock::new();

    fn enumerate_taskbar_hwnds() -> Vec<HWND> {
        // SAFETY: Invoked synchronously by EnumWindows with a valid stack pointer to Vec<HWND>.
        unsafe extern "system" fn collect_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` points to a valid `Vec<HWND>` owned by `enumerate_taskbar_hwnds`
            // for the synchronous duration of `EnumWindows`.
            unsafe {
                if !hwnd.0.is_null() {
                    let cls = get_window_class(hwnd);
                    if cls.eq_ignore_ascii_case("Shell_TrayWnd")
                        || cls.eq_ignore_ascii_case("Shell_SecondaryTrayWnd")
                    {
                        let list = &mut *(lparam.0 as *mut Vec<HWND>);
                        list.push(hwnd);
                    }
                }
            }
            BOOL(1)
        }

        let mut list: Vec<HWND> = Vec::with_capacity(4);
        // SAFETY: `list` remains pinned on the stack for the full synchronous `EnumWindows` call.
        unsafe {
            let _ = EnumWindows(
                Some(collect_cb),
                LPARAM((&mut list as *mut Vec<HWND>) as isize),
            );
        }
        list
    }

    fn is_shell_tray_responsive(tray_hwnd: HWND) -> bool {
        // SAFETY: `tray_hwnd` was returned by FindWindowW; IsHungAppWindow and SendMessageTimeoutW
        // (50ms bounded probe with SMTO_ABORTIFHUNG | SMTO_BLOCK) never block indefinitely.
        unsafe {
            if tray_hwnd.0.is_null() || IsHungAppWindow(tray_hwnd).as_bool() {
                return false;
            }
            let mut probe_result: usize = 0;
            let res = SendMessageTimeoutW(
                tray_hwnd,
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                50,
                Some(&mut probe_result),
            );
            res.0 != 0
        }
    }

    fn is_eligible_taskbar_tab_window(hwnd: HWND) -> bool {
        // SAFETY: Queries read-only window validity, visibility, class, style, and owner state.
        unsafe {
            if hwnd.0.is_null()
                || !IsWindow(Some(hwnd)).as_bool()
                || IsHungAppWindow(hwnd).as_bool()
                || !IsWindowVisible(hwnd).as_bool()
            {
                return false;
            }
            let cls = get_window_class(hwnd);
            if is_shell_class(&cls) {
                return false;
            }
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (ex_style & WS_EX_APPWINDOW.0) != 0 {
                return true;
            }
            if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
                return false;
            }
            !matches!(GetWindow(hwnd, GW_OWNER), Ok(owner) if !owner.0.is_null())
        }
    }

    fn collect_eligible_taskbar_tab_hwnds() -> Vec<HWND> {
        // SAFETY: Invoked synchronously by EnumWindows with a valid stack pointer to Vec<HWND>.
        unsafe extern "system" fn collect_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if is_eligible_taskbar_tab_window(hwnd) {
                // SAFETY: `lparam` points to `Vec<HWND>` pinned on caller's stack for EnumWindows.
                unsafe {
                    let list = &mut *(lparam.0 as *mut Vec<HWND>);
                    list.push(hwnd);
                }
            }
            BOOL(1)
        }

        let mut list: Vec<HWND> = Vec::with_capacity(16);
        // SAFETY: `list` remains pinned on the stack for the entire synchronous EnumWindows call.
        unsafe {
            let _ = EnumWindows(
                Some(collect_cb),
                LPARAM((&mut list as *mut Vec<HWND>) as isize),
            );
        }
        list
    }

    /// Clears persistent Windows 11 orange taskbar attention highlights without restoring or
    /// focusing any app window. `FlashWindowEx(FLASHW_STOP)` alone stops blinking while leaving
    /// the solid orange highlight active in Explorer's Taskband (which locks the auto-hide taskbar
    /// open). Re-registering the affected tab via COM `ITaskbarList::DeleteTab` -> `AddTab`
    /// atomically resets Explorer's attention counter while keeping pinned/open icons intact.
    fn reset_taskbar_tabs_via_com(raw_targets: &[isize], clear_all_if_empty: bool) {
        let class = to_wide("Shell_TrayWnd");
        // SAFETY: Verifies Shell_TrayWnd responds within 50ms before invoking Shell COM RPCs.
        let tray_ok = unsafe {
            FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null())
                .ok()
                .is_some_and(is_shell_tray_responsive)
        };
        if !tray_ok {
            return;
        }

        let mut seen: HashSet<isize> = HashSet::new();
        let mut work: Vec<(HWND, bool)> = Vec::new();

        for &raw in raw_targets {
            if raw == 0 {
                continue;
            }
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            // SAFETY: Validates HWND and optionally includes its taskbar-owning GW_OWNER window.
            unsafe {
                if !IsWindow(Some(hwnd)).as_bool() || IsHungAppWindow(hwnd).as_bool() {
                    continue;
                }
                let cls = get_window_class(hwnd);
                if !is_shell_class(&cls) && seen.insert(raw) {
                    let readd = is_eligible_taskbar_tab_window(hwnd);
                    work.push((hwnd, readd));
                }
                if let Ok(owner) = GetWindow(hwnd, GW_OWNER)
                    && !owner.0.is_null()
                    && IsWindow(Some(owner)).as_bool()
                    && !IsHungAppWindow(owner).as_bool()
                {
                    let owner_raw = owner.0 as isize;
                    if seen.insert(owner_raw) {
                        let owner_readd = is_eligible_taskbar_tab_window(owner);
                        work.push((owner, owner_readd));
                    }
                }
            }
        }

        if work.is_empty() && clear_all_if_empty {
            for hwnd in collect_eligible_taskbar_tab_hwnds() {
                if seen.insert(hwnd.0 as isize) {
                    work.push((hwnd, true));
                }
            }
        }

        if work.is_empty() {
            return;
        }

        // SAFETY: Runs exclusively on `taskbar-worker` (STA COM initialized); Shell_TrayWnd was
        // verified responsive above. DeleteTab clears Explorer's orange attention flag and AddTab
        // immediately restores eligible visible/minimized tabs in their clean non-flashing state.
        unsafe {
            let Ok(taskbar) =
                CoCreateInstance::<_, ITaskbarList>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            else {
                return;
            };
            if taskbar.HrInit().is_err() {
                return;
            }

            for &(hwnd, _) in &work {
                stop_window_flash(hwnd);
                let _ = taskbar.DeleteTab(hwnd);
            }

            std::thread::sleep(Duration::from_millis(35));

            for &(hwnd, should_readd) in &work {
                if should_readd && IsWindow(Some(hwnd)).as_bool() && IsWindowVisible(hwnd).as_bool()
                {
                    let _ = taskbar.AddTab(hwnd);
                }
            }
        }
    }

    fn query_explorer_runtime_autohide(tray_hwnd: HWND) -> Option<bool> {
        if !is_shell_tray_responsive(tray_hwnd) {
            return None;
        }
        // SAFETY: `tray_hwnd` responded to a 50ms WM_NULL probe; APPBARDATA is zero-initialized
        // with exact `cbSize` before querying ABM_GETSTATE.
        unsafe {
            let mut abd = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                hWnd: tray_hwnd,
                ..Default::default()
            };
            let state = SHAppBarMessage(ABM_GETSTATE, &mut abd);
            Some((state & (ABS_AUTOHIDE as usize)) != 0)
        }
    }

    fn apply_taskbar_appbar_state(enable: bool) {
        let class = to_wide("Shell_TrayWnd");
        // SAFETY: `class` is NUL-terminated UTF-16; SHAppBarMessage is invoked ONLY after
        // verifying Explorer's Shell_TrayWnd is alive and responded to a 50ms WM_NULL probe.
        unsafe {
            if let Ok(tray_hwnd) = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null())
                && is_shell_tray_responsive(tray_hwnd)
            {
                let mut abd = APPBARDATA {
                    cbSize: size_of::<APPBARDATA>() as u32,
                    hWnd: tray_hwnd,
                    lParam: LPARAM(if enable { ABS_AUTOHIDE as isize } else { 0 }),
                    ..Default::default()
                };
                let _ = SHAppBarMessage(ABM_SETSTATE, &mut abd);
            }
        }
    }

    fn write_stuck_rects_autohide_bit(enable: bool) {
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

    fn ensure_explorer_autohide_synced() {
        if !get_taskbar_auto_hide() {
            return;
        }
        let class = to_wide("Shell_TrayWnd");
        // SAFETY: `class` is NUL-terminated UTF-16; only queries responsive Shell_TrayWnd.
        let live = unsafe {
            FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null())
                .ok()
                .and_then(query_explorer_runtime_autohide)
        };
        if live == Some(false) {
            // Explorer lost ABS_AUTOHIDE in memory (e.g. after sleep/wake or Explorer restart);
            // restoring it transitions 0 -> ABS_AUTOHIDE cleanly with zero toggle flicker.
            apply_taskbar_appbar_state(true);
        }
    }

    fn cycle_stuck_taskbar_autohide(flashing_hwnds: &[isize], clear_all_tabs: bool) {
        if !get_taskbar_auto_hide() {
            return;
        }
        let probe = probe_taskbar();
        if !probe.any_popped_up || probe.cursor_over_taskbar || probe.shell_flyout_foreground {
            return;
        }

        // First clear any persistent orange taskbar attention badge via ITaskbarList so Explorer's
        // auto-hide state machine is no longer locked open by a flashing app (Steam/Discord/etc.).
        reset_taskbar_tabs_via_com(flashing_hwnds, clear_all_tabs);
        post_taskbar_dismiss_messages();
        std::thread::sleep(Duration::from_millis(160));

        // If clearing the orange badge already let Windows tuck the taskbar away, skip the cycle.
        let after_reset = probe_taskbar();
        if !after_reset.any_popped_up
            || after_reset.cursor_over_taskbar
            || after_reset.shell_flyout_foreground
        {
            ensure_explorer_autohide_synced();
            return;
        }

        let class = to_wide("Shell_TrayWnd");
        // SAFETY: `class` is NUL-terminated UTF-16; probes responsive Shell_TrayWnd before cycling.
        let tray_hwnd = unsafe {
            match FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) {
                Ok(h) if is_shell_tray_responsive(h) => h,
                _ => return,
            }
        };

        if query_explorer_runtime_autohide(tray_hwnd) == Some(false) {
            apply_taskbar_appbar_state(true);
        } else {
            // Windows 11 Explorer ignores ABM_SETSTATE(ABS_AUTOHIDE) when ABS_AUTOHIDE is already
            // set; briefly cycling false -> true resets Explorer's stuck unhidden state machine
            // without ever calling ShowWindow(SW_HIDE) or restarting explorer.exe.
            apply_taskbar_appbar_state(false);
            std::thread::sleep(Duration::from_millis(120));
            apply_taskbar_appbar_state(true);
            write_stuck_rects_autohide_bit(true);
        }
        post_taskbar_dismiss_messages();
    }

    fn taskbar_worker() -> &'static Arc<TaskbarWorker> {
        TASKBAR_WORKER.get_or_init(|| {
            let worker = Arc::new(TaskbarWorker {
                state: Mutex::new(TaskbarWorkerState {
                    pending: None,
                    in_flight: false,
                }),
                cv: Condvar::new(),
            });
            let bg = Arc::clone(&worker);
            let _ = std::thread::Builder::new()
                .name("taskbar-worker".to_string())
                .spawn(move || {
                    // SAFETY: Dedicated persistent STA COM thread for ITaskbarList & SHAppBarMessage.
                    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                    loop {
                        let op = {
                            let mut guard = bg.state.lock().unwrap_or_else(|e| e.into_inner());
                            while guard.pending.is_none() {
                                guard.in_flight = false;
                                bg.cv.notify_all();
                                guard = bg.cv.wait(guard).unwrap_or_else(|e| e.into_inner());
                            }
                            guard.in_flight = true;
                            guard.pending.take()
                        };
                        if let Some(op) = op {
                            match op {
                                TaskbarOp::Set(enable) => apply_taskbar_appbar_state(enable),
                                TaskbarOp::EnsureHidden => ensure_explorer_autohide_synced(),
                                TaskbarOp::ClearFlashesAndDismiss { flashing_hwnds } => {
                                    if !flashing_hwnds.is_empty() {
                                        reset_taskbar_tabs_via_com(&flashing_hwnds, false);
                                    }
                                    ensure_explorer_autohide_synced();
                                    post_taskbar_dismiss_messages();
                                }
                                TaskbarOp::CycleAutoHide {
                                    flashing_hwnds,
                                    clear_all_tabs,
                                } => {
                                    cycle_stuck_taskbar_autohide(&flashing_hwnds, clear_all_tabs);
                                }
                            }
                        }
                    }
                });
            worker
        })
    }

    /// Reads Windows taskbar auto-hide bit directly from `HKCU\...\StuckRects3\Settings` byte 8
    /// (< 50 microseconds, zero Explorer IPC).
    pub fn get_taskbar_auto_hide() -> bool {
        if let Some(bytes) = read_reg_binary(HKEY_CURRENT_USER, STUCK_RECTS_SUBKEY, "Settings")
            && bytes.len() > 8
        {
            return (bytes[8] & 0x01) != 0;
        }
        false
    }

    /// Updates `StuckRects3` byte 8 immediately and submits a non-blocking single-flight
    /// `SHAppBarMessage(ABM_SETSTATE)` request to `taskbar-worker`.
    pub fn set_taskbar_auto_hide(enable: bool) {
        write_stuck_rects_autohide_bit(enable);

        let worker = taskbar_worker();
        if let Ok(mut guard) = worker.state.lock() {
            guard.pending = Some(TaskbarOp::Set(enable));
            worker.cv.notify_one();
        }
    }

    /// Enqueues a single-flight auto-hide drift check on `taskbar-worker` without overriding
    /// a pending explicit `Set(bool)`, `ClearFlashesAndDismiss`, or `CycleAutoHide` request.
    pub fn ensure_taskbar_autohide_hidden() {
        let worker = taskbar_worker();
        if let Ok(mut guard) = worker.state.lock()
            && guard.pending.is_none()
        {
            guard.pending = Some(TaskbarOp::EnsureHidden);
            worker.cv.notify_one();
        }
    }

    /// Enqueues targeted `ITaskbarList` orange-badge reset + taskbar dismissal on `taskbar-worker`
    /// without overriding an explicit `Set(bool)` toggle or pending Stage-2 `CycleAutoHide`.
    fn enqueue_clear_flashes_and_dismiss(flashing_hwnds: Vec<isize>) {
        let worker = taskbar_worker();
        if let Ok(mut guard) = worker.state.lock() {
            match &mut guard.pending {
                Some(TaskbarOp::Set(_)) => {}
                Some(TaskbarOp::CycleAutoHide {
                    flashing_hwnds: existing,
                    ..
                }) => {
                    existing.extend(flashing_hwnds);
                }
                Some(TaskbarOp::ClearFlashesAndDismiss {
                    flashing_hwnds: existing,
                }) => {
                    existing.extend(flashing_hwnds);
                }
                Some(TaskbarOp::EnsureHidden) | None => {
                    guard.pending = Some(TaskbarOp::ClearFlashesAndDismiss { flashing_hwnds });
                    worker.cv.notify_one();
                }
            }
        }
    }

    /// Enqueues a verified Stage-2 Explorer auto-hide cycle (preceded by `ITaskbarList` tab reset)
    /// on `taskbar-worker` without overriding a pending explicit `Set(bool)` toggle.
    fn enqueue_stuck_taskbar_cycle(flashing_hwnds: Vec<isize>, clear_all_tabs: bool) {
        let worker = taskbar_worker();
        if let Ok(mut guard) = worker.state.lock()
            && !matches!(guard.pending, Some(TaskbarOp::Set(_)))
        {
            let mut merged = flashing_hwnds;
            if let Some(
                TaskbarOp::ClearFlashesAndDismiss {
                    flashing_hwnds: prev,
                }
                | TaskbarOp::CycleAutoHide {
                    flashing_hwnds: prev,
                    ..
                },
            ) = guard.pending.take()
            {
                merged.extend(prev);
            }
            guard.pending = Some(TaskbarOp::CycleAutoHide {
                flashing_hwnds: merged,
                clear_all_tabs,
            });
            worker.cv.notify_one();
        }
    }

    /// Pure in-memory multi-monitor Win32 probe inspecting `Shell_TrayWnd` and all
    /// `Shell_SecondaryTrayWnd` windows, mouse cursor proximity, and foreground shell flyouts.
    /// Zero disk or registry writes and zero Explorer IPC.
    pub fn probe_taskbar() -> TaskbarProbe {
        let mut probe = TaskbarProbe::default();
        let mut cursor = POINT::default();
        // SAFETY: `cursor` is a valid stack POINT filled by GetCursorPos.
        let has_cursor = unsafe { GetCursorPos(&mut cursor).is_ok() };

        for tray_hwnd in enumerate_taskbar_hwnds() {
            // SAFETY: Inspects taskbar window visibility, bounding rect, and monitor bounds in-memory.
            unsafe {
                if !IsWindowVisible(tray_hwnd).as_bool() {
                    continue;
                }
                let mut tb = RECT::default();
                if GetWindowRect(tray_hwnd, &mut tb).is_err() {
                    continue;
                }
                let monitor = MonitorFromWindow(tray_hwnd, MONITOR_DEFAULTTONEAREST);
                if monitor.0.is_null() {
                    continue;
                }
                let mut mi = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if !GetMonitorInfoW(monitor, &mut mi).as_bool() {
                    continue;
                }
                if super::is_taskbar_rect_popped_up(
                    tb.left,
                    tb.top,
                    tb.right,
                    tb.bottom,
                    mi.rcMonitor.left,
                    mi.rcMonitor.top,
                    mi.rcMonitor.right,
                    mi.rcMonitor.bottom,
                ) {
                    probe.any_popped_up = true;
                    if has_cursor
                        && cursor.x >= tb.left.saturating_sub(TASKBAR_CURSOR_PADDING_PX)
                        && cursor.x <= tb.right.saturating_add(TASKBAR_CURSOR_PADDING_PX)
                        && cursor.y >= tb.top.saturating_sub(TASKBAR_CURSOR_PADDING_PX)
                        && cursor.y <= tb.bottom.saturating_add(TASKBAR_CURSOR_PADDING_PX)
                    {
                        probe.cursor_over_taskbar = true;
                    }
                }
            }
        }

        // SAFETY: Reads the current foreground window class name without modifying window state.
        let fg = unsafe { GetForegroundWindow() };
        if !fg.0.is_null() {
            let fg_cls = get_window_class(fg);
            if fg_cls.eq_ignore_ascii_case("Shell_TrayWnd")
                || fg_cls.eq_ignore_ascii_case("Shell_SecondaryTrayWnd")
            {
                probe.taskbar_foreground = true;
            } else if TASKBAR_FLYOUT_CLASSES
                .iter()
                .any(|c| fg_cls.eq_ignore_ascii_case(c))
            {
                probe.shell_flyout_foreground = true;
            }
        }

        probe
    }

    /// Pure in-memory Win32 geometry probe returning `true` when any auto-hidden Windows taskbar
    /// (`Shell_TrayWnd` or `Shell_SecondaryTrayWnd`) is currently popped up.
    pub fn is_taskbar_popped_up() -> bool {
        probe_taskbar().any_popped_up
    }

    pub(crate) fn flush_taskbar_worker(timeout: Duration) {
        if let Some(worker) = TASKBAR_WORKER.get() {
            let deadline = Instant::now() + timeout;
            let mut guard = worker.state.lock().unwrap_or_else(|e| e.into_inner());
            while guard.pending.is_some() || guard.in_flight {
                let rem = deadline.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    break;
                }
                let (g, res) = worker
                    .cv
                    .wait_timeout(guard, rem)
                    .unwrap_or_else(|e| e.into_inner());
                guard = g;
                if res.timed_out() {
                    break;
                }
            }
        }
    }

    // =========================================================================
    // Bounded (pid, creation_filetime) Process-Name & Path Cache
    // =========================================================================

    type ProcCacheMap = HashMap<u32, (u64, String, Option<String>)>;
    static PROC_CACHE: OnceLock<Mutex<ProcCacheMap>> = OnceLock::new();

    fn get_process_stem_and_path(pid: u32) -> (String, Option<String>) {
        if pid == 0 {
            return ("System".to_string(), None);
        }
        let cache = PROC_CACHE.get_or_init(|| Mutex::new(HashMap::with_capacity(128)));

        // SAFETY: Opens process with limited query rights, queries creation time and image path
        // into stack buffers, and unconditionally closes `handle`.
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut creation = FILETIME::default();
                let mut exit = FILETIME::default();
                let mut kernel = FILETIME::default();
                let mut user = FILETIME::default();
                let creation_key =
                    if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user)
                        .is_ok()
                    {
                        ((creation.dwHighDateTime as u64) << 32) | (creation.dwLowDateTime as u64)
                    } else {
                        0
                    };

                if creation_key != 0
                    && let Ok(guard) = cache.lock()
                    && let Some((cached_ct, stem, full)) = guard.get(&pid)
                    && *cached_ct == creation_key
                {
                    let _ = CloseHandle(handle);
                    return (stem.clone(), full.clone());
                }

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
                    let stem = Path::new(&full)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("pid:{pid}"));
                    if creation_key != 0
                        && let Ok(mut guard) = cache.lock()
                    {
                        if guard.len() >= PROC_CACHE_MAX_ENTRIES {
                            guard.clear();
                        }
                        guard.insert(pid, (creation_key, stem.clone(), Some(full.clone())));
                    }
                    return (stem, Some(full));
                }
            }
        }
        (format!("pid:{pid}"), None)
    }

    pub(crate) fn get_process_name_safe(pid: u32) -> String {
        get_process_stem_and_path(pid).0
    }

    pub(crate) fn get_running_process_names() -> HashSet<String> {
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
                        let clean = clean_process_name(&raw);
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

    // =========================================================================
    // Dedicated `wasapi-mta` Thread with IMMNotificationClient + 1s Circuit Breaker
    // =========================================================================

    static AUDIO_DEGRADED: AtomicBool = AtomicBool::new(false);

    #[implement(IMMNotificationClient)]
    struct EndpointNotifyClient {
        dirty: Arc<AtomicBool>,
    }

    impl IMMNotificationClient_Impl for EndpointNotifyClient_Impl {
        fn OnDeviceStateChanged(
            &self,
            _pwstrdeviceid: &PCWSTR,
            _dwnewstate: DEVICE_STATE,
        ) -> windows::core::Result<()> {
            self.dirty.store(true, Ordering::Release);
            Ok(())
        }

        fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
            self.dirty.store(true, Ordering::Release);
            Ok(())
        }

        fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
            self.dirty.store(true, Ordering::Release);
            Ok(())
        }

        fn OnDefaultDeviceChanged(
            &self,
            _flow: EDataFlow,
            _role: ERole,
            _pwstrdefaultdeviceid: &PCWSTR,
        ) -> windows::core::Result<()> {
            self.dirty.store(true, Ordering::Release);
            Ok(())
        }

        fn OnPropertyValueChanged(
            &self,
            _pwstrdeviceid: &PCWSTR,
            _key: &PROPERTYKEY,
        ) -> windows::core::Result<()> {
            self.dirty.store(true, Ordering::Release);
            Ok(())
        }
    }

    type WasapiReq = mpsc::SyncSender<Vec<ActiveAudioSessionInfo>>;
    static WASAPI_TX: OnceLock<mpsc::SyncSender<WasapiReq>> = OnceLock::new();

    fn wasapi_worker_loop(rx: mpsc::Receiver<WasapiReq>) {
        // SAFETY: Dedicated MTA COM thread; initializes COM once and owns all WASAPI interfaces
        // exclusively on this thread, dropping them prior to CoUninitialize on exit.
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr.is_ok();

            let dirty = Arc::new(AtomicBool::new(true));
            let mut enumerator: Option<IMMDeviceEnumerator> = None;
            let mut notify_client: Option<IMMNotificationClient> = None;
            // Cache IAudioSessionManager2 handles per endpoint so we never repeatedly call
            // IMMDevice::Activate on every probe (avoiding RPC/COM churn into audiosrv/audiodg
            // that can cause crackle on low-latency USB DACs and Discord voice streams).
            let mut cached_managers: Vec<IAudioSessionManager2> = Vec::new();

            while let Ok(reply_tx) = rx.recv() {
                if enumerator.is_none()
                    && let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(
                        &MMDeviceEnumerator,
                        None,
                        CLSCTX_ALL,
                    )
                {
                    let client: IMMNotificationClient = EndpointNotifyClient {
                        dirty: Arc::clone(&dirty),
                    }
                    .into();
                    let _ = en.RegisterEndpointNotificationCallback(&client);
                    notify_client = Some(client);
                    enumerator = Some(en);
                    dirty.store(true, Ordering::Release);
                }

                let mut sessions = Vec::new();
                if let Some(ref en) = enumerator {
                    if dirty.swap(false, Ordering::AcqRel) {
                        cached_managers.clear();
                        match en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                            Ok(coll) => {
                                let count = coll.GetCount().unwrap_or(0);
                                for d in 0..count {
                                    if let Ok(dev) = coll.Item(d)
                                        && let Ok(mgr) =
                                            dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                                    {
                                        cached_managers.push(mgr);
                                    }
                                }
                            }
                            Err(_) => {
                                // Audio service may have restarted; drop enumerator and recreate next poll.
                                if let Some(ref client) = notify_client {
                                    let _ = en.UnregisterEndpointNotificationCallback(client);
                                }
                                notify_client = None;
                                enumerator = None;
                                dirty.store(true, Ordering::Release);
                                let _ = reply_tx.try_send(sessions);
                                continue;
                            }
                        }
                    }

                    let mut endpoint_error = false;
                    for mgr in &cached_managers {
                        let Ok(session_enum) = mgr.GetSessionEnumerator() else {
                            endpoint_error = true;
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

                            sessions.push(ActiveAudioSessionInfo {
                                process_id: pid,
                                process_name: get_process_name_safe(pid),
                                peak,
                                is_system_sounds: is_sys,
                            });
                        }
                    }
                    if endpoint_error {
                        dirty.store(true, Ordering::Release);
                    }
                }

                let _ = reply_tx.try_send(sessions);
            }

            cached_managers.clear();
            if let (Some(en), Some(client)) = (enumerator.take(), notify_client.take()) {
                let _ = en.UnregisterEndpointNotificationCallback(&client);
            }
            if should_uninit {
                CoUninitialize();
            }
        }
    }

    fn ensure_wasapi_channel() -> &'static mpsc::SyncSender<WasapiReq> {
        WASAPI_TX.get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<WasapiReq>(1);
            let _ = std::thread::Builder::new()
                .name("wasapi-mta".to_string())
                .spawn(move || wasapi_worker_loop(rx));
            tx
        })
    }

    pub fn get_active_audio_sessions() -> Vec<ActiveAudioSessionInfo> {
        let tx = ensure_wasapi_channel();
        let (reply_tx, reply_rx) = mpsc::sync_channel::<Vec<ActiveAudioSessionInfo>>(1);
        if tx.try_send(reply_tx).is_err() {
            AUDIO_DEGRADED.store(true, Ordering::Release);
            return Vec::new();
        }
        match reply_rx.recv_timeout(WASAPI_TIMEOUT) {
            Ok(sessions) => {
                AUDIO_DEGRADED.store(false, Ordering::Release);
                sessions
            }
            Err(_) => {
                AUDIO_DEGRADED.store(true, Ordering::Release);
                Vec::new()
            }
        }
    }

    pub fn is_audio_degraded() -> bool {
        AUDIO_DEGRADED.load(Ordering::Acquire)
    }

    // =========================================================================
    // ConsentStore Webcam & Microphone (5s TTL cache + ERROR_MORE_DATA safe)
    // =========================================================================

    #[derive(Clone)]
    struct ConsentEntry {
        is_non_packaged: bool,
        name: String,
    }

    struct ConsentCache {
        webcam: Option<(Instant, Vec<ConsentEntry>)>,
        microphone: Option<(Instant, Vec<ConsentEntry>)>,
    }

    static CONSENT_CACHE: OnceLock<Mutex<ConsentCache>> = OnceLock::new();

    fn is_consent_key_active(hkey: HKEY) -> bool {
        match (
            read_reg_u64(hkey, "LastUsedTimeStart"),
            read_reg_u64(hkey, "LastUsedTimeStop"),
        ) {
            (Some(start), Some(stop)) => start > 0 && stop == 0,
            _ => false,
        }
    }

    fn scan_consent_store_raw(capability: &str) -> Vec<ConsentEntry> {
        let mut active = Vec::new();
        let subkey_path = format!(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{capability}"
        );
        let sk = to_wide(&subkey_path);
        // SAFETY: Opens HKCU ConsentStore keys read-only using NUL-terminated UTF-16 paths and
        // closes every opened HKEY handle before returning.
        unsafe {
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
                    if RegOpenKeyExW(
                        base_key,
                        PCWSTR(np_w.as_ptr()),
                        Some(0),
                        KEY_READ,
                        &mut np_key,
                    )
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
                                if is_active {
                                    let exe_raw = np_name.rsplit('#').next().unwrap_or(&np_name);
                                    let exe = clean_process_name(exe_raw);
                                    if !exe.is_empty() {
                                        active.push(ConsentEntry {
                                            is_non_packaged: true,
                                            name: exe,
                                        });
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
                        if is_active {
                            active.push(ConsentEntry {
                                is_non_packaged: false,
                                name,
                            });
                        }
                    }
                }
            }
            let _ = RegCloseKey(base_key);
        }
        active
    }

    fn get_cached_consent_entries(capability: &str) -> Vec<ConsentEntry> {
        let cache = CONSENT_CACHE.get_or_init(|| {
            Mutex::new(ConsentCache {
                webcam: None,
                microphone: None,
            })
        });
        let now = Instant::now();
        if let Ok(guard) = cache.lock() {
            let slot = if capability == "webcam" {
                &guard.webcam
            } else {
                &guard.microphone
            };
            if let Some((ts, ref entries)) = *slot
                && now.saturating_duration_since(ts) < CONSENT_CACHE_TTL
            {
                return entries.clone();
            }
        }
        let fresh = scan_consent_store_raw(capability);
        if let Ok(mut guard) = cache.lock() {
            if capability == "webcam" {
                guard.webcam = Some((now, fresh.clone()));
            } else {
                guard.microphone = Some((now, fresh.clone()));
            }
        }
        fresh
    }

    pub(crate) fn get_active_consent_store_apps(
        capability: &str,
        ignore_procs: &[String],
        running_cache: &mut Option<HashSet<String>>,
    ) -> Vec<String> {
        let entries = get_cached_consent_entries(capability);
        let mut active = Vec::new();
        for entry in entries {
            if entry.is_non_packaged {
                if name_in_list(&entry.name, ignore_procs) {
                    continue;
                }
                if running_cache.is_none() {
                    *running_cache = Some(get_running_process_names());
                }
                if let Some(ref set) = *running_cache
                    && set.contains(&entry.name.to_lowercase())
                {
                    active.push(entry.name);
                }
            } else {
                let lower_name = entry.name.to_lowercase();
                let ignored = ignore_procs.iter().any(|ign| {
                    let ign = ign.trim();
                    !ign.is_empty() && lower_name.contains(&ign.to_lowercase())
                });
                if !ignored {
                    active.push(entry.name);
                }
            }
        }
        active
    }

    pub fn is_webcam_active() -> bool {
        let mut cache = None;
        !get_active_consent_store_apps("webcam", &[], &mut cache).is_empty()
    }

    pub fn is_microphone_active(ignore_procs: &[String]) -> bool {
        let mut cache = None;
        !get_active_consent_store_apps("microphone", ignore_procs, &mut cache).is_empty()
    }

    // =========================================================================
    // Window Inspection, UWP Child Resolution, and Live Running Tasks
    // =========================================================================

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

    /// Resolves the true hosted UWP child process PID when `hwnd` belongs to `ApplicationFrameHost`.
    fn resolve_uwp_child_pid(hwnd: HWND, host_pid: u32) -> u32 {
        struct ChildCtx {
            host_pid: u32,
            child_pid: u32,
        }
        unsafe extern "system" fn child_cb(child: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` points to stack `ChildCtx` alive for the synchronous EnumChildWindows call.
            let ctx = unsafe { &mut *(lparam.0 as *mut ChildCtx) };
            let mut pid = 0u32;
            // SAFETY: Queries the process ID owning `child`.
            unsafe {
                GetWindowThreadProcessId(child, Some(&mut pid));
            }
            if pid != 0 && pid != ctx.host_pid {
                ctx.child_pid = pid;
                return BOOL(0);
            }
            BOOL(1)
        }

        let mut ctx = ChildCtx {
            host_pid,
            child_pid: host_pid,
        };
        // SAFETY: `ctx` outlives synchronous EnumChildWindows and is exclusively mutated by `child_cb`.
        unsafe {
            let _ = EnumChildWindows(
                Some(hwnd),
                Some(child_cb),
                LPARAM((&mut ctx as *mut ChildCtx) as isize),
            );
        }
        ctx.child_pid
    }

    fn resolve_window_pid_and_proc(hwnd: HWND, cls: &str) -> (u32, String, Option<String>) {
        let mut pid = 0u32;
        // SAFETY: Standard Win32 PID query on `hwnd`.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        let (stem, path) = get_process_stem_and_path(pid);
        if stem.eq_ignore_ascii_case("ApplicationFrameHost")
            || cls.eq_ignore_ascii_case("ApplicationFrameWindow")
        {
            let real_pid = resolve_uwp_child_pid(hwnd, pid);
            if real_pid != pid {
                let (real_stem, real_path) = get_process_stem_and_path(real_pid);
                return (real_pid, real_stem, real_path);
            }
        }
        (pid, stem, path)
    }

    pub fn get_foreground_window_info() -> Option<ForegroundInfo> {
        // SAFETY: Standard Win32 foreground window inspection guarded by `!IsHungAppWindow`.
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() || IsHungAppWindow(hwnd).as_bool() {
                return None;
            }
            let cls = get_window_class(hwnd);
            let title = get_window_title(hwnd);
            let (pid, process_name, _) = resolve_window_pid_and_proc(hwnd, &cls);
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
                process_name,
                class_name: cls,
                title,
                is_fullscreen,
            })
        }
    }

    pub fn get_visible_app_windows() -> Vec<WindowItemInfo> {
        let mut list: Vec<WindowItemInfo> = Vec::new();
        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` carries a valid `&mut Vec<WindowItemInfo>` alive for synchronous EnumWindows.
            let list = unsafe { &mut *(lparam.0 as *mut Vec<WindowItemInfo>) };
            // SAFETY: Standard Win32 visibility, hung check, style, rect, and title inspection on `hwnd`.
            unsafe {
                if !IsWindowVisible(hwnd).as_bool()
                    || IsIconic(hwnd).as_bool()
                    || IsHungAppWindow(hwnd).as_bool()
                {
                    return BOOL(1);
                }
                let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                if (ex_style & WS_EX_TOOLWINDOW.0) != 0 || (ex_style & WS_EX_NOACTIVATE.0) != 0 {
                    return BOOL(1);
                }
                let is_app_window = (ex_style & WS_EX_APPWINDOW.0) != 0;
                if let Ok(owner) = GetWindow(hwnd, GW_OWNER)
                    && !owner.0.is_null()
                    && !is_app_window
                    && IsWindowVisible(owner).as_bool()
                {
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
                    || (rect.right - rect.left) <= 10
                    || (rect.bottom - rect.top) <= 10
                {
                    return BOOL(1);
                }
                let (pid, process_name, _) = resolve_window_pid_and_proc(hwnd, &cls);
                list.push(WindowItemInfo {
                    handle: hwnd.0 as isize,
                    process_id: pid,
                    process_name,
                    class_name: cls,
                    title,
                });
            }
            BOOL(1)
        }
        // SAFETY: `list` outlives the synchronous EnumWindows call and is exclusively mutated by `enum_cb`.
        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM(&mut list as *mut _ as isize));
        }
        list
    }

    pub(crate) fn find_visible_window_title_matching(patterns: &[String]) -> Option<String> {
        if patterns.is_empty() {
            return None;
        }
        struct SearchState<'a> {
            patterns: &'a [String],
            matched: Option<String>,
        }
        unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` points to stack `SearchState` alive for the synchronous EnumWindows call.
            let state = unsafe { &mut *(lparam.0 as *mut SearchState<'_>) };
            // SAFETY: Standard Win32 visibility/hung/title queries on `hwnd`.
            unsafe {
                if !IsWindowVisible(hwnd).as_bool()
                    || IsIconic(hwnd).as_bool()
                    || IsHungAppWindow(hwnd).as_bool()
                    || is_window_cloaked(hwnd)
                {
                    return BOOL(1);
                }
                let title = get_window_title(hwnd);
                if title_matches_any(&title, state.patterns) {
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
        // SAFETY: `state` outlives synchronous EnumWindows and is exclusively mutated by `cb`.
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut state as *mut _ as isize));
        }
        state.matched
    }

    fn is_noise_process(stem: &str) -> bool {
        let lower = stem.to_lowercase();
        if lower.is_empty() || lower.starts_with("pid:") {
            return true;
        }
        NOISE_PROCESSES.iter().any(|n| *n == lower)
    }

    fn is_windows_system_binary(path: &str) -> bool {
        let lower = path.to_lowercase();
        lower.contains("\\windows\\system32\\")
            || lower.contains("\\windows\\syswow64\\")
            || lower.contains("\\windows\\immersivecontrolpanel\\")
    }

    /// Enumerates live user-facing applications by merging visible top-level windows (with UWP
    /// ApplicationFrameHost child `.exe` resolution), active WASAPI audio sessions, and running
    /// desktop user processes, deduplicated case-insensitively with visible & audio tasks first.
    pub fn enumerate_running_tasks(
        audio_sessions: &[ActiveAudioSessionInfo],
    ) -> Vec<RunningTaskInfo> {
        let mut map: HashMap<String, RunningTaskInfo> = HashMap::new();

        // 1. Visible app windows (already resolves ApplicationFrameHost child processes)
        for w in get_visible_app_windows() {
            if is_noise_process(&w.process_name) {
                continue;
            }
            let key = w.process_name.to_lowercase();
            let (_, exe_path) = get_process_stem_and_path(w.process_id);
            map.entry(key)
                .and_modify(|entry| {
                    entry.is_visible = true;
                    if entry.display_title.is_empty() && !w.title.is_empty() {
                        entry.display_title = w.title.clone();
                    }
                    if entry.exe_path.is_none() {
                        entry.exe_path = exe_path.clone();
                    }
                })
                .or_insert_with(|| RunningTaskInfo {
                    process_name: w.process_name,
                    display_title: w.title,
                    pid: w.process_id,
                    is_playing_audio: false,
                    is_visible: true,
                    exe_path,
                });
        }

        // 2. Active non-system audio sessions
        for s in audio_sessions {
            if s.is_system_sounds || s.peak <= 0.0 || is_noise_process(&s.process_name) {
                continue;
            }
            let key = s.process_name.to_lowercase();
            let (_, exe_path) = get_process_stem_and_path(s.process_id);
            map.entry(key)
                .and_modify(|entry| {
                    entry.is_playing_audio = true;
                    if entry.exe_path.is_none() {
                        entry.exe_path = exe_path.clone();
                    }
                })
                .or_insert_with(|| RunningTaskInfo {
                    process_name: s.process_name.clone(),
                    display_title: String::new(),
                    pid: s.process_id,
                    is_playing_audio: true,
                    is_visible: false,
                    exe_path,
                });
        }

        // 3. Running desktop user processes via ToolHelp snapshot
        // SAFETY: `PROCESSENTRY32W` is a POD C struct valid when zeroed with `dwSize` set,
        // and the snapshot HANDLE is closed before returning.
        unsafe {
            if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                let mut entry: PROCESSENTRY32W = zeroed();
                entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
                if Process32FirstW(snap, &mut entry).is_ok() {
                    loop {
                        let pid = entry.th32ProcessID;
                        if pid > 4 {
                            let raw = from_wide_slice(&entry.szExeFile);
                            let stem = clean_process_name(&raw);
                            if !is_noise_process(&stem) {
                                let key = stem.to_lowercase();
                                if let std::collections::hash_map::Entry::Vacant(slot) =
                                    map.entry(key)
                                {
                                    let (_, exe_path) = get_process_stem_and_path(pid);
                                    if let Some(ref p) = exe_path
                                        && !is_windows_system_binary(p)
                                    {
                                        slot.insert(RunningTaskInfo {
                                            process_name: stem,
                                            display_title: String::new(),
                                            pid,
                                            is_playing_audio: false,
                                            is_visible: false,
                                            exe_path,
                                        });
                                    }
                                }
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

        let mut tasks: Vec<RunningTaskInfo> = map.into_values().collect();
        tasks.sort_by(|a, b| {
            (
                !a.is_visible,
                !a.is_playing_audio,
                a.process_name.to_lowercase(),
            )
                .cmp(&(
                    !b.is_visible,
                    !b.is_playing_audio,
                    b.process_name.to_lowercase(),
                ))
        });
        tasks
    }

    // =========================================================================
    // Native COM IFileOpenDialog (Browse .exe and Browse Folder)
    // =========================================================================

    pub fn pick_exe_dialog(title: &str) -> Option<PathBuf> {
        let title_w = to_wide(title);
        let filter_name = to_wide("Applications (*.exe)");
        let filter_spec = to_wide("*.exe");

        // SAFETY: Initializes STA COM on the calling worker thread, scopes all COM interfaces
        // strictly inside the inner block so they release before CoUninitialize, and frees
        // the shell-allocated display name with CoTaskMemFree.
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let should_uninit = hr.is_ok();
            let result = (|| -> Option<PathBuf> {
                let dialog: IFileOpenDialog =
                    CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
                let opts = dialog.GetOptions().unwrap_or_default();
                dialog
                    .SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_NOCHANGEDIR)
                    .ok()?;
                dialog.SetTitle(PCWSTR(title_w.as_ptr())).ok()?;
                let filters = [COMDLG_FILTERSPEC {
                    pszName: PCWSTR(filter_name.as_ptr()),
                    pszSpec: PCWSTR(filter_spec.as_ptr()),
                }];
                let _ = dialog.SetFileTypes(&filters);
                let _ = dialog.SetFileTypeIndex(1);
                dialog.Show(None).ok()?;
                let item: IShellItem = dialog.GetResult().ok()?;
                let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                let path = pwstr.to_string().ok().map(PathBuf::from);
                CoTaskMemFree(Some(pwstr.0.cast()));
                path
            })();
            if should_uninit {
                CoUninitialize();
            }
            result
        }
    }

    pub fn pick_folder_dialog(title: &str, initial_dir: Option<&Path>) -> Option<PathBuf> {
        let title_w = to_wide(title);
        let initial_w = initial_dir
            .filter(|d| d.exists())
            .map(|d| to_wide(&d.to_string_lossy()));

        // SAFETY: Initializes STA COM on the calling worker thread, scopes all COM interfaces
        // strictly inside the inner block prior to CoUninitialize, and frees SIGDN_FILESYSPATH.
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let should_uninit = hr.is_ok();
            let result = (|| -> Option<PathBuf> {
                let dialog: IFileOpenDialog =
                    CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
                let opts = dialog.GetOptions().unwrap_or_default();
                dialog
                    .SetOptions(
                        opts | FOS_PICKFOLDERS
                            | FOS_FORCEFILESYSTEM
                            | FOS_PATHMUSTEXIST
                            | FOS_NOCHANGEDIR,
                    )
                    .ok()?;
                dialog.SetTitle(PCWSTR(title_w.as_ptr())).ok()?;
                if let Some(ref dir_w) = initial_w
                    && let Ok(folder_item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                        PCWSTR(dir_w.as_ptr()),
                        None::<&IBindCtx>,
                    )
                {
                    let _ = dialog.SetFolder(&folder_item);
                }
                dialog.Show(None).ok()?;
                let item: IShellItem = dialog.GetResult().ok()?;
                let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                let path = pwstr.to_string().ok().map(PathBuf::from);
                CoTaskMemFree(Some(pwstr.0.cast()));
                path
            })();
            if should_uninit {
                CoUninitialize();
            }
            result
        }
    }

    // =========================================================================
    // Non-Blocking Window Sweeping & Taskbar Flash Dismissal
    // =========================================================================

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

    /// Re-verifies that `handle` is still a valid Win32 window belonging to `expected_pid`
    /// (preventing stale-HWND reuse from minimizing an unrelated window).
    pub fn is_window_still_matching(handle: isize, expected_pid: u32) -> bool {
        let hwnd = HWND(handle as *mut core::ffi::c_void);
        if hwnd.0.is_null() {
            return false;
        }
        // SAFETY: IsWindow and GetWindowThreadProcessId safely reject stale/invalid HWNDs.
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return false;
            }
            let cls = get_window_class(hwnd);
            let (pid, _, _) = resolve_window_pid_and_proc(hwnd, &cls);
            if pid == expected_pid {
                return true;
            }
            let mut host_pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut host_pid));
            host_pid == expected_pid
        }
    }

    pub fn minimize_window(handle: isize, expected_pid: u32) -> bool {
        if !is_window_still_matching(handle, expected_pid) {
            return false;
        }
        let hwnd = HWND(handle as *mut core::ffi::c_void);
        stop_window_flash(hwnd);
        // SAFETY: ShowWindowAsync posts minimize transition without blocking on target apps.
        unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE).as_bool() }
    }

    pub fn minimize_window_no_activate(handle: isize, expected_pid: u32) -> bool {
        if !is_window_still_matching(handle, expected_pid) {
            return false;
        }
        let hwnd = HWND(handle as *mut core::ffi::c_void);
        stop_window_flash(hwnd);
        // SAFETY: ShowWindowAsync posts SW_SHOWMINNOACTIVE without blocking or stealing focus.
        unsafe { ShowWindowAsync(hwnd, SW_SHOWMINNOACTIVE).as_bool() }
    }

    pub fn force_minimize_window(handle: isize, expected_pid: u32) -> bool {
        if !is_window_still_matching(handle, expected_pid) {
            return false;
        }
        let hwnd = HWND(handle as *mut core::ffi::c_void);
        stop_window_flash(hwnd);
        // SAFETY: ShowWindowAsync posts SW_FORCEMINIMIZE without blocking on hung apps.
        unsafe { ShowWindowAsync(hwnd, SW_FORCEMINIMIZE).as_bool() }
    }

    pub fn send_win_m() -> bool {
        let class = to_wide("Shell_TrayWnd");
        // SAFETY: `class` is NUL-terminated UTF-16; PostMessageW passes scalar Explorer MinimizeAll
        // command 419 only after verifying Shell_TrayWnd is not hung.
        unsafe {
            if let Ok(hwnd) = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null())
                && !hwnd.0.is_null()
                && !IsHungAppWindow(hwnd).as_bool()
            {
                return PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(419), LPARAM(0)).is_ok();
            }
        }
        false
    }

    fn post_taskbar_dismiss_messages() {
        unsafe extern "system" fn child_dismiss_cb(child: HWND, _lparam: LPARAM) -> BOOL {
            // SAFETY: Non-blocking PostMessageW to responsive taskbar child windows (including
            // Windows 11 XAML island DesktopWindowContentBridge) to drop stuck hover/capture state.
            unsafe {
                if !child.0.is_null() && !IsHungAppWindow(child).as_bool() {
                    let _ = PostMessageW(Some(child), WM_MOUSELEAVE_MSG, WPARAM(0), LPARAM(0));
                    let _ = PostMessageW(Some(child), WM_CANCELMODE, WPARAM(0), LPARAM(0));
                }
            }
            BOOL(1)
        }

        for tray_hwnd in enumerate_taskbar_hwnds() {
            // SAFETY: Non-blocking PostMessageW only to non-hung Shell_TrayWnd / Shell_SecondaryTrayWnd.
            unsafe {
                if tray_hwnd.0.is_null() || IsHungAppWindow(tray_hwnd).as_bool() {
                    continue;
                }
                let _ = EnumChildWindows(Some(tray_hwnd), Some(child_dismiss_cb), LPARAM(0));
                let _ = PostMessageW(Some(tray_hwnd), WM_MOUSELEAVE_MSG, WPARAM(0), LPARAM(0));
                let _ = PostMessageW(Some(tray_hwnd), WM_CANCELMODE, WPARAM(0), LPARAM(0));
                let _ = PostMessageW(Some(tray_hwnd), WM_ACTIVATE_MSG, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn focus_desktop_if_responsive() {
        let progman = to_wide("Progman");
        // SAFETY: `progman` is NUL-terminated UTF-16; focuses desktop only if responsive.
        unsafe {
            if let Ok(desk) = FindWindowW(PCWSTR(progman.as_ptr()), PCWSTR::null())
                && !desk.0.is_null()
                && !IsHungAppWindow(desk).as_bool()
            {
                let _ = SetForegroundWindow(desk);
            }
        }
    }

    fn stop_all_window_flashes() {
        // SAFETY: Invoked synchronously by EnumWindows to stop Win32 flash timers cleanly.
        unsafe extern "system" fn stop_flash_cb(hwnd: HWND, _lparam: LPARAM) -> BOOL {
            // SAFETY: Non-activating FLASHW_STOP on any non-hung, non-shell top-level window.
            unsafe {
                if hwnd.0.is_null() || IsHungAppWindow(hwnd).as_bool() {
                    return BOOL(1);
                }
                let cls = get_window_class(hwnd);
                if is_shell_class(&cls) {
                    return BOOL(1);
                }
                // Skip invisible tool-only helper windows that cannot own a taskbar button.
                if !IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
                    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                    let is_tool = (ex_style & WS_EX_TOOLWINDOW.0) != 0;
                    let is_app = (ex_style & WS_EX_APPWINDOW.0) != 0;
                    if is_tool && !is_app {
                        return BOOL(1);
                    }
                }
                stop_window_flash(hwnd);
            }
            BOOL(1)
        }

        // SAFETY: Synchronously enumerates top-level windows to clear active flash timers.
        unsafe {
            let _ = EnumWindows(Some(stop_flash_cb), LPARAM(0));
        }
    }

    /// Stage-1 zero-flicker dismissal: stops active Win32 flash timers, drains any `HSHELL_FLASH`
    /// HWNDs captured by the tray shell hook and clears their persistent solid-orange Windows 11
    /// taskbar attention badges via COM `ITaskbarList::DeleteTab` -> `AddTab` on `taskbar-worker`,
    /// optionally focuses the desktop (when idle-protected), posts `WM_MOUSELEAVE` /
    /// `WM_CANCELMODE` / `WM_ACTIVATE(WA_INACTIVE)` to primary + secondary taskbars and XAML child
    /// windows, and checks Explorer `ABM_GETSTATE` drift.
    pub fn dismiss_popped_up_taskbar(focus_desktop: bool) {
        stop_all_window_flashes();
        let flashing = super::drain_tracked_flashing_hwnds();

        if focus_desktop {
            focus_desktop_if_responsive();
        }
        post_taskbar_dismiss_messages();
        enqueue_clear_flashes_and_dismiss(flashing);
    }

    /// Backwards-compatible helper used by idle window sweeps (Stage-1 dismiss + desktop focus).
    pub fn clear_taskbar_flashes_and_dismiss() {
        dismiss_popped_up_taskbar(true);
    }

    /// Stage-2 verified fallback when Windows 11 Explorer's auto-hide taskbar remains stuck popped
    /// up even after Stage-1 dismissal (e.g. an app was already flashing orange before OLEDProtect
    /// launched). Stops active flash timers, resets eligible taskbar tabs via COM `ITaskbarList`
    /// when idle-protected (`focus_desktop`), and only cycles `ABM_SETSTATE` if still stuck.
    pub fn force_rehide_stuck_taskbar(focus_desktop: bool) {
        stop_all_window_flashes();
        let flashing = super::drain_tracked_flashing_hwnds();

        if focus_desktop {
            focus_desktop_if_responsive();
        }
        post_taskbar_dismiss_messages();
        enqueue_stuck_taskbar_cycle(flashing, focus_desktop);
    }

    pub fn open_file_in_notepad(path: &Path) {
        let p = path.to_path_buf();
        let _ = std::thread::Builder::new()
            .name("oledprotect-open-notepad".to_string())
            .spawn(move || {
                let _ = Command::new("notepad.exe").arg(p).spawn();
            });
    }

    pub fn open_folder_in_explorer(dir: &Path) {
        let d = dir.to_path_buf();
        let _ = std::thread::Builder::new()
            .name("oledprotect-open-explorer".to_string())
            .spawn(move || {
                let _ = Command::new("explorer.exe").arg(d).spawn();
            });
    }
}

#[cfg(not(target_os = "windows"))]
mod win_impl {
    use super::*;
    use std::time::Duration;

    pub struct InstanceGuard;

    #[derive(Default)]
    pub struct ControllerTracker;

    impl ControllerTracker {
        pub fn new() -> Self {
            Self
        }
        pub fn has_controller_activity(&mut self, _: bool, _: bool) -> bool {
            false
        }
        pub fn reset_backoff(&mut self) {}
    }

    pub fn attach_parent_console() {}
    pub fn show_message_box(_: &str, _: &str, _: bool) {}
    pub fn start_real_input_tracker(_: &str) {}
    pub fn stop_real_input_tracker() {}
    pub fn is_raw_input_tracker_active() -> bool {
        false
    }
    pub fn get_input_idle_seconds() -> f64 {
        0.0
    }
    pub fn get_os_last_input_seconds() -> f64 {
        0.0
    }
    pub fn get_filtered_phantom_input_count() -> u64 {
        0
    }
    pub fn acquire_single_instance_guard(_: &str) -> Option<InstanceGuard> {
        Some(InstanceGuard)
    }
    pub fn is_named_window_present(_: &str) -> bool {
        false
    }
    pub fn try_focus_existing_settings_window(_: &str, _: &str) -> bool {
        false
    }
    pub fn close_existing_settings_window(_: &str, _: &str) -> bool {
        false
    }
    pub fn set_current_process_window_topmost(_: &str, _: bool) -> bool {
        false
    }
    pub fn get_current_process_window_bounds(_: &str) -> Option<SavedWindowBounds> {
        None
    }
    pub fn restore_current_process_window_bounds(
        _: &str,
        _: SavedWindowBounds,
        _: u32,
        _: u32,
    ) -> bool {
        false
    }
    pub fn acquire_settings_instance_guard(_: &RuntimeProfile) -> Option<InstanceGuard> {
        Some(InstanceGuard)
    }
    pub fn is_reduced_motion_enabled() -> bool {
        false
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
    pub fn ensure_taskbar_autohide_hidden() {}
    pub fn probe_taskbar() -> TaskbarProbe {
        TaskbarProbe::default()
    }
    pub fn is_taskbar_popped_up() -> bool {
        false
    }
    #[allow(dead_code)]
    pub(crate) fn flush_taskbar_worker(_: Duration) {}
    pub fn get_active_audio_sessions() -> Vec<ActiveAudioSessionInfo> {
        Vec::new()
    }
    pub fn is_audio_degraded() -> bool {
        false
    }
    pub fn is_webcam_active() -> bool {
        false
    }
    pub fn is_microphone_active(_: &[String]) -> bool {
        false
    }
    pub(crate) fn get_active_consent_store_apps(
        _: &str,
        _: &[String],
        _: &mut Option<HashSet<String>>,
    ) -> Vec<String> {
        Vec::new()
    }
    pub(crate) fn get_running_process_names() -> HashSet<String> {
        HashSet::new()
    }
    pub fn get_foreground_window_info() -> Option<ForegroundInfo> {
        None
    }
    pub fn get_visible_app_windows() -> Vec<WindowItemInfo> {
        Vec::new()
    }
    pub(crate) fn find_visible_window_title_matching(_: &[String]) -> Option<String> {
        None
    }
    pub fn enumerate_running_tasks(_: &[ActiveAudioSessionInfo]) -> Vec<RunningTaskInfo> {
        Vec::new()
    }
    pub fn pick_exe_dialog(_: &str) -> Option<PathBuf> {
        None
    }
    pub fn pick_folder_dialog(_: &str, _: Option<&Path>) -> Option<PathBuf> {
        None
    }
    pub fn is_window_still_matching(_: isize, _: u32) -> bool {
        false
    }
    pub fn minimize_window(_: isize, _: u32) -> bool {
        false
    }
    pub fn minimize_window_no_activate(_: isize, _: u32) -> bool {
        false
    }
    pub fn force_minimize_window(_: isize, _: u32) -> bool {
        false
    }
    pub fn send_win_m() -> bool {
        false
    }
    pub fn dismiss_popped_up_taskbar(_: bool) {}
    pub fn clear_taskbar_flashes_and_dismiss() {}
    pub fn force_rehide_stuck_taskbar(_: bool) {}
    pub fn open_file_in_notepad(_: &Path) {}
    pub fn open_folder_in_explorer(_: &Path) {}
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn is_taskbar_rect_popped_up(
    tb_left: i32,
    tb_top: i32,
    tb_right: i32,
    tb_bottom: i32,
    mon_left: i32,
    mon_top: i32,
    mon_right: i32,
    mon_bottom: i32,
) -> bool {
    let tb_w = tb_right.saturating_sub(tb_left);
    let tb_h = tb_bottom.saturating_sub(tb_top);
    if tb_w <= 0 || tb_h <= 0 {
        return false;
    }
    let overlap_w = tb_right
        .min(mon_right)
        .saturating_sub(tb_left.max(mon_left));
    let overlap_h = tb_bottom
        .min(mon_bottom)
        .saturating_sub(tb_top.max(mon_top));
    if overlap_w <= 0 || overlap_h <= 0 {
        return false;
    }
    if tb_w >= tb_h {
        // Horizontal taskbar: popped-up bar lies within monitor's vertical bounds (allowing 1px
        // DWM rounding) and extends more than 8px into the screen; ignores 2-6px auto-hide
        // slivers and tucked bars straddling into a vertically-stacked adjacent monitor.
        overlap_h > 8
            && tb_top >= mon_top.saturating_sub(1)
            && tb_bottom <= mon_bottom.saturating_add(1)
    } else {
        overlap_w > 8
            && tb_left >= mon_left.saturating_sub(1)
            && tb_right <= mon_right.saturating_add(1)
    }
}

pub use win_impl::*;

#[cfg(test)]
mod tests {
    use super::{
        RawInputFilter, SavedWindowBounds, WorkAreaRect, clamp_window_bounds_to_work_area,
        is_taskbar_rect_popped_up,
    };

    #[test]
    fn clamp_window_bounds_handles_unplugged_monitors_negative_coords_and_sizes() {
        let primary = WorkAreaRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };

        // 1. Valid in-bounds window stays unchanged.
        let ok = SavedWindowBounds {
            x: 320,
            y: 140,
            width: 1040,
            height: 720,
            maximized: false,
        };
        assert_eq!(clamp_window_bounds_to_work_area(ok, 860, 580, primary), ok);

        // 2. Unplugged right monitor snaps cleanly inside primary work area.
        let off_right = SavedWindowBounds {
            x: 2400,
            y: 200,
            width: 1040,
            height: 720,
            maximized: false,
        };
        let snapped_right = clamp_window_bounds_to_work_area(off_right, 860, 580, primary);
        assert_eq!(snapped_right.x, 1920 - 1040);
        assert_eq!(snapped_right.y, 200);

        // 3. Unplugged left monitor with negative coords snaps onto primary left edge.
        let off_left = SavedWindowBounds {
            x: -1500,
            y: -200,
            width: 1040,
            height: 720,
            maximized: true,
        };
        let snapped_left = clamp_window_bounds_to_work_area(off_left, 860, 580, primary);
        assert_eq!(snapped_left.x, 0);
        assert_eq!(snapped_left.y, 0);
        assert!(snapped_left.maximized);

        // 4. Connected left monitor preserves negative coordinates.
        let left_monitor = WorkAreaRect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        let on_left = SavedWindowBounds {
            x: -1400,
            y: 120,
            width: 1040,
            height: 720,
            maximized: false,
        };
        assert_eq!(
            clamp_window_bounds_to_work_area(on_left, 860, 580, left_monitor),
            on_left
        );

        // 5. Oversized 4K window shrinks to fit a 1080p work area; tiny window expands to min size.
        let huge = SavedWindowBounds {
            x: 100,
            y: 100,
            width: 3000,
            height: 1800,
            maximized: false,
        };
        let clamped_huge = clamp_window_bounds_to_work_area(huge, 860, 580, primary);
        assert_eq!(clamped_huge.width, 1920);
        assert_eq!(clamped_huge.height, 1040);
        assert_eq!(clamped_huge.x, 0);
        assert_eq!(clamped_huge.y, 0);

        let tiny = SavedWindowBounds {
            x: 500,
            y: 300,
            width: 400,
            height: 300,
            maximized: false,
        };
        let clamped_tiny = clamp_window_bounds_to_work_area(tiny, 860, 580, primary);
        assert_eq!(clamped_tiny.width, 860);
        assert_eq!(clamped_tiny.height, 580);
    }

    #[test]
    fn taskbar_rect_detects_popped_up_vs_tucked_sliver() {
        // Bottom-docked 1920x1080 monitor: tucked 2px sliver -> NOT popped up
        assert!(!is_taskbar_rect_popped_up(
            0, 1078, 1920, 1126, 0, 0, 1920, 1080
        ));
        // Vertically stacked dual monitor: Monitor 1's tucked bottom taskbar straddling into
        // Monitor 2 (0, 1080, 1920, 2160) must NOT false-positive as popped up on Monitor 2.
        assert!(!is_taskbar_rect_popped_up(
            0, 1078, 1920, 1126, 0, 1080, 1920, 2160
        ));
        // Bottom-docked: popped up 48px (e.g. orange flashing Discord/Steam notification)
        assert!(is_taskbar_rect_popped_up(
            0, 1032, 1920, 1080, 0, 0, 1920, 1080
        ));
        // Top-docked: tucked 2px vs popped up 40px
        assert!(!is_taskbar_rect_popped_up(
            0, -38, 1920, 2, 0, 0, 1920, 1080
        ));
        assert!(is_taskbar_rect_popped_up(0, 0, 1920, 40, 0, 0, 1920, 1080));
        // Left-docked vertical taskbar: tucked 2px vs popped up 60px
        assert!(!is_taskbar_rect_popped_up(
            -58, 0, 2, 1080, 0, 0, 1920, 1080
        ));
        assert!(is_taskbar_rect_popped_up(0, 0, 60, 1080, 0, 0, 1920, 1080));
    }

    #[test]
    fn mouse_filter_ignores_zero_pixel_and_micro_jitter() {
        let mut f = RawInputFilter::default();
        for t in (0..5000).step_by(50) {
            assert!(!f.accept_mouse(t, 0, false, 0, 0));
        }
        for i in 0..20u64 {
            let dx = if i % 2 == 0 { 1 } else { -1 };
            assert!(!f.accept_mouse(5000 + i * 50, 0, false, dx, 0));
        }
        assert!(f.accept_mouse(7000, 0, false, 3, 2));
        assert!(f.accept_mouse(7100, 0x0001, false, 0, 0));
    }

    #[test]
    fn mouse_filter_resets_small_drift_after_window() {
        let mut f = RawInputFilter::default();
        assert!(!f.accept_mouse(1000, 0, false, 2, 0));
        assert!(!f.accept_mouse(2000, 0, false, 2, 0));
        assert!(f.accept_mouse(2100, 0, false, 2, 0));
    }

    #[test]
    fn keyboard_filter_ignores_phantom_and_keep_awake_keys() {
        assert!(!RawInputFilter::accept_keyboard(0x41, true, false));
        assert!(!RawInputFilter::accept_keyboard(0, false, false));
        assert!(!RawInputFilter::accept_keyboard(0xFF, false, false));
        assert!(!RawInputFilter::accept_keyboard(0x7E, false, true));
        assert!(!RawInputFilter::accept_keyboard(0x10, false, true));
        assert!(!RawInputFilter::accept_keyboard(0x91, false, true));
        assert!(RawInputFilter::accept_keyboard(0x41, false, false));
        assert!(RawInputFilter::accept_keyboard(0x0D, false, false));
        assert!(RawInputFilter::accept_keyboard(0x10, false, false));
        assert!(RawInputFilter::accept_keyboard(0x41, false, true));
    }

    #[test]
    fn flashing_hwnd_tracker_records_clears_and_drains_cleanly() {
        let _ = super::drain_tracked_flashing_hwnds();
        assert!(!super::has_tracked_flashing_hwnds());

        // Zero HWND is ignored.
        super::record_flashing_hwnd(0);
        assert!(!super::has_tracked_flashing_hwnds());

        super::record_flashing_hwnd(0x1001);
        super::record_flashing_hwnd(0x2002);
        super::record_flashing_hwnd(0x1001); // deduplicated
        assert!(super::has_tracked_flashing_hwnds());

        super::clear_flashing_hwnd(0x1001);
        let mut drained = super::drain_tracked_flashing_hwnds();
        drained.sort_unstable();
        assert_eq!(drained, vec![0x2002]);
        assert!(!super::has_tracked_flashing_hwnds());
    }
}
