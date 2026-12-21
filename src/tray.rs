// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Ultra-lightweight native Win32 system tray daemon (0 MB GPU memory while running).
// Spawns `StillGuard.exe --settings` on demand to open the GPU-accelerated GPUI UI.

use crate::engine::MonitorEngine;

#[cfg(target_os = "windows")]
mod win_tray {
    use super::*;
    use crate::installer;
    use crate::platform;
    use std::cell::RefCell;
    use std::ffi::OsStr;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::process::Command;
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT,
        WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, HBITMAP};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
        HICON, HWND_MESSAGE, ICONINFO, KillTimer, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING,
        MF_UNCHECKED, MSG, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer,
        TPM_BOTTOMALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE,
        WINDOW_STYLE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK, WM_RBUTTONUP,
        WM_TIMER, WM_USER, WNDCLASSW,
    };
    use windows::core::PCWSTR;

    const WM_TRAYICON: u32 = WM_USER + 1;
    const TIMER_ID: usize = 1;
    const TRAY_UID: u32 = 1001;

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

    struct TrayState {
        engine: MonitorEngine,
        status_text: String,
        icon: HICON,
        current_interval_ms: u32,
    }

    thread_local! {
        static TRAY_STATE: RefCell<Option<TrayState>> = const { RefCell::new(None) };
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn create_monitor_tray_icon() -> HICON {
        // Programmatic 16x16 BGRA dark-teal OLED monitor icon (zero external .ico dependency)
        const W: usize = 16;
        const H: usize = 16;
        let mut bgra = vec![0u8; W * H * 4];
        let mut set_px = |x: usize, y: usize, r: u8, g: u8, b: u8, a: u8| {
            if x < W && y < H {
                let idx = (y * W + x) * 4;
                bgra[idx] = b;
                bgra[idx + 1] = g;
                bgra[idx + 2] = r;
                bgra[idx + 3] = a;
            }
        };

        // Screen interior (#0E1219)
        for y in 2..=11 {
            for x in 1..=14 {
                set_px(x, y, 14, 18, 25, 255);
            }
        }
        // OLED emerald-teal bezel (#1DD89C)
        for x in 1..=14 {
            set_px(x, 2, 29, 216, 156, 255);
            set_px(x, 11, 29, 216, 156, 255);
        }
        for y in 2..=11 {
            set_px(1, y, 29, 216, 156, 255);
            set_px(14, y, 29, 216, 156, 255);
        }
        // Center glowing dot (#34E8AE)
        for y in 5..=8 {
            for x in 6..=9 {
                set_px(x, y, 52, 232, 174, 255);
            }
        }
        // Stand base
        for x in 5..=10 {
            set_px(x, 13, 29, 216, 156, 255);
        }
        set_px(7, 12, 29, 216, 156, 255);
        set_px(8, 12, 29, 216, 156, 255);

        unsafe {
            let color_bmp: HBITMAP = CreateBitmap(W as i32, H as i32, 1, 32, Some(bgra.as_ptr().cast()));
            let mask_bits = [0u8; 32];
            let mask_bmp: HBITMAP = CreateBitmap(W as i32, H as i32, 1, 1, Some(mask_bits.as_ptr().cast()));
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

    fn update_tray_tooltip(hwnd: HWND, icon: HICON, status: &str) {
        let full = format!("StillGuard: {status}");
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
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn launch_settings_ui(config_path: &std::path::Path) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe)
                .arg("--settings")
                .arg("--config")
                .arg(config_path)
                .spawn();
        }
    }

    fn show_context_menu(hwnd: HWND) {
        TRAY_STATE.with(|cell| {
            let borrow = cell.borrow();
            let Some(ref state) = *borrow else {
                return;
            };
            unsafe {
                let Ok(menu) = CreatePopupMenu() else {
                    return;
                };
                let status_line = to_wide(&format!("Status: {}", state.status_text));
                let open_settings = to_wide("Open StillGuard Settings...");
                let pause_lbl = to_wide(if state.engine.is_manual_paused {
                    "Resume Protection"
                } else {
                    "Pause for 1 Hour"
                });
                let min_now = to_wide("Minimize All Now");
                let taskbar_lbl = to_wide("Auto-Hide Taskbar");
                let startup_lbl = to_wide("Start with Windows");
                let log_lbl = to_wide("Open Activity Log");
                let folder_lbl = to_wide("Open App Folder");
                let uninstall_lbl = to_wide("Uninstall StillGuard...");
                let exit_lbl = to_wide("Exit StillGuard");

                let tb_flag = if platform::get_taskbar_auto_hide() {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
                let st_flag = if installer::is_startup_enabled() {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };

                let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, CMD_STATUS, PCWSTR(status_line.as_ptr()));
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                let _ = AppendMenuW(menu, MF_STRING, CMD_SETTINGS, PCWSTR(open_settings.as_ptr()));
                let _ = AppendMenuW(menu, MF_STRING, CMD_PAUSE, PCWSTR(pause_lbl.as_ptr()));
                let _ = AppendMenuW(menu, MF_STRING, CMD_MINIMIZE_NOW, PCWSTR(min_now.as_ptr()));
                let _ = AppendMenuW(menu, MF_STRING | tb_flag, CMD_TASKBAR, PCWSTR(taskbar_lbl.as_ptr()));
                let _ = AppendMenuW(menu, MF_STRING | st_flag, CMD_STARTUP, PCWSTR(startup_lbl.as_ptr()));
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                let _ = AppendMenuW(menu, MF_STRING, CMD_OPEN_LOG, PCWSTR(log_lbl.as_ptr()));
                let _ = AppendMenuW(menu, MF_STRING, CMD_OPEN_FOLDER, PCWSTR(folder_lbl.as_ptr()));
                let _ = AppendMenuW(menu, MF_STRING, CMD_UNINSTALL, PCWSTR(uninstall_lbl.as_ptr()));
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, PCWSTR(exit_lbl.as_ptr()));

                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = SetForegroundWindow(hwnd);
                let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, Some(0), hwnd, None);
                let _ = DestroyMenu(menu);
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
            WM_TIMER => {
                TRAY_STATE.with(|cell| {
                    if let Some(ref mut state) = *cell.borrow_mut() {
                        state.status_text = state.engine.tick();
                        update_tray_tooltip(hwnd, state.icon, &state.status_text);
                        let desired_ms = state.engine.config.poll_interval_seconds.max(1) * 1000;
                        if desired_ms != state.current_interval_ms {
                            state.current_interval_ms = desired_ms;
                            unsafe {
                                let _ = KillTimer(Some(hwnd), TIMER_ID);
                                let _ = SetTimer(Some(hwnd), TIMER_ID, desired_ms, None);
                            }
                        }
                    }
                });
                LRESULT(0)
            }
            WM_TRAYICON => {
                let event = (lparam.0 & 0xFFFF) as u32;
                if event == WM_LBUTTONDBLCLK {
                    TRAY_STATE.with(|cell| {
                        if let Some(ref state) = *cell.borrow() {
                            launch_settings_ui(state.engine.config_path());
                        }
                    });
                } else if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                    show_context_menu(hwnd);
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let cmd = wparam.0 & 0xFFFF;
                match cmd {
                    CMD_SETTINGS => {
                        TRAY_STATE.with(|cell| {
                            if let Some(ref state) = *cell.borrow() {
                                launch_settings_ui(state.engine.config_path());
                            }
                        });
                    }
                    CMD_PAUSE => {
                        TRAY_STATE.with(|cell| {
                            if let Some(ref mut state) = *cell.borrow_mut() {
                                if state.engine.is_manual_paused {
                                    state.engine.resume();
                                    state.status_text = "Active".to_string();
                                } else {
                                    state.engine.pause_for_hours(1);
                                    state.status_text = "Paused (60m left)".to_string();
                                }
                                update_tray_tooltip(hwnd, state.icon, &state.status_text);
                            }
                        });
                    }
                    CMD_MINIMIZE_NOW => {
                        TRAY_STATE.with(|cell| {
                            if let Some(ref state) = *cell.borrow() {
                                let count = state.engine.minimize_all_apps();
                                state.engine.log(
                                    "INFO",
                                    &format!("Manual Minimize All -> {count} window(s)."),
                                );
                            }
                        });
                    }
                    CMD_TASKBAR => {
                        let next = !platform::get_taskbar_auto_hide();
                        platform::set_taskbar_auto_hide(next);
                        TRAY_STATE.with(|cell| {
                            if let Some(ref state) = *cell.borrow() {
                                state.engine.log(
                                    "INFO",
                                    &format!(
                                        "User toggled taskbar auto-hide: {}",
                                        if next { "ON" } else { "OFF" }
                                    ),
                                );
                            }
                        });
                    }
                    CMD_STARTUP => {
                        let next = !installer::is_startup_enabled();
                        let _ = installer::set_startup_enabled(next, None);
                        TRAY_STATE.with(|cell| {
                            if let Some(ref state) = *cell.borrow() {
                                state.engine.log(
                                    "INFO",
                                    &format!(
                                        "User toggled Windows startup: {}",
                                        if next { "ON" } else { "OFF" }
                                    ),
                                );
                            }
                        });
                    }
                    CMD_OPEN_LOG => {
                        TRAY_STATE.with(|cell| {
                            if let Some(ref state) = *cell.borrow() {
                                if !state.engine.log_path().exists() {
                                    state.engine.log("INFO", "Activity log opened by user.");
                                }
                                platform::open_file_in_notepad(state.engine.log_path());
                            }
                        });
                    }
                    CMD_OPEN_FOLDER => {
                        TRAY_STATE.with(|cell| {
                            if let Some(ref state) = *cell.borrow() {
                                platform::open_folder_in_explorer(state.engine.app_dir());
                            }
                        });
                    }
                    CMD_UNINSTALL => {
                        if let Ok(exe) = std::env::current_exe() {
                            let _ = Command::new(exe).arg("--uninstall").spawn();
                        }
                        unsafe {
                            let _ = DestroyWindow(hwnd);
                        }
                    }
                    CMD_EXIT => {
                        TRAY_STATE.with(|cell| {
                            if let Some(ref state) = *cell.borrow() {
                                state.engine.log("INFO", "Exited by user from tray.");
                            }
                        });
                        unsafe {
                            let _ = DestroyWindow(hwnd);
                        }
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_ID);
                    let nid = NOTIFYICONDATAW {
                        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                        hWnd: hwnd,
                        uID: TRAY_UID,
                        ..Default::default()
                    };
                    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    pub fn run_daemon(mut engine: MonitorEngine, no_tray: bool) {
        let mutex_name = to_wide(r"Local\StillGuard_SingleInstance");
        let mutex = unsafe { CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())) };
        let Ok(mutex_handle) = mutex else {
            return;
        };
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            engine.log(
                "INFO",
                "Another instance of StillGuard is already running. Exiting duplicate.",
            );
            unsafe {
                let _ = CloseHandle(mutex_handle);
            }
            return;
        }

        let pid_file = engine.app_dir().join("oled_protect.pid");
        let _ = std::fs::write(&pid_file, std::process::id().to_string());

        let use_tray = !no_tray && engine.config.show_tray_icon;
        engine.log(
            "INFO",
            &format!(
                "StillGuard started (idleTimeout={}s, poll={}s, tray={})",
                engine.config.idle_timeout_seconds, engine.config.poll_interval_seconds, use_tray
            ),
        );

        if !use_tray {
            loop {
                let _ = engine.tick();
                let secs = u64::from(engine.config.poll_interval_seconds.max(1));
                std::thread::sleep(std::time::Duration::from_secs(secs));
            }
        }

        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let class_name = to_wide("StillGuardTrayHostWnd");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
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

            if let Ok(hwnd) = hwnd {
                let icon = create_monitor_tray_icon();
                let initial_status = engine.tick();
                let interval_ms = engine.config.poll_interval_seconds.max(1) * 1000;

                let mut nid = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: hwnd,
                    uID: TRAY_UID,
                    uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                    uCallbackMessage: WM_TRAYICON,
                    hIcon: icon,
                    ..Default::default()
                };
                set_tray_tip(&mut nid, &format!("StillGuard: {initial_status}"));
                let _ = Shell_NotifyIconW(NIM_ADD, &nid);

                TRAY_STATE.with(|cell| {
                    *cell.borrow_mut() = Some(TrayState {
                        engine,
                        status_text: initial_status,
                        icon,
                        current_interval_ms: interval_ms,
                    });
                });

                let _ = SetTimer(Some(hwnd), TIMER_ID, interval_ms, None);

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                TRAY_STATE.with(|cell| {
                    if let Some(state) = cell.borrow_mut().take() {
                        if !state.icon.0.is_null() {
                            let _ = DestroyIcon(state.icon);
                        }
                    }
                });
            }

            let _ = std::fs::remove_file(&pid_file);
            let _ = CloseHandle(mutex_handle);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_tray {
    use super::*;
    pub fn run_daemon(_engine: MonitorEngine, _no_tray: bool) {
        eprintln!("StillGuard tray daemon runs on Windows.");
    }
}

pub use win_tray::run_daemon;
