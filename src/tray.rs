// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Ultra-lightweight native Win32 system tray daemon (0 MB GPU memory while running).
// Spawns `StillGuard.exe --settings` on demand to open the GPU-accelerated GPUI UI.

use crate::engine::MonitorEngine;

#[cfg(target_os = "windows")]
mod win_tray {
    use super::*;
    use crate::installer;
    use crate::ipc;
    use crate::platform;
    use std::cell::RefCell;
    use std::ffi::OsStr;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::process::Command;
    use std::sync::atomic::{AtomicU32, Ordering};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT,
        WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, HBITMAP};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
        GetSystemMetrics, HICON, ICONINFO, IDYES, KillTimer, MB_ICONWARNING, MB_YESNO, MF_CHECKED,
        MF_GRAYED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, MessageBoxW, PostMessageW,
        PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
        SetForegroundWindow, SetTimer, TPM_BOTTOMALIGN, TPM_RIGHTBUTTON, TrackPopupMenu,
        TranslateMessage, WINDOW_EX_STYLE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY,
        WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP, WM_TIMER, WM_USER, WNDCLASSW, WS_OVERLAPPED,
    };
    use windows::core::{PCSTR, PCWSTR};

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

    static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

    struct TrayState {
        engine: MonitorEngine,
        status_text: String,
        icon_active: HICON,
        icon_paused: HICON,
        current_interval_ms: u32,
        startup_enabled: bool,
        no_tray: bool,
        tray_icon_added: bool,
    }

    impl TrayState {
        fn current_icon(&self) -> HICON {
            if self.engine.is_manual_paused {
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

    fn create_monitor_tray_icon(width: usize, height: usize, paused: bool) -> HICON {
        // Programmatic HiDPI BGRA OLED monitor icon (Emerald active / Amber paused; zero external .ico dependency)
        let w = width.clamp(16, 128);
        let h = height.clamp(16, 128);
        let mut bgra = vec![0u8; w * h * 4];
        let mut set_px = |x: usize, y: usize, r: u8, g: u8, b: u8, a: u8| {
            if x < w && y < h {
                let idx = (y * w + x) * 4;
                bgra[idx] = b;
                bgra[idx + 1] = g;
                bgra[idx + 2] = r;
                bgra[idx + 3] = a;
            }
        };

        let (bg_r, bg_g, bg_b) = if paused { (18, 14, 8) } else { (10, 14, 18) };
        let (bz_r, bz_g, bz_b) = if paused { (245, 158, 11) } else { (29, 216, 156) };
        let (gl_r, gl_g, gl_b) = if paused { (251, 191, 36) } else { (52, 232, 174) };

        let border = (w / 16).max(1);
        let bx0 = (w / 16).max(1);
        let bx1 = w - 1 - bx0;
        let by0 = (h * 2) / 16;
        let by1 = (h * 11) / 16;

        // Screen interior
        for y in by0..=by1 {
            for x in bx0..=bx1 {
                set_px(x, y, bg_r, bg_g, bg_b, 255);
            }
        }
        // OLED bezel
        for t in 0..border {
            for x in bx0..=bx1 {
                set_px(x, by0 + t, bz_r, bz_g, bz_b, 255);
                set_px(x, by1.saturating_sub(t), bz_r, bz_g, bz_b, 255);
            }
            for y in by0..=by1 {
                set_px(bx0 + t, y, bz_r, bz_g, bz_b, 255);
                set_px(bx1.saturating_sub(t), y, bz_r, bz_g, bz_b, 255);
            }
        }
        // Center indicator: pause bars when paused, glowing OLED dot when active
        let cy0 = (h * 5) / 16;
        let cy1 = (h * 9) / 16;
        if paused {
            let l0 = (w * 5) / 16;
            let l1 = (w * 7) / 16;
            let r0 = (w * 9) / 16;
            let r1 = (w * 11) / 16;
            for y in cy0..cy1 {
                for x in l0..l1 {
                    set_px(x, y, gl_r, gl_g, gl_b, 255);
                }
                for x in r0..r1 {
                    set_px(x, y, gl_r, gl_g, gl_b, 255);
                }
            }
        } else {
            let cx0 = (w * 6) / 16;
            let cx1 = (w * 10) / 16;
            for y in cy0..cy1 {
                for x in cx0..cx1 {
                    set_px(x, y, gl_r, gl_g, gl_b, 255);
                }
            }
        }
        // Stand stem and base
        let stem_x0 = (w * 7) / 16;
        let stem_x1 = (w * 9) / 16;
        let stand_y0 = (h * 13) / 16;
        let stand_y1 = (stand_y0 + border).min(h);
        for y in (by1 + 1)..stand_y0 {
            for x in stem_x0..stem_x1 {
                set_px(x, y, bz_r, bz_g, bz_b, 255);
            }
        }
        let base_x0 = (w * 5) / 16;
        let base_x1 = (w * 11) / 16;
        for y in stand_y0..stand_y1 {
            for x in base_x0..base_x1 {
                set_px(x, y, bz_r, bz_g, bz_b, 255);
            }
        }

        let mask_stride = w.div_ceil(16) * 2;
        let mask_bits = vec![0u8; mask_stride * h];

        // SAFETY: `bgra` has `w * h * 4` bytes (32 bpp) and `mask_bits` has `mask_stride * h` bytes
        // (1 bpp WORD-aligned rows); both GDI bitmaps are deleted after `CreateIconIndirect` copies them.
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

    fn build_nid(hwnd: HWND, icon: HICON, status: &str) -> NOTIFYICONDATAW {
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
        nid
    }

    fn add_tray_icon(hwnd: HWND, icon: HICON, status: &str) -> bool {
        let nid = build_nid(hwnd, icon, status);
        // SAFETY: `nid` has valid `cbSize`, `hWnd`, `hIcon`, and null-terminated `szTip`.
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

    fn update_tray_tooltip(hwnd: HWND, icon: HICON, status: &str) {
        let nid = build_nid(hwnd, icon, status);
        // SAFETY: `nid` has valid `cbSize`, `hWnd`, `hIcon`, and null-terminated `szTip`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn sync_tray_and_timer(hwnd: HWND, state: &mut TrayState) {
        let want_tray = !state.no_tray && state.engine.config.show_tray_icon;
        let icon = state.current_icon();
        if want_tray && !state.tray_icon_added {
            state.tray_icon_added = add_tray_icon(hwnd, icon, &state.status_text);
        } else if !want_tray && state.tray_icon_added {
            remove_tray_icon(hwnd);
            state.tray_icon_added = false;
        } else if want_tray {
            update_tray_tooltip(hwnd, icon, &state.status_text);
        }

        let desired_ms = state.engine.config.poll_interval_seconds.max(1) * 1000;
        if desired_ms != state.current_interval_ms {
            state.current_interval_ms = desired_ms;
            // SAFETY: `hwnd` is our valid tray window handle; re-arming `TIMER_ID` with `desired_ms`.
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_ID);
                let _ = SetTimer(Some(hwnd), TIMER_ID, desired_ms, None);
            }
        }
    }

    fn publish_runtime_state(state: &TrayState) {
        let snapshot = state
            .engine
            .snapshot_runtime_state(state.status_text.clone());
        ipc::write_runtime_state(state.engine.app_dir(), &snapshot);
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
        // Snapshot fields and release the RefCell borrow BEFORE TrackPopupMenu's modal loop
        // so incoming WM_TIMER / IPC messages cannot cause a RefCell re-entrancy panic.
        let snapshot = TRAY_STATE.with(|cell| {
            let borrow = cell.borrow();
            borrow.as_ref().map(|state| {
                (
                    state.status_text.clone(),
                    state.engine.is_manual_paused,
                    state.startup_enabled,
                )
            })
        });
        let Some((status_text, is_manual_paused, startup_enabled)) = snapshot else {
            return;
        };

        let status_line = to_wide(&format!("Status: {status_text}"));
        let open_settings = to_wide("Open StillGuard Settings...");
        let pause_lbl = to_wide(if is_manual_paused {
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
        let st_flag = if startup_enabled {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };

        // SAFETY: All UTF-16 menu labels remain alive across AppendMenuW; TrackPopupMenu is paired
        // with SetForegroundWindow and PostMessageW(WM_NULL) (KB135788), and HMENU is destroyed.
        unsafe {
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
            let _ = AppendMenuW(menu, MF_STRING, CMD_SETTINGS, PCWSTR(open_settings.as_ptr()));
            let _ = AppendMenuW(menu, MF_STRING, CMD_PAUSE, PCWSTR(pause_lbl.as_ptr()));
            let _ = AppendMenuW(menu, MF_STRING, CMD_MINIMIZE_NOW, PCWSTR(min_now.as_ptr()));
            let _ = AppendMenuW(
                menu,
                MF_STRING | tb_flag,
                CMD_TASKBAR,
                PCWSTR(taskbar_lbl.as_ptr()),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING | st_flag,
                CMD_STARTUP,
                PCWSTR(startup_lbl.as_ptr()),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, CMD_OPEN_LOG, PCWSTR(log_lbl.as_ptr()));
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_OPEN_FOLDER,
                PCWSTR(folder_lbl.as_ptr()),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_UNINSTALL,
                PCWSTR(uninstall_lbl.as_ptr()),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, PCWSTR(exit_lbl.as_ptr()));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                Some(0),
                hwnd,
                None,
            );
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
        }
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
                        sync_tray_and_timer(hwnd, state);
                        publish_runtime_state(state);
                    }
                });
                LRESULT(0)
            }
            ipc::WM_SG_PAUSE_HOURS => {
                let hours = (wparam.0 as u64).clamp(1, 24);
                TRAY_STATE.with(|cell| {
                    if let Some(ref mut state) = *cell.borrow_mut() {
                        state.engine.pause_for_hours(hours);
                        state.status_text = format!("Paused ({}m left)", hours * 60);
                        sync_tray_and_timer(hwnd, state);
                        publish_runtime_state(state);
                    }
                });
                LRESULT(0)
            }
            ipc::WM_SG_RESUME => {
                TRAY_STATE.with(|cell| {
                    if let Some(ref mut state) = *cell.borrow_mut() {
                        state.engine.resume();
                        state.status_text = "Active".to_string();
                        sync_tray_and_timer(hwnd, state);
                        publish_runtime_state(state);
                    }
                });
                LRESULT(0)
            }
            ipc::WM_SG_MINIMIZE_NOW => {
                TRAY_STATE.with(|cell| {
                    if let Some(ref mut state) = *cell.borrow_mut() {
                        let count = state.engine.run_minimize_sweep();
                        state.engine.log(
                            "INFO",
                            &format!("IPC Minimize All -> {count} window(s)."),
                        );
                        state.status_text = if count > 0 {
                            "Protected (apps minimized)".to_string()
                        } else {
                            "Protected (desktop clear)".to_string()
                        };
                        sync_tray_and_timer(hwnd, state);
                        publish_runtime_state(state);
                    }
                });
                LRESULT(0)
            }
            ipc::WM_SG_RELOAD_CONFIG => {
                TRAY_STATE.with(|cell| {
                    if let Some(ref mut state) = *cell.borrow_mut() {
                        if state.engine.reload_config_now() {
                            state.engine.log(
                                "INFO",
                                &format!(
                                    "IPC reloaded config.json (idleTimeout={}s, poll={}s, tray={})",
                                    state.engine.config.idle_timeout_seconds,
                                    state.engine.config.poll_interval_seconds,
                                    !state.no_tray && state.engine.config.show_tray_icon
                                ),
                            );
                        }
                        sync_tray_and_timer(hwnd, state);
                        publish_runtime_state(state);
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
                                sync_tray_and_timer(hwnd, state);
                                publish_runtime_state(state);
                            }
                        });
                    }
                    CMD_MINIMIZE_NOW => {
                        TRAY_STATE.with(|cell| {
                            if let Some(ref mut state) = *cell.borrow_mut() {
                                let count = state.engine.run_minimize_sweep();
                                state.engine.log(
                                    "INFO",
                                    &format!("Manual Minimize All -> {count} window(s)."),
                                );
                                state.status_text = if count > 0 {
                                    "Protected (apps minimized)".to_string()
                                } else {
                                    "Protected (desktop clear)".to_string()
                                };
                                sync_tray_and_timer(hwnd, state);
                                publish_runtime_state(state);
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
                        let cur = TRAY_STATE.with(|cell| {
                            cell.borrow()
                                .as_ref()
                                .map(|s| s.startup_enabled)
                                .unwrap_or(false)
                        });
                        let next = !cur;
                        let ok = installer::set_startup_enabled(next, None).is_ok();
                        TRAY_STATE.with(|cell| {
                            if let Some(ref mut state) = *cell.borrow_mut() {
                                if ok {
                                    state.startup_enabled = next;
                                }
                                state.engine.log(
                                    "INFO",
                                    &format!(
                                        "User toggled Windows startup: {}",
                                        if state.startup_enabled { "ON" } else { "OFF" }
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
                        let title = to_wide("Uninstall StillGuard");
                        let body = to_wide(
                            "Are you sure you want to uninstall StillGuard?\n\n\
                             This will stop OLED protection, remove the Windows logon startup task, \
                             restore your original taskbar auto-hide setting, and remove StillGuard files.",
                        );
                        // SAFETY: `title` and `body` are valid null-terminated UTF-16 strings; no RefCell borrow is held across the modal dialog.
                        let choice = unsafe {
                            MessageBoxW(
                                Some(hwnd),
                                PCWSTR(body.as_ptr()),
                                PCWSTR(title.as_ptr()),
                                MB_YESNO | MB_ICONWARNING,
                            )
                        };
                        if choice == IDYES {
                            if let Ok(exe) = std::env::current_exe() {
                                let _ = Command::new(exe).arg("--uninstall").spawn();
                            }
                            // SAFETY: `hwnd` is our valid tray host window; destroying it posts WM_DESTROY.
                            unsafe {
                                let _ = DestroyWindow(hwnd);
                            }
                        }
                    }
                    CMD_EXIT => {
                        TRAY_STATE.with(|cell| {
                            if let Some(ref state) = *cell.borrow() {
                                state.engine.log("INFO", "Exited by user from tray.");
                            }
                        });
                        // SAFETY: `hwnd` is our valid tray host window; destroying it posts WM_DESTROY.
                        unsafe {
                            let _ = DestroyWindow(hwnd);
                        }
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                // SAFETY: Kills the active window timer, removes any registered tray icon, and exits the message loop.
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_ID);
                }
                remove_tray_icon(hwnd);
                // SAFETY: Signals the current thread's Win32 message loop to terminate cleanly.
                unsafe {
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            _ => {
                let taskbar_msg = WM_TASKBAR_CREATED.load(Ordering::Acquire);
                if taskbar_msg != 0 && msg == taskbar_msg {
                    TRAY_STATE.with(|cell| {
                        if let Some(ref mut state) = *cell.borrow_mut()
                            && !state.no_tray
                            && state.engine.config.show_tray_icon
                        {
                            state.tray_icon_added =
                                add_tray_icon(hwnd, state.current_icon(), &state.status_text);
                        }
                    });
                    return LRESULT(0);
                }
                // SAFETY: Standard Win32 default window procedure forwarding for unhandled messages.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }

    pub fn run_daemon(mut engine: MonitorEngine, no_tray: bool) {
        let mutex_name = to_wide(r"Local\StillGuard_SingleInstance");
        // SAFETY: `mutex_name` is a valid null-terminated UTF-16 string; returned handle is closed before returning.
        let mutex = unsafe { CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())) };
        let Ok(mutex_handle) = mutex else {
            return;
        };
        // SAFETY: Reads the calling thread's error state immediately after CreateMutexW.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            engine.log(
                "INFO",
                "Another instance of StillGuard is already running. Exiting duplicate.",
            );
            // SAFETY: `mutex_handle` is a valid Win32 handle returned by CreateMutexW.
            unsafe {
                let _ = CloseHandle(mutex_handle);
            }
            return;
        }

        let pid_file = engine.app_dir().join("oled_protect.pid");
        let _ = std::fs::write(&pid_file, std::process::id().to_string());

        let want_tray = !no_tray && engine.config.show_tray_icon;
        engine.log(
            "INFO",
            &format!(
                "StillGuard started (idleTimeout={}s, poll={}s, tray={})",
                engine.config.idle_timeout_seconds, engine.config.poll_interval_seconds, want_tray
            ),
        );

        enable_native_dark_menus();

        let taskbar_created_name = to_wide("TaskbarCreated");
        // SAFETY: `taskbar_created_name` is a valid null-terminated UTF-16 message identifier.
        let taskbar_created_msg =
            unsafe { RegisterWindowMessageW(PCWSTR(taskbar_created_name.as_ptr())) };
        WM_TASKBAR_CREATED.store(taskbar_created_msg, Ordering::Release);

        let startup_enabled = installer::is_startup_enabled();

        // SAFETY: Registers the hidden top-level `TRAY_WND_CLASS` window class and runs the
        // tray/IPC Win32 message loop, cleaning up icons, PID file, and single-instance mutex on exit.
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let class_name = to_wide(ipc::TRAY_WND_CLASS);
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst,
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            // Hidden top-level window (no WS_VISIBLE, None parent) so Explorer's TaskbarCreated
            // broadcasts and Settings IPC PostMessageW(FindWindowW(TRAY_WND_CLASS)) are delivered
            // reliably in both tray and --no-tray modes.
            let hwnd = CreateWindowExW(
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
            );

            if let Ok(hwnd) = hwnd {
                let icon_w = GetSystemMetrics(SM_CXSMICON).max(16) as usize;
                let icon_h = GetSystemMetrics(SM_CYSMICON).max(16) as usize;
                let icon_active = create_monitor_tray_icon(icon_w, icon_h, false);
                let icon_paused = create_monitor_tray_icon(icon_w, icon_h, true);

                let initial_status = engine.tick();
                let interval_ms = engine.config.poll_interval_seconds.max(1) * 1000;
                let initial_icon = if engine.is_manual_paused {
                    icon_paused
                } else {
                    icon_active
                };
                let tray_icon_added = if want_tray {
                    add_tray_icon(hwnd, initial_icon, &initial_status)
                } else {
                    false
                };

                TRAY_STATE.with(|cell| {
                    *cell.borrow_mut() = Some(TrayState {
                        engine,
                        status_text: initial_status,
                        icon_active,
                        icon_paused,
                        current_interval_ms: interval_ms,
                        startup_enabled,
                        no_tray,
                        tray_icon_added,
                    });
                    if let Some(ref state) = *cell.borrow() {
                        publish_runtime_state(state);
                    }
                });

                let _ = SetTimer(Some(hwnd), TIMER_ID, interval_ms, None);

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                TRAY_STATE.with(|cell| {
                    if let Some(state) = cell.borrow_mut().take() {
                        if !state.icon_active.0.is_null() {
                            let _ = DestroyIcon(state.icon_active);
                        }
                        if !state.icon_paused.0.is_null() {
                            let _ = DestroyIcon(state.icon_paused);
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
