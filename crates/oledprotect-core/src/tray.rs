// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Zero-VRAM pure Win32 system tray daemon for OLEDProtect v4.0.
// Runs all engine ticks, WASAPI queries, and window sweeps on a dedicated `oledprotect-engine`
// worker thread so `wnd_proc` stays strictly `< 1 ms` with zero inline sleeps or process spawns.

use crate::profile::RuntimeProfile;

#[cfg(target_os = "windows")]
mod win_tray {
    use super::*;
    use crate::engine::MonitorEngine;
    use crate::installer;
    use crate::ipc::{
        ShmWriter, WM_OP_MINIMIZE_NOW, WM_OP_PAUSE_HOURS, WM_OP_QUIT, WM_OP_RELOAD_CONFIG,
        WM_OP_RESUME, WM_OP_STARTUP_STATE, WM_OP_STATE_CHANGED, WM_OP_TASKBAR_STATE,
    };
    use crate::platform;
    use crate::updater::{self, UpdateCheckOutcome};
    use std::cell::RefCell;
    use std::ffi::OsStr;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, HBITMAP};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DeregisterShellHookWindow, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW,
        GetCursorPos, GetMessageW, GetSystemMetrics, HICON, ICONINFO, KillTimer, MF_CHECKED,
        MF_GRAYED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, PostMessageW, PostQuitMessage,
        RegisterClassW, RegisterShellHookWindow, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
        SetForegroundWindow, SetTimer, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY,
        WM_DEVICECHANGE, WM_DPICHANGED, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
        WM_TIMER, WM_USER, WNDCLASSW, WS_OVERLAPPED,
    };
    use windows::core::{PCSTR, PCWSTR};

    const WM_TRAYICON: u32 = WM_USER + 1;
    const TRAY_RETRY_TIMER_ID: usize = 2;
    const TRAY_RETRY_INTERVAL_MS: u32 = 500;
    const TRAY_RETRY_MAX_ATTEMPTS: u8 = 5;
    const FLASH_CHECK_TIMER_ID: usize = 3;
    const FLASH_CHECK_DELAY_MS: u32 = 1500;
    const TRAY_UID: u32 = 1001;
    const DBT_DEVICEARRIVAL: usize = 0x8000;
    const WM_POWERBROADCAST_MSG: u32 = 0x0218;
    const PBT_APMRESUMESUSPEND: usize = 0x0007;
    const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
    const HSHELL_WINDOWDESTROYED: usize = 2;
    const HSHELL_WINDOWACTIVATED: usize = 4;
    const HSHELL_RUDEAPPACTIVATED: usize = 0x8004;
    const HSHELL_FLASH: usize = 0x8006;
    const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
    const TRAY_CLICK_DEBOUNCE: Duration = Duration::from_millis(450);

    const CMD_STATUS: usize = 2000;
    const CMD_SETTINGS: usize = 2001;
    const CMD_PAUSE: usize = 2002;
    const CMD_MINIMIZE_NOW: usize = 2003;
    const CMD_TASKBAR: usize = 2004;
    const CMD_STARTUP: usize = 2005;
    const CMD_OPEN_LOG: usize = 2006;
    const CMD_OPEN_FOLDER: usize = 2007;
    const CMD_UNINSTALL: usize = 2008;
    const CMD_EXIT: usize = 2009;
    const CMD_CHECK_UPDATES: usize = 2010;

    static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
    static WM_SHELLHOOK: AtomicU32 = AtomicU32::new(0);
    static UPDATE_CHECK_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
    static MENU_OPEN: AtomicBool = AtomicBool::new(false);

    enum EngineCmd {
        PauseHours(u64),
        Resume,
        MinimizeNow,
        ReloadConfig,
        ResetControllerBackoff,
        CheckTaskbarNow,
        Shutdown,
    }

    #[derive(Clone)]
    struct SharedTraySnapshot {
        status_text: String,
        is_manual_paused: bool,
        show_tray_icon: bool,
        log_enabled: bool,
        taskbar_auto_hide: bool,
        available_update_version: Option<String>,
    }

    struct TrayState {
        profile: RuntimeProfile,
        shared: Arc<Mutex<SharedTraySnapshot>>,
        engine_tx: mpsc::Sender<EngineCmd>,
        status_text: String,
        is_manual_paused: bool,
        show_tray_icon: bool,
        log_enabled: bool,
        startup_enabled: bool,
        taskbar_auto_hide: bool,
        available_update_version: Option<String>,
        icon_active: HICON,
        icon_paused: HICON,
        no_tray: bool,
        tray_icon_added: bool,
        tray_retry_count: u8,
        flash_check_armed: bool,
        last_settings_open: Option<Instant>,
    }

    impl TrayState {
        fn current_icon(&self) -> HICON {
            if self.is_manual_paused {
                self.icon_paused
            } else {
                self.icon_active
            }
        }
    }

    thread_local! {
        static TRAY_STATE: RefCell<Option<TrayState>> = const { RefCell::new(None) };
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn enable_native_dark_menus() {
        type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
        type FlushMenuThemesFn = unsafe extern "system" fn();

        let dll = to_wide("uxtheme.dll");
        // SAFETY: Queries Windows 10/11 uxtheme.dll ordinals 135 (`SetPreferredAppMode`) and
        // 136 (`FlushMenuThemes`) if available, keeping the module loaded for process lifetime.
        unsafe {
            let Ok(hmod) = LoadLibraryW(PCWSTR(dll.as_ptr())) else {
                return;
            };
            if let Some(p_set) = GetProcAddress(hmod, PCSTR(std::ptr::without_provenance(135))) {
                let set_preferred_app_mode = std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    SetPreferredAppModeFn,
                >(p_set);
                let _ = set_preferred_app_mode(1); // AllowDark
            }
            if let Some(p_flush) = GetProcAddress(hmod, PCSTR(std::ptr::without_provenance(136))) {
                let flush_menu_themes = std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    FlushMenuThemesFn,
                >(p_flush);
                flush_menu_themes();
            }
        }
    }

    const TRAY_LOGO_DIM: usize = 32;
    const TRAY_LOGO_RGBA: &[u8] = include_bytes!("../../../assets/tray_icon_32.rgba");

    fn sample_logo_rgba(u: f32, v: f32) -> (u8, u8, u8, u8) {
        let max_idx = (TRAY_LOGO_DIM - 1) as f32;
        let fx = (u * max_idx).clamp(0.0, max_idx);
        let fy = (v * max_idx).clamp(0.0, max_idx);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(TRAY_LOGO_DIM - 1);
        let y1 = (y0 + 1).min(TRAY_LOGO_DIM - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let fetch = |x: usize, y: usize| -> [f32; 4] {
            let idx = (y * TRAY_LOGO_DIM + x) * 4;
            if idx + 3 < TRAY_LOGO_RGBA.len() {
                [
                    f32::from(TRAY_LOGO_RGBA[idx]),
                    f32::from(TRAY_LOGO_RGBA[idx + 1]),
                    f32::from(TRAY_LOGO_RGBA[idx + 2]),
                    f32::from(TRAY_LOGO_RGBA[idx + 3]),
                ]
            } else {
                [0.0; 4]
            }
        };

        let c00 = fetch(x0, y0);
        let c10 = fetch(x1, y0);
        let c01 = fetch(x0, y1);
        let c11 = fetch(x1, y1);
        let mut out = [0u8; 4];
        for i in 0..4 {
            let top = c00[i] + (c10[i] - c00[i]) * tx;
            let bot = c01[i] + (c11[i] - c01[i]) * tx;
            out[i] = (top + (bot - top) * ty).round().clamp(0.0, 255.0) as u8;
        }
        (out[0], out[1], out[2], out[3])
    }

    fn create_monitor_tray_icon(width: usize, height: usize, paused: bool) -> HICON {
        let w = width.clamp(16, 128);
        let h = height.clamp(16, 128);
        let mut bgra = vec![0u8; w * h * 4];
        let mask_stride = w.div_ceil(16) * 2;
        let mut mask_bits = vec![0u8; mask_stride * h];

        for y in 0..h {
            let v = if h > 1 {
                y as f32 / (h - 1) as f32
            } else {
                0.0
            };
            for x in 0..w {
                let u = if w > 1 {
                    x as f32 / (w - 1) as f32
                } else {
                    0.0
                };
                let (mut r, mut g, mut b, mut a) = sample_logo_rgba(u, v);

                if paused {
                    // Gently dim active logo and overlay a crisp amber pause badge bottom-right.
                    r = ((u16::from(r) * 145) >> 8) as u8;
                    g = ((u16::from(g) * 145) >> 8) as u8;
                    b = ((u16::from(b) * 145) >> 8) as u8;

                    let bx = (w as f32) * 0.74;
                    let by = (h as f32) * 0.74;
                    let rad = ((w.min(h) as f32) * 0.24).max(3.0);
                    let dx = x as f32 - bx;
                    let dy = y as f32 - by;
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist <= rad {
                        r = 245;
                        g = 158;
                        b = 11;
                        a = 255;
                    } else if dist <= rad + 1.1 {
                        r = 12;
                        g = 12;
                        b = 16;
                        a = 255;
                    }
                }

                let idx = (y * w + x) * 4;
                bgra[idx] = b;
                bgra[idx + 1] = g;
                bgra[idx + 2] = r;
                bgra[idx + 3] = a;

                if a < 16 {
                    mask_bits[y * mask_stride + (x >> 3)] |= 0x80 >> (x & 7);
                }
            }
        }

        // SAFETY: `bgra` has `w * h * 4` bytes (32 bpp) and `mask_bits` has `mask_stride * h` bytes
        // (1 bpp WORD-aligned rows); both GDI bitmaps are deleted after CreateIconIndirect copies them.
        unsafe {
            let color_bmp: HBITMAP =
                CreateBitmap(w as i32, h as i32, 1, 32, Some(bgra.as_ptr().cast()));
            let mask_bmp: HBITMAP =
                CreateBitmap(w as i32, h as i32, 1, 1, Some(mask_bits.as_ptr().cast()));
            let ii = ICONINFO {
                fIcon: true.into(),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask_bmp,
                hbmColor: color_bmp,
            };
            let hicon = CreateIconIndirect(&ii).unwrap_or_default();
            let _ = DeleteObject(color_bmp.into());
            let _ = DeleteObject(mask_bmp.into());
            hicon
        }
    }

    fn set_tray_tip(nid: &mut NOTIFYICONDATAW, text: &str) {
        let mut wide: Vec<u16> = OsStr::new(text).encode_wide().collect();
        wide.truncate(nid.szTip.len().saturating_sub(1));
        nid.szTip.fill(0);
        for (i, ch) in wide.into_iter().enumerate() {
            nid.szTip[i] = ch;
        }
    }

    fn build_nid(hwnd: HWND, icon: HICON, title: &str, status: &str) -> NOTIFYICONDATAW {
        let full = format!("{title}: {status}");
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_UID,
            uFlags: NIF_TIP | NIF_ICON | NIF_MESSAGE,
            uCallbackMessage: WM_TRAYICON,
            hIcon: icon,
            ..Default::default()
        };
        set_tray_tip(&mut nid, &full);
        nid
    }

    fn add_tray_icon(hwnd: HWND, icon: HICON, title: &str, status: &str) -> bool {
        let nid = build_nid(hwnd, icon, title, status);
        // SAFETY: `nid` has valid `cbSize`, `hWnd`, `hIcon`, and NUL-terminated `szTip`.
        unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() }
    }

    fn remove_tray_icon(hwnd: HWND) {
        let nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_UID,
            ..Default::default()
        };
        // SAFETY: `nid` has valid `cbSize`, `hWnd`, and `uID` identifying this tray icon.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    fn update_tray_tooltip(hwnd: HWND, icon: HICON, title: &str, status: &str) {
        let nid = build_nid(hwnd, icon, title, status);
        // SAFETY: `nid` has valid `cbSize`, `hWnd`, `hIcon`, and NUL-terminated `szTip`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn arm_tray_retry_timer(hwnd: HWND) {
        // SAFETY: `hwnd` is our valid tray window handle; arms bounded 500ms retry timer.
        unsafe {
            let _ = SetTimer(
                Some(hwnd),
                TRAY_RETRY_TIMER_ID,
                TRAY_RETRY_INTERVAL_MS,
                None,
            );
        }
    }

    fn cancel_tray_retry_timer(hwnd: HWND) {
        // SAFETY: `hwnd` is our valid tray window handle; cancels retry timer if armed.
        unsafe {
            let _ = KillTimer(Some(hwnd), TRAY_RETRY_TIMER_ID);
        }
    }

    fn sync_tray_visuals(hwnd: HWND, state: &mut TrayState) {
        let want_tray = !state.no_tray && state.show_tray_icon;
        let icon = state.current_icon();
        let title = state.profile.window_title();
        if want_tray && !state.tray_icon_added {
            if add_tray_icon(hwnd, icon, title, &state.status_text) {
                state.tray_icon_added = true;
                state.tray_retry_count = 0;
                cancel_tray_retry_timer(hwnd);
            } else if state.tray_retry_count < TRAY_RETRY_MAX_ATTEMPTS {
                arm_tray_retry_timer(hwnd);
            }
        } else if !want_tray && state.tray_icon_added {
            remove_tray_icon(hwnd);
            state.tray_icon_added = false;
            state.tray_retry_count = 0;
            cancel_tray_retry_timer(hwnd);
        } else if want_tray {
            update_tray_tooltip(hwnd, icon, title, &state.status_text);
        }
    }

    fn open_or_focus_settings_sync(profile: &RuntimeProfile, open_updates: bool) {
        if !open_updates
            && platform::try_focus_existing_settings_window(
                profile.window_title(),
                profile.expected_process_stem(),
            )
        {
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            let mut cmd = Command::new(exe);
            cmd.arg("--settings")
                .arg("--config")
                .arg(&profile.config_path);
            if open_updates {
                cmd.arg("--open-updates");
            }
            if profile.debug_cli {
                cmd.arg("--debug");
            }
            let _ = cmd.spawn();
        }
    }

    fn launch_settings_off_thread(profile: RuntimeProfile, open_updates: bool) {
        let _ = std::thread::Builder::new()
            .name("oledprotect-launch-ui".to_string())
            .spawn(move || {
                open_or_focus_settings_sync(&profile, open_updates);
            });
    }

    fn launch_uninstaller_off_thread(install_dir: PathBuf) {
        let _ = std::thread::Builder::new()
            .name("oledprotect-launch-uninstall".to_string())
            .spawn(move || {
                let uninstaller = install_dir.join("OLEDProtect-Uninstall.exe");
                if uninstaller.is_file() {
                    let _ = Command::new(uninstaller).arg("--uninstall").spawn();
                } else {
                    platform::show_message_box(
                        "OLEDProtect Uninstaller Not Found",
                        "Could not locate OLEDProtect-Uninstall.exe in the installation folder. \
                         You can uninstall via Windows Settings -> Apps -> Installed Apps.",
                        true,
                    );
                }
            });
    }

    fn close_settings_for_current_profile() {
        let target = TRAY_STATE.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|s| (s.profile.window_title(), s.profile.expected_process_stem()))
        });
        if let Some((title, stem)) = target {
            let _ = platform::close_existing_settings_window(title, stem);
        }
    }

    fn shutdown_tray_and_settings(hwnd: HWND) {
        cancel_tray_retry_timer(hwnd);
        remove_tray_icon(hwnd);
        close_settings_for_current_profile();
        send_engine_cmd(EngineCmd::Shutdown);
        platform::stop_real_input_tracker();
        // SAFETY: `hwnd` is our valid tray host window; destroying it posts WM_DESTROY -> WM_QUIT.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }

    fn show_context_menu(hwnd: HWND) {
        if MENU_OPEN
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        struct ResetMenuOpen;
        impl Drop for ResetMenuOpen {
            fn drop(&mut self) {
                MENU_OPEN.store(false, Ordering::Release);
            }
        }
        let menu_guard = ResetMenuOpen;

        // Snapshot all menu fields and release the RefCell borrow BEFORE TrackPopupMenu's modal
        // loop so incoming messages cannot cause a RefCell re-entrancy panic.
        let snapshot = TRAY_STATE.with(|cell| {
            let borrow = cell.borrow();
            borrow.as_ref().map(|s| {
                (
                    s.profile.clone(),
                    s.status_text.clone(),
                    s.is_manual_paused,
                    s.startup_enabled,
                    s.log_enabled,
                    s.taskbar_auto_hide,
                    s.available_update_version.clone(),
                )
            })
        });
        let Some((
            profile,
            status_text,
            is_manual_paused,
            startup_enabled,
            log_enabled,
            taskbar_auto_hide,
            available_update_version,
        )) = snapshot
        else {
            return;
        };

        let title = profile.window_title();
        let allow_os = profile.allow_os_integration();
        let log_exists = profile.debug_log_path.exists();
        let show_debug_log_item = profile.debug_cli || log_enabled || log_exists;

        let status_line = to_wide(&format!("Status: {status_text}"));
        let open_settings = to_wide(&format!("Open {title} Settings..."));
        let pause_lbl = to_wide(if is_manual_paused {
            "Resume Protection"
        } else {
            "Pause for 1 Hour"
        });
        let min_now = to_wide("Minimize All Now");
        let taskbar_lbl = to_wide("Auto-Hide Taskbar");
        let startup_lbl = to_wide("Start with Windows");
        let update_lbl = to_wide(&match available_update_version {
            Some(ver) => format!("Update to {ver}..."),
            None => "Check for Updates...".to_string(),
        });
        let log_lbl = to_wide("Open Debug Log");
        let folder_lbl = to_wide(if profile.is_portable() {
            "Open Portable Folder"
        } else {
            "Open Data Folder"
        });
        let uninstall_lbl = to_wide("Uninstall OLEDProtect...");
        let exit_lbl = to_wide(&format!("Exit {title}"));

        let tb_flag = if taskbar_auto_hide {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };
        let st_flag = if startup_enabled {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };

        // SAFETY: All UTF-16 menu labels stay alive across AppendMenuW; TrackPopupMenu uses
        // TPM_RETURNCMD paired with SetForegroundWindow and PostMessageW(WM_NULL) (KB135788) so
        // the selected command ID is returned synchronously with zero dropped WM_COMMAND races.
        let selected_cmd: usize = unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let _ = AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                CMD_STATUS,
                PCWSTR(status_line.as_ptr()),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_SETTINGS,
                PCWSTR(open_settings.as_ptr()),
            );
            let _ = AppendMenuW(menu, MF_STRING, CMD_PAUSE, PCWSTR(pause_lbl.as_ptr()));
            let _ = AppendMenuW(menu, MF_STRING, CMD_MINIMIZE_NOW, PCWSTR(min_now.as_ptr()));
            let _ = AppendMenuW(
                menu,
                MF_STRING | tb_flag,
                CMD_TASKBAR,
                PCWSTR(taskbar_lbl.as_ptr()),
            );
            if allow_os {
                let _ = AppendMenuW(
                    menu,
                    MF_STRING | st_flag,
                    CMD_STARTUP,
                    PCWSTR(startup_lbl.as_ptr()),
                );
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_CHECK_UPDATES,
                PCWSTR(update_lbl.as_ptr()),
            );
            if show_debug_log_item {
                let log_flags = if log_exists {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                };
                let _ = AppendMenuW(menu, log_flags, CMD_OPEN_LOG, PCWSTR(log_lbl.as_ptr()));
            }
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_OPEN_FOLDER,
                PCWSTR(folder_lbl.as_ptr()),
            );
            if allow_os {
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    CMD_UNINSTALL,
                    PCWSTR(uninstall_lbl.as_ptr()),
                );
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, PCWSTR(exit_lbl.as_ptr()));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let chosen = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                pt.x,
                pt.y,
                Some(0),
                hwnd,
                None,
            );
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            chosen.0 as usize
        };

        drop(menu_guard);
        if selected_cmd != 0 {
            handle_menu_command(hwnd, selected_cmd);
        }
    }

    fn handle_menu_command(hwnd: HWND, cmd: usize) {
        match cmd {
            CMD_SETTINGS => {
                let prof =
                    TRAY_STATE.with(|cell| cell.borrow().as_ref().map(|s| s.profile.clone()));
                if let Some(profile) = prof {
                    launch_settings_off_thread(profile, false);
                }
            }
            CMD_CHECK_UPDATES => {
                let prof =
                    TRAY_STATE.with(|cell| cell.borrow().as_ref().map(|s| s.profile.clone()));
                if let Some(profile) = prof {
                    launch_settings_off_thread(profile, true);
                }
            }
            CMD_PAUSE => {
                let is_paused = TRAY_STATE.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .map(|s| s.is_manual_paused)
                        .unwrap_or(false)
                });
                if is_paused {
                    send_engine_cmd(EngineCmd::Resume);
                } else {
                    send_engine_cmd(EngineCmd::PauseHours(1));
                }
            }
            CMD_MINIMIZE_NOW => {
                send_engine_cmd(EngineCmd::MinimizeNow);
            }
            CMD_TASKBAR => {
                let next = !platform::get_taskbar_auto_hide();
                platform::set_taskbar_auto_hide(next);
                // SAFETY: Posts non-blocking state update to our own tray window.
                unsafe {
                    let _ = PostMessageW(
                        Some(hwnd),
                        WM_OP_TASKBAR_STATE,
                        WPARAM(usize::from(next)),
                        LPARAM(0),
                    );
                }
            }
            CMD_STARTUP => {
                let info = TRAY_STATE.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .filter(|s| s.profile.allow_os_integration())
                        .map(|s| !s.startup_enabled)
                });
                if let Some(next) = info {
                    let hwnd_raw = hwnd.0 as isize;
                    let _ = std::thread::Builder::new()
                        .name("oledprotect-startup-toggle".to_string())
                        .spawn(move || {
                            let _ = installer::set_startup_enabled(next, None);
                            let actual = installer::is_startup_enabled();
                            let target = HWND(hwnd_raw as *mut core::ffi::c_void);
                            // SAFETY: Posts verified startup state back to tray window non-blockingly.
                            unsafe {
                                let _ = PostMessageW(
                                    Some(target),
                                    WM_OP_STARTUP_STATE,
                                    WPARAM(usize::from(actual)),
                                    LPARAM(0),
                                );
                            }
                        });
                }
            }
            CMD_OPEN_LOG => {
                let log_path = TRAY_STATE.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .map(|s| s.profile.debug_log_path.clone())
                });
                // Never create a debug log file on click; only open if it already exists.
                if let Some(p) = log_path
                    && p.exists()
                {
                    platform::open_file_in_notepad(&p);
                }
            }
            CMD_OPEN_FOLDER => {
                let dir = TRAY_STATE
                    .with(|cell| cell.borrow().as_ref().map(|s| s.profile.data_dir.clone()));
                if let Some(d) = dir {
                    platform::open_folder_in_explorer(&d);
                }
            }
            CMD_UNINSTALL => {
                let install_dir = TRAY_STATE.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .filter(|s| s.profile.allow_os_integration())
                        .map(|s| s.profile.install_dir.clone())
                });
                if let Some(dir) = install_dir {
                    launch_uninstaller_off_thread(dir);
                }
            }
            CMD_EXIT => {
                shutdown_tray_and_settings(hwnd);
            }
            _ => {}
        }
    }

    fn send_engine_cmd(cmd: EngineCmd) {
        TRAY_STATE.with(|cell| {
            if let Some(ref state) = *cell.borrow() {
                let _ = state.engine_tx.send(cmd);
            }
        });
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_OP_PAUSE_HOURS => {
                let hours = (wparam.0 as u64).clamp(1, 24);
                send_engine_cmd(EngineCmd::PauseHours(hours));
                LRESULT(0)
            }
            WM_OP_RESUME => {
                send_engine_cmd(EngineCmd::Resume);
                LRESULT(0)
            }
            WM_OP_MINIMIZE_NOW => {
                send_engine_cmd(EngineCmd::MinimizeNow);
                LRESULT(0)
            }
            WM_OP_RELOAD_CONFIG => {
                send_engine_cmd(EngineCmd::ReloadConfig);
                LRESULT(0)
            }
            WM_OP_QUIT => {
                shutdown_tray_and_settings(hwnd);
                LRESULT(0)
            }
            WM_OP_STATE_CHANGED => {
                TRAY_STATE.with(|cell| {
                    if let Some(ref mut state) = *cell.borrow_mut() {
                        if let Ok(snap) = state.shared.lock() {
                            state.status_text = snap.status_text.clone();
                            state.is_manual_paused = snap.is_manual_paused;
                            state.show_tray_icon = snap.show_tray_icon;
                            state.log_enabled = snap.log_enabled;
                            state.taskbar_auto_hide = snap.taskbar_auto_hide;
                            state.available_update_version = snap.available_update_version.clone();
                        }
                        sync_tray_visuals(hwnd, state);
                    }
                });
                LRESULT(0)
            }
            WM_OP_STARTUP_STATE => {
                TRAY_STATE.with(|cell| {
                    if let Some(ref mut state) = *cell.borrow_mut() {
                        state.startup_enabled = wparam.0 != 0;
                    }
                });
                LRESULT(0)
            }
            WM_OP_TASKBAR_STATE => {
                TRAY_STATE.with(|cell| {
                    if let Some(ref mut state) = *cell.borrow_mut() {
                        state.taskbar_auto_hide = wparam.0 != 0;
                    }
                });
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let new_dpi = (wparam.0 & 0xFFFF).max(96);
                let sz = ((16 * new_dpi) / 96).clamp(16, 128);
                TRAY_STATE.with(|cell| {
                    if let Some(ref mut state) = *cell.borrow_mut() {
                        let new_active = create_monitor_tray_icon(sz, sz, false);
                        let new_paused = create_monitor_tray_icon(sz, sz, true);
                        let old_active = state.icon_active;
                        let old_paused = state.icon_paused;
                        state.icon_active = new_active;
                        state.icon_paused = new_paused;
                        sync_tray_visuals(hwnd, state);
                        // SAFETY: Destroys old HICON handles no longer referenced by Shell_NotifyIconW.
                        unsafe {
                            if !old_active.0.is_null() {
                                let _ = DestroyIcon(old_active);
                            }
                            if !old_paused.0.is_null() {
                                let _ = DestroyIcon(old_paused);
                            }
                        }
                    }
                });
                LRESULT(0)
            }
            WM_DEVICECHANGE => {
                if wparam.0 == DBT_DEVICEARRIVAL {
                    send_engine_cmd(EngineCmd::ResetControllerBackoff);
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == TRAY_RETRY_TIMER_ID {
                    TRAY_STATE.with(|cell| {
                        if let Some(ref mut state) = *cell.borrow_mut() {
                            if state.tray_icon_added || state.no_tray || !state.show_tray_icon {
                                cancel_tray_retry_timer(hwnd);
                                return;
                            }
                            state.tray_retry_count = state.tray_retry_count.saturating_add(1);
                            if add_tray_icon(
                                hwnd,
                                state.current_icon(),
                                state.profile.window_title(),
                                &state.status_text,
                            ) {
                                state.tray_icon_added = true;
                                state.tray_retry_count = 0;
                                cancel_tray_retry_timer(hwnd);
                            } else if state.tray_retry_count >= TRAY_RETRY_MAX_ATTEMPTS {
                                cancel_tray_retry_timer(hwnd);
                            }
                        }
                    });
                } else if wparam.0 == FLASH_CHECK_TIMER_ID {
                    // SAFETY: Cancels our one-shot debounced shell-flash timer on the tray window.
                    unsafe {
                        let _ = KillTimer(Some(hwnd), FLASH_CHECK_TIMER_ID);
                    }
                    TRAY_STATE.with(|cell| {
                        if let Some(ref mut state) = *cell.borrow_mut() {
                            state.flash_check_armed = false;
                        }
                    });
                    send_engine_cmd(EngineCmd::CheckTaskbarNow);
                }
                LRESULT(0)
            }
            WM_TRAYICON => {
                let event = (lparam.0 & 0xFFFF) as u32;
                if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                    let profile = TRAY_STATE.with(|cell| {
                        let mut borrow = cell.borrow_mut();
                        if let Some(ref mut state) = *borrow {
                            let now = Instant::now();
                            if state
                                .last_settings_open
                                .map(|prev| {
                                    now.saturating_duration_since(prev) < TRAY_CLICK_DEBOUNCE
                                })
                                .unwrap_or(false)
                            {
                                return None;
                            }
                            state.last_settings_open = Some(now);
                            return Some(state.profile.clone());
                        }
                        None
                    });
                    if let Some(prof) = profile {
                        launch_settings_off_thread(prof, false);
                    }
                } else if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                    show_context_menu(hwnd);
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let cmd = wparam.0 & 0xFFFF;
                handle_menu_command(hwnd, cmd);
                LRESULT(0)
            }
            WM_POWERBROADCAST_MSG => {
                if (wparam.0 == PBT_APMRESUMESUSPEND || wparam.0 == PBT_APMRESUMEAUTOMATIC)
                    && platform::get_taskbar_auto_hide()
                {
                    platform::ensure_taskbar_autohide_hidden();
                }
                LRESULT(1)
            }
            WM_DESTROY => {
                cancel_tray_retry_timer(hwnd);
                // SAFETY: Cleans up the debounced flash timer and shell-hook registration on destroy.
                unsafe {
                    let _ = KillTimer(Some(hwnd), FLASH_CHECK_TIMER_ID);
                    let _ = DeregisterShellHookWindow(hwnd);
                }
                remove_tray_icon(hwnd);
                close_settings_for_current_profile();
                send_engine_cmd(EngineCmd::Shutdown);
                platform::stop_real_input_tracker();
                // SAFETY: Signals the tray thread's Win32 message loop to exit cleanly.
                unsafe {
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            _ => {
                let shellhook_msg = WM_SHELLHOOK.load(Ordering::Acquire);
                if shellhook_msg != 0 && msg == shellhook_msg {
                    match wparam.0 {
                        HSHELL_FLASH => {
                            platform::record_flashing_hwnd(lparam.0);
                            let should_arm = TRAY_STATE.with(|cell| {
                                if let Some(ref mut state) = *cell.borrow_mut()
                                    && !state.flash_check_armed
                                {
                                    state.flash_check_armed = true;
                                    return true;
                                }
                                false
                            });
                            if should_arm {
                                // SAFETY: Arms a 1.5s one-shot timer so Explorer latches the flash
                                // before our engine worker clears it cleanly if idle-protected.
                                unsafe {
                                    let _ = SetTimer(
                                        Some(hwnd),
                                        FLASH_CHECK_TIMER_ID,
                                        FLASH_CHECK_DELAY_MS,
                                        None,
                                    );
                                }
                            }
                        }
                        HSHELL_WINDOWACTIVATED
                        | HSHELL_RUDEAPPACTIVATED
                        | HSHELL_WINDOWDESTROYED => {
                            platform::clear_flashing_hwnd(lparam.0);
                        }
                        _ => {}
                    }
                    return LRESULT(0);
                }
                let taskbar_msg = WM_TASKBAR_CREATED.load(Ordering::Acquire);
                if taskbar_msg != 0 && msg == taskbar_msg {
                    TRAY_STATE.with(|cell| {
                        if let Some(ref mut state) = *cell.borrow_mut() {
                            state.tray_icon_added = false;
                            state.tray_retry_count = 0;
                            sync_tray_visuals(hwnd, state);
                        }
                    });
                    if platform::get_taskbar_auto_hide() {
                        platform::ensure_taskbar_autohide_hidden();
                    }
                    return LRESULT(0);
                }
                // SAFETY: Standard Win32 default window procedure forwarding for unhandled messages.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }

    fn publish_engine_update(
        engine: &MonitorEngine,
        shm: Option<&ShmWriter>,
        shared: &Arc<Mutex<SharedTraySnapshot>>,
        tray_hwnd_raw: isize,
    ) {
        let rt = engine.snapshot_runtime_state();
        if let Some(writer) = shm {
            writer.publish(&rt);
        }
        if let Ok(mut snap) = shared.lock() {
            snap.status_text = engine.status_text().to_string();
            snap.is_manual_paused = engine.is_manual_paused;
            snap.show_tray_icon = engine.config.show_tray_icon;
            snap.log_enabled = engine.config.log_enabled;
            snap.taskbar_auto_hide = rt.taskbar_auto_hide;
        }
        let target = HWND(tray_hwnd_raw as *mut core::ffi::c_void);
        // SAFETY: Non-blocking PostMessageW notifies the tray thread to refresh icon/tooltip.
        unsafe {
            let _ = PostMessageW(Some(target), WM_OP_STATE_CHANGED, WPARAM(0), LPARAM(0));
        }
    }

    fn spawn_quiet_update_check(
        channel: crate::config::UpdateChannel,
        mode: crate::profile::AppMode,
        shared: Arc<Mutex<SharedTraySnapshot>>,
        tray_hwnd_raw: isize,
    ) {
        if !updater::has_pinned_release_key() {
            return;
        }
        if UPDATE_CHECK_IN_FLIGHT
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("oledprotect-update-check".to_string())
            .spawn(move || {
                struct ResetFlag;
                impl Drop for ResetFlag {
                    fn drop(&mut self) {
                        UPDATE_CHECK_IN_FLIGHT.store(false, Ordering::Release);
                    }
                }
                let _reset = ResetFlag;

                if let Ok(outcome) = updater::check_for_updates(channel, mode) {
                    let next_ver = match outcome {
                        UpdateCheckOutcome::UpdateAvailable(rel) => Some(rel.version_tag),
                        UpdateCheckOutcome::UpToDate => None,
                    };
                    if let Ok(mut snap) = shared.lock() {
                        snap.available_update_version = next_ver;
                    }
                    let target = HWND(tray_hwnd_raw as *mut core::ffi::c_void);
                    // SAFETY: Posts non-blocking state refresh to tray window.
                    unsafe {
                        let _ =
                            PostMessageW(Some(target), WM_OP_STATE_CHANGED, WPARAM(0), LPARAM(0));
                    }
                }
            });
    }

    fn engine_worker_loop(
        profile: RuntimeProfile,
        rx: mpsc::Receiver<EngineCmd>,
        shared: Arc<Mutex<SharedTraySnapshot>>,
        tray_hwnd_raw: isize,
        done_tx: mpsc::SyncSender<()>,
    ) {
        struct NotifyDone(mpsc::SyncSender<()>);
        impl Drop for NotifyDone {
            fn drop(&mut self) {
                let _ = self.0.try_send(());
            }
        }
        let _notify_done = NotifyDone(done_tx);

        let mut engine = MonitorEngine::new(profile.clone());
        let shm = ShmWriter::create(profile.shm_mapping_name());

        engine.log(&format!(
            "INFO {} v{} daemon started (idleTimeout={}s, poll={}s)",
            profile.window_title(),
            crate::profile::APP_VERSION,
            engine.config.idle_timeout_seconds,
            engine.config.poll_interval_seconds,
        ));

        let _ = engine.tick();
        publish_engine_update(&engine, shm.as_ref(), &shared, tray_hwnd_raw);

        let mut last_update_check: Option<Instant> = None;
        if engine.config.auto_check_updates {
            last_update_check = Some(Instant::now());
            spawn_quiet_update_check(
                engine.config.update_channel,
                profile.mode,
                Arc::clone(&shared),
                tray_hwnd_raw,
            );
        }

        loop {
            let wait = Duration::from_secs(u64::from(engine.config.poll_interval_seconds.max(1)));
            match rx.recv_timeout(wait) {
                Ok(EngineCmd::PauseHours(hours)) => {
                    engine.pause_for_hours(hours);
                    publish_engine_update(&engine, shm.as_ref(), &shared, tray_hwnd_raw);
                }
                Ok(EngineCmd::Resume) => {
                    engine.resume();
                    let _ = engine.tick();
                    publish_engine_update(&engine, shm.as_ref(), &shared, tray_hwnd_raw);
                }
                Ok(EngineCmd::MinimizeNow) => {
                    let count = engine.run_minimize_sweep();
                    engine.log(&format!(
                        "INFO Manual/IPC Minimize All -> {count} window(s)."
                    ));
                    publish_engine_update(&engine, shm.as_ref(), &shared, tray_hwnd_raw);
                }
                Ok(EngineCmd::ReloadConfig) => {
                    if engine.reload_config_now() {
                        engine.log(&format!(
                            "INFO IPC reloaded config (idleTimeout={}s, poll={}s, tray={})",
                            engine.config.idle_timeout_seconds,
                            engine.config.poll_interval_seconds,
                            engine.config.show_tray_icon
                        ));
                    }
                    publish_engine_update(&engine, shm.as_ref(), &shared, tray_hwnd_raw);
                }
                Ok(EngineCmd::ResetControllerBackoff) => {
                    engine.reset_controller_backoff();
                }
                Ok(EngineCmd::CheckTaskbarNow) => {
                    engine.handle_shell_flash_check();
                }
                Ok(EngineCmd::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    engine.log("INFO Daemon shutting down cleanly.");
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let _ = engine.tick();
                    publish_engine_update(&engine, shm.as_ref(), &shared, tray_hwnd_raw);
                    if engine.config.auto_check_updates
                        && last_update_check
                            .map(|t| t.elapsed() >= UPDATE_CHECK_INTERVAL)
                            .unwrap_or(true)
                    {
                        last_update_check = Some(Instant::now());
                        spawn_quiet_update_check(
                            engine.config.update_channel,
                            profile.mode,
                            Arc::clone(&shared),
                            tray_hwnd_raw,
                        );
                    }
                }
            }
        }
    }

    /// Ensures the 0 MB VRAM background tray daemon is running for `profile` (idempotent;
    /// used when `--settings` is launched directly while the daemon is not yet running).
    pub fn ensure_daemon_running(profile: &RuntimeProfile) {
        if platform::is_named_window_present(profile.tray_wnd_class()) {
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            let mut cmd = Command::new(exe);
            cmd.arg("--background")
                .arg("--config")
                .arg(&profile.config_path);
            if profile.debug_cli {
                cmd.arg("--debug");
            }
            let _ = cmd.spawn();
        }
    }

    pub fn run_daemon(profile: RuntimeProfile, no_tray: bool, open_ui_on_start: bool) {
        // 1. Acquire single-instance mutex FIRST before spawning threads or reading config.
        let Some(instance_guard) =
            platform::acquire_single_instance_guard(profile.single_instance_mutex())
        else {
            // Daemon is already running: on interactive user launch (Start Menu / double-click),
            // immediately open or focus the Settings window instead of silently doing nothing.
            if open_ui_on_start {
                open_or_focus_settings_sync(&profile, false);
            }
            return;
        };

        if profile.allow_os_integration() {
            installer::prune_stale_temp_cleanup_helpers();
        }

        // 2. Start dedicated Raw Input idle tracker thread.
        platform::start_real_input_tracker(profile.raw_input_wnd_class());

        // 3. Enable Win11 dark context menus and register Explorer TaskbarCreated + SHELLHOOK messages.
        enable_native_dark_menus();
        let taskbar_created_name = to_wide("TaskbarCreated");
        // SAFETY: `taskbar_created_name` is a valid NUL-terminated UTF-16 message name.
        let taskbar_created_msg =
            unsafe { RegisterWindowMessageW(PCWSTR(taskbar_created_name.as_ptr())) };
        WM_TASKBAR_CREATED.store(taskbar_created_msg, Ordering::Release);

        let shellhook_name = to_wide("SHELLHOOK");
        // SAFETY: `shellhook_name` is a valid NUL-terminated UTF-16 message name.
        let shellhook_msg = unsafe { RegisterWindowMessageW(PCWSTR(shellhook_name.as_ptr())) };
        WM_SHELLHOOK.store(shellhook_msg, Ordering::Release);

        // 4. Create hidden top-level WS_OVERLAPPED tray host window.
        let hinst: HINSTANCE =
            // SAFETY: Passing None returns the current module handle.
            unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
        let class_name = to_wide(profile.tray_wnd_class());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        // SAFETY: Registers the tray host window class with valid callback and UTF-16 class name.
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        // SAFETY: Creates hidden top-level WS_OVERLAPPED window so TaskbarCreated broadcasts,
        // SHELLHOOK (HSHELL_FLASH), and Settings IPC PostMessageW are delivered reliably.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(class_name.as_ptr()),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinst),
                None,
            )
        };

        let Ok(hwnd) = hwnd else {
            platform::stop_real_input_tracker();
            return;
        };

        // SAFETY: Registers our top-level tray host window to receive real-time HSHELL_FLASH
        // notifications so orange taskbar alerts (Steam, Discord, etc.) are tracked by exact HWND.
        unsafe {
            let _ = RegisterShellHookWindow(hwnd);
        }

        // SAFETY: Queries standard small-icon metrics for HiDPI tray icon rendering.
        let (icon_w, icon_h) = unsafe {
            (
                GetSystemMetrics(SM_CXSMICON).max(16) as usize,
                GetSystemMetrics(SM_CYSMICON).max(16) as usize,
            )
        };
        let icon_active = create_monitor_tray_icon(icon_w, icon_h, false);
        let icon_paused = create_monitor_tray_icon(icon_w, icon_h, true);

        let initial_taskbar = platform::get_taskbar_auto_hide();
        let initial_status = "Active".to_string();
        let shared = Arc::new(Mutex::new(SharedTraySnapshot {
            status_text: initial_status.clone(),
            is_manual_paused: false,
            show_tray_icon: true,
            log_enabled: false,
            taskbar_auto_hide: initial_taskbar,
            available_update_version: None,
        }));

        let (engine_tx, engine_rx) = mpsc::channel::<EngineCmd>();
        let (done_tx, done_rx) = mpsc::sync_channel::<()>(1);
        let hwnd_raw = hwnd.0 as isize;

        let tray_icon_added = if !no_tray {
            let added = add_tray_icon(hwnd, icon_active, profile.window_title(), &initial_status);
            if !added {
                arm_tray_retry_timer(hwnd);
            }
            added
        } else {
            false
        };

        let initial_open_ui = open_ui_on_start
            && !crate::config::AppConfig::load_from_file(&profile.config_path)
                .map(|cfg| cfg.start_minimized_to_tray)
                .unwrap_or(false);

        TRAY_STATE.with(|cell| {
            *cell.borrow_mut() = Some(TrayState {
                profile: profile.clone(),
                shared: Arc::clone(&shared),
                engine_tx: engine_tx.clone(),
                status_text: initial_status,
                is_manual_paused: false,
                show_tray_icon: true,
                log_enabled: false,
                startup_enabled: false,
                taskbar_auto_hide: platform::get_taskbar_auto_hide(),
                available_update_version: None,
                icon_active,
                icon_paused,
                no_tray,
                tray_icon_added,
                tray_retry_count: 0,
                flash_check_armed: false,
                last_settings_open: if initial_open_ui {
                    Some(Instant::now())
                } else {
                    None
                },
            });
        });

        // 5. Spawn dedicated `oledprotect-engine` worker thread (off tray thread).
        let engine_profile = profile.clone();
        let engine_shared = Arc::clone(&shared);
        let engine_handle = std::thread::Builder::new()
            .name("oledprotect-engine".to_string())
            .spawn(move || {
                engine_worker_loop(engine_profile, engine_rx, engine_shared, hwnd_raw, done_tx)
            })
            .ok();

        // 6. Query Windows startup status asynchronously if OS integration is enabled.
        if profile.allow_os_integration() {
            let _ = std::thread::Builder::new()
                .name("oledprotect-startup-probe".to_string())
                .spawn(move || {
                    let enabled = installer::is_startup_enabled();
                    let target = HWND(hwnd_raw as *mut core::ffi::c_void);
                    // SAFETY: Posts async startup status result back to tray window.
                    unsafe {
                        let _ = PostMessageW(
                            Some(target),
                            WM_OP_STARTUP_STATE,
                            WPARAM(usize::from(enabled)),
                            LPARAM(0),
                        );
                    }
                });
        }

        // On interactive launch (Start Menu / double-click EXE), open the Settings window right
        // away unless the user opted into `start_minimized_to_tray` (in which case launching a
        // second time while already running still opens/focuses Settings).
        if initial_open_ui {
            launch_settings_off_thread(profile.clone(), false);
        }

        // 7. Standard Win32 message loop checking `r <= 0` (fixes GetMessageW -1 infinite spin).
        // SAFETY: `msg` is stack-allocated and dispatched strictly on this window's owning thread.
        unsafe {
            let mut msg = MSG::default();
            loop {
                let r = GetMessageW(&mut msg, None, 0, 0).0;
                if r <= 0 {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        // 8. Clean bounded shutdown: close any open Settings window, stop engine worker + Raw Input,
        //    destroy GDI icons, and release the single-instance guard so Exit never hangs.
        let _ = platform::close_existing_settings_window(
            profile.window_title(),
            profile.expected_process_stem(),
        );
        let _ = engine_tx.send(EngineCmd::Shutdown);
        drop(engine_tx);
        platform::stop_real_input_tracker();

        let engine_stopped_cleanly = if let Some(handle) = engine_handle {
            if done_rx.recv_timeout(Duration::from_millis(1500)).is_ok() {
                let _ = handle.join();
                true
            } else {
                false
            }
        } else {
            true
        };

        TRAY_STATE.with(|cell| {
            if let Some(state) = cell.borrow_mut().take() {
                // SAFETY: Destroys HICON handles owned by TrayState after message loop exits.
                unsafe {
                    if !state.icon_active.0.is_null() {
                        let _ = DestroyIcon(state.icon_active);
                    }
                    if !state.icon_paused.0.is_null() {
                        let _ = DestroyIcon(state.icon_paused);
                    }
                }
            }
        });

        drop(instance_guard);
        if !engine_stopped_cleanly {
            std::process::exit(0);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_tray {
    use super::*;

    pub fn ensure_daemon_running(_profile: &RuntimeProfile) {}

    pub fn run_daemon(_profile: RuntimeProfile, _no_tray: bool, _open_ui_on_start: bool) {
        eprintln!("OLEDProtect tray daemon is only supported on Windows.");
    }
}

pub use win_tray::{ensure_daemon_running, run_daemon};
