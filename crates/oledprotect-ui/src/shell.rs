// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect v4.1 Settings Shell — Pure #000000 OLED Black, 4-tab sidebar (icon-only when collapsed),
// off-thread coalescing ConfigWriter, lock-free Seqlock SHM telemetry, action_epoch anti-flicker,
// on-demand Add App picker + Browse .exe…, Settings menu (Windows integration, Debug mode,
// maintenance), 20-step Ctrl+Z Undo, and shared non-truncated Inspector Dock.

use crate::components::glass_card::glass_section;
use crate::components::inspector_dock::render_inspector_dock;
use crate::components::modal::render_confirm_modal;
use crate::components::slider::{SliderTrackBounds, new_slider_track_bounds, render_glass_slider};
use crate::components::titlebar::render_titlebar;
use crate::components::toggle::render_toggle_switch;
use crate::components::tooltip::{build_tooltip, build_tooltip_owned, info_badge};
use crate::icons;
use crate::pages;
use crate::search;
use crate::state::{
    ActiveInput, HoverInfo, ModalKind, RuleCategory, RuleGroup, TabId, TelemetrySnapshot, UndoEntry,
};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{
    AnyElement, App, ClipboardItem, Context, FocusHandle, FontWeight, Global, Hsla, KeyDownEvent,
    SharedString, WeakEntity, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
    relative,
};
use oledprotect_core::config::{AppConfig, ConfigWriter, clean_process_name};
use oledprotect_core::engine::{
    evaluate_activity_from_daemon, evaluate_activity_with_config, minimize_all_apps_with_config,
};
use oledprotect_core::installer;
use oledprotect_core::ipc::{self, WM_OP_MINIMIZE_NOW, WM_OP_PAUSE_HOURS, WM_OP_RESUME};
use oledprotect_core::platform;
use oledprotect_core::profile::RuntimeProfile;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MAX_UNDO_STEPS: usize = 20;
const PAUSE_GUARD_TIMEOUT: Duration = Duration::from_secs(3);

/// Max-log-size steps (KB) offered by the Settings menu stepper.
const LOG_SIZE_KB: [u32; 5] = [128, 256, 512, 1024, 2048];
const LOG_SIZE_LABELS: [&str; 5] = ["128 KB", "256 KB", "512 KB", "1 MB", "2 MB"];

/// Single-flight guard preventing overlapping background telemetry polls when a refresh runs.
static TELEMETRY_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

/// Global weak handle enabling zero-capture (`Copy`) component callbacks to dispatch into `OLEDProtectShell`.
struct ShellHandle(WeakEntity<OLEDProtectShell>);
impl Global for ShellHandle {}

struct StartupInitBatch {
    is_installed: bool,
    taskbar_auto_hide: bool,
    startup_enabled: bool,
    debug_log_exists: bool,
    debug_log_bytes: u64,
    data_dir_exists: bool,
}

pub struct OLEDProtectShell {
    pub focus_handle: FocusHandle,
    pub profile: RuntimeProfile,
    pub config: AppConfig,
    config_writer: ConfigWriter,

    pub taskbar_auto_hide: bool,
    pub startup_enabled: bool,
    pub startup_busy: bool,
    pub uninstall_busy: bool,

    pub active_tab: TabId,
    pub rail_expanded: bool,
    /// Active smart rule group (Allow Sleep / Keep Awake / Never Minimize / Advanced).
    pub active_rule_group: RuleGroup,
    /// Add-target category inside the active group (and the viewed list for Advanced).
    pub active_rule_cat: RuleCategory,

    pub active_input: ActiveInput,
    pub input_cursor: usize,
    pub input_selected_all: bool,
    pub global_search: String,
    pub rule_filter: String,
    pub rule_add_input: String,
    /// On-demand Add App panel (running apps + Browse .exe… + manual entry).
    pub add_app_picker_open: bool,
    pub task_picker_filter: String,
    /// Guards against duplicate native Browse .exe… dialogs from rapid clicks.
    pub browse_busy: bool,
    pub settings_menu_open: bool,

    pub expand_timing: bool,
    pub expand_adv_signals: bool,
    pub expand_debug: bool,
    pub expand_live_lists: bool,

    pub idle_slider_bounds: SliderTrackBounds,
    pub poll_slider_bounds: SliderTrackBounds,
    pub cooldown_slider_bounds: SliderTrackBounds,
    slider_drag_snapshot: Option<AppConfig>,

    pub telemetry: TelemetrySnapshot,
    pub local_paused: bool,
    pending_pause_guard: Option<(u64, Instant)>,

    pub undo_stack: Vec<UndoEntry>,
    pub undo_toast_label: Option<String>,
    pub undo_toast_gen: u64,
    pub status_toast: Option<String>,
    pub status_toast_gen: u64,

    pub hover: HoverInfo,
    pub active_modal: Option<ModalKind>,
}

impl Drop for OLEDProtectShell {
    fn drop(&mut self) {
        self.config_writer.shutdown();
    }
}

impl OLEDProtectShell {
    pub fn new(profile: RuntimeProfile, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.set_global(ShellHandle(cx.entity().downgrade()));

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        // Read-only config load (returns defaults in RAM if file does not exist; zero writes).
        let config = AppConfig::load_from_file(&profile.config_path).unwrap_or_default();
        let config_writer = ConfigWriter::spawn();

        // Off-thread startup init batch (zero sync OS/registry/Task Scheduler queries in `new()`).
        let init_profile = profile.clone();
        cx.spawn(async move |this, cx| {
            let batch = cx
                .background_executor()
                .spawn(async move {
                    let is_installed = if init_profile.allow_os_integration() {
                        installer::is_installed()
                    } else {
                        false
                    };
                    let taskbar_auto_hide = platform::get_taskbar_auto_hide();
                    let startup_enabled = if init_profile.allow_os_integration() {
                        installer::is_startup_enabled()
                    } else {
                        false
                    };
                    let (debug_log_exists, debug_log_bytes) =
                        inspect_debug_log(&init_profile.debug_log_path);
                    let data_dir_exists = init_profile.data_dir.exists();
                    StartupInitBatch {
                        is_installed,
                        taskbar_auto_hide,
                        startup_enabled,
                        debug_log_exists,
                        debug_log_bytes,
                        data_dir_exists,
                    }
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.telemetry.is_installed = batch.is_installed;
                view.taskbar_auto_hide = batch.taskbar_auto_hide;
                view.telemetry.taskbar_auto_hide = batch.taskbar_auto_hide;
                view.startup_enabled = batch.startup_enabled;
                view.startup_busy = false;
                view.telemetry.debug_log_exists = batch.debug_log_exists;
                view.telemetry.debug_log_bytes = batch.debug_log_bytes;
                view.telemetry.data_dir_exists = batch.data_dir_exists;
                cx.notify();
            });
        })
        .detach();

        // Continuous 1-second off-thread single-flight telemetry loop (immediate initial scan).
        cx.spawn(async move |this, cx| {
            let mut first = true;
            loop {
                if !first {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                }
                first = false;

                let inputs = this.update(cx, |view, cx| {
                    if let Some(err) = view.config_writer.take_last_error() {
                        view.show_status_toast(format!("Save error: {err}"), cx);
                    }
                    (view.profile.clone(), view.config.clone())
                });
                let Ok((prof, cfg_snapshot)) = inputs else {
                    break;
                };

                if TELEMETRY_IN_FLIGHT
                    .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                    .is_err()
                {
                    continue;
                }

                let snap = cx
                    .background_executor()
                    .spawn(async move {
                        struct ResetGuard;
                        impl Drop for ResetGuard {
                            fn drop(&mut self) {
                                TELEMETRY_IN_FLIGHT.store(false, Ordering::Release);
                            }
                        }
                        let _reset = ResetGuard;
                        collect_telemetry_snapshot(&prof, &cfg_snapshot)
                    })
                    .await;

                let keep_going = this.update(cx, |view, cx| {
                    view.apply_telemetry_snapshot(snap);
                    cx.notify();
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            focus_handle,
            profile,
            config,
            config_writer,
            taskbar_auto_hide: false,
            startup_enabled: false,
            startup_busy: true,
            uninstall_busy: false,
            active_tab: TabId::Protection,
            rail_expanded: true,
            active_rule_group: RuleGroup::AllowSleep,
            active_rule_cat: RuleCategory::NeverBlock,
            active_input: ActiveInput::None,
            input_cursor: 0,
            input_selected_all: false,
            global_search: String::new(),
            rule_filter: String::new(),
            rule_add_input: String::new(),
            add_app_picker_open: false,
            task_picker_filter: String::new(),
            browse_busy: false,
            settings_menu_open: false,
            expand_timing: false,
            expand_adv_signals: false,
            expand_debug: false,
            expand_live_lists: false,
            idle_slider_bounds: new_slider_track_bounds(),
            poll_slider_bounds: new_slider_track_bounds(),
            cooldown_slider_bounds: new_slider_track_bounds(),
            slider_drag_snapshot: None,
            telemetry: TelemetrySnapshot::default(),
            local_paused: false,
            pending_pause_guard: None,
            undo_stack: Vec::new(),
            undo_toast_label: None,
            undo_toast_gen: 0,
            status_toast: None,
            status_toast_gen: 0,
            hover: HoverInfo::default(),
            active_modal: None,
        }
    }

    pub fn with_shell(
        cx: &mut App,
        f: impl FnOnce(&mut OLEDProtectShell, &mut Context<OLEDProtectShell>),
    ) {
        if let Some(shell) = cx.try_global::<ShellHandle>().and_then(|h| h.0.upgrade()) {
            shell.update(cx, f);
        }
    }

    pub fn on_component_hover(
        title: &'static str,
        body: &'static str,
        _window: &mut Window,
        cx: &mut App,
    ) {
        Self::with_shell(cx, |this, cx| {
            this.set_hover(title.to_uppercase(), body, cx);
        });
    }

    pub fn palette(&self) -> ThemePalette {
        ThemePalette::oled()
    }

    pub fn effective_idle_secs(&self) -> f64 {
        if self.telemetry.daemon_connected
            && let Some(ref st) = self.telemetry.daemon_state
        {
            return st.idle_secs.max(self.telemetry.idle_secs);
        }
        self.telemetry.idle_secs
    }

    pub fn effective_os_idle_secs(&self) -> f64 {
        if self.telemetry.daemon_connected
            && let Some(ref st) = self.telemetry.daemon_state
        {
            return st.os_idle_secs;
        }
        self.telemetry.os_idle_secs
    }

    pub fn effective_phantom_count(&self) -> u64 {
        if self.telemetry.daemon_connected
            && let Some(ref st) = self.telemetry.daemon_state
        {
            return st
                .filtered_phantom_count
                .max(self.telemetry.filtered_phantom_count);
        }
        self.telemetry.filtered_phantom_count
    }

    fn apply_telemetry_snapshot(&mut self, snap: TelemetrySnapshot) {
        if snap.daemon_connected
            && let Some(ref st) = snap.daemon_state
        {
            let allow_pause_sync = match self.pending_pause_guard {
                Some((guard_epoch, started)) => {
                    if st.action_epoch > guard_epoch || started.elapsed() >= PAUSE_GUARD_TIMEOUT {
                        self.pending_pause_guard = None;
                        true
                    } else {
                        false
                    }
                }
                None => true,
            };
            if allow_pause_sync {
                self.local_paused = st.is_manual_paused;
            }
        }
        self.taskbar_auto_hide = snap.taskbar_auto_hide;
        self.telemetry = snap;
    }

    pub fn set_hover(
        &mut self,
        title: impl Into<SharedString>,
        body: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.hover = HoverInfo {
            title: title.into(),
            body: body.into(),
        };
        cx.notify();
    }

    fn push_undo_entry(
        &mut self,
        label: String,
        prev_config: AppConfig,
        prev_taskbar: bool,
        prev_startup: bool,
    ) {
        self.undo_stack.push(UndoEntry {
            label,
            prev_config,
            prev_taskbar,
            prev_startup,
        });
        while self.undo_stack.len() > MAX_UNDO_STEPS {
            self.undo_stack.remove(0);
        }
    }

    fn show_undo_toast(&mut self, label: String, cx: &mut Context<Self>) {
        self.undo_toast_gen = self.undo_toast_gen.wrapping_add(1);
        let toast_gen = self.undo_toast_gen;
        self.undo_toast_label = Some(label);
        self.status_toast = None;

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            let _ = this.update(cx, |view, cx| {
                if view.undo_toast_gen == toast_gen {
                    view.undo_toast_label = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn show_status_toast(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.status_toast_gen = self.status_toast_gen.wrapping_add(1);
        let toast_gen = self.status_toast_gen;
        self.status_toast = Some(msg.into());

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |view, cx| {
                if view.status_toast_gen == toast_gen {
                    view.status_toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn enqueue_config_write(&self) {
        self.config_writer.enqueue(
            self.config.clone(),
            self.profile.config_path.clone(),
            Some(self.profile.clone()),
        );
    }

    pub fn preview_config_change(
        &mut self,
        mutate: impl FnOnce(&mut AppConfig),
        cx: &mut Context<Self>,
    ) {
        if self.slider_drag_snapshot.is_none() {
            self.slider_drag_snapshot = Some(self.config.clone());
        }
        mutate(&mut self.config);
        self.config.normalize();
        cx.notify();
    }

    pub fn commit_config_change(
        &mut self,
        label: impl Into<String>,
        mutate: impl FnOnce(&mut AppConfig),
        cx: &mut Context<Self>,
    ) {
        let prev_config = self
            .slider_drag_snapshot
            .take()
            .unwrap_or_else(|| self.config.clone());

        mutate(&mut self.config);
        self.config.normalize();

        if self.config == prev_config {
            cx.notify();
            return;
        }

        let label_str = label.into();
        self.push_undo_entry(
            label_str.clone(),
            prev_config,
            self.taskbar_auto_hide,
            self.startup_enabled,
        );
        self.enqueue_config_write();
        self.show_undo_toast(label_str, cx);
        cx.notify();
    }

    pub fn toggle_taskbar(&mut self, cx: &mut Context<Self>) {
        let prev_taskbar = self.taskbar_auto_hide;
        let next = !prev_taskbar;
        self.taskbar_auto_hide = next;
        self.telemetry.taskbar_auto_hide = next;

        let label = if next {
            "Auto-hide taskbar ON".to_string()
        } else {
            "Auto-hide taskbar OFF".to_string()
        };
        self.push_undo_entry(
            label.clone(),
            self.config.clone(),
            prev_taskbar,
            self.startup_enabled,
        );
        self.show_undo_toast(label, cx);

        cx.background_executor()
            .spawn(async move {
                platform::set_taskbar_auto_hide(next);
            })
            .detach();
        cx.notify();
    }

    pub fn toggle_startup(&mut self, cx: &mut Context<Self>) {
        if self.startup_busy || !self.profile.allow_os_integration() {
            return;
        }
        let prev_startup = self.startup_enabled;
        let next = !prev_startup;
        let prev_config = self.config.clone();
        let prev_taskbar = self.taskbar_auto_hide;
        self.startup_busy = true;
        self.startup_enabled = next;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { installer::set_startup_enabled(next, None) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.startup_busy = false;
                match res {
                    Ok(()) => {
                        let label = if next {
                            "Start with Windows ON".to_string()
                        } else {
                            "Start with Windows OFF".to_string()
                        };
                        view.push_undo_entry(
                            label.clone(),
                            prev_config,
                            prev_taskbar,
                            prev_startup,
                        );
                        view.show_undo_toast(label, cx);
                    }
                    Err(err) => {
                        view.startup_enabled = prev_startup;
                        view.show_status_toast(format!("Startup update failed: {err}"), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        let next_paused = !self.local_paused;
        let current_epoch = self
            .telemetry
            .daemon_state
            .as_ref()
            .map(|s| s.action_epoch)
            .unwrap_or(0);
        self.pending_pause_guard = Some((current_epoch, Instant::now()));
        self.local_paused = next_paused;

        let status_msg = if next_paused {
            "Protection paused for 1 hour"
        } else {
            "OLED protection resumed"
        };
        self.show_status_toast(status_msg, cx);
        self.set_hover(
            if next_paused {
                "PROTECTION PAUSED"
            } else {
                "PROTECTION RESUMED"
            },
            if next_paused {
                "OLED auto-minimization is paused for 1 hour. Click Resume at any time to re-enable."
            } else {
                "OLEDProtect is actively monitoring idle time and exemptions to protect your OLED panel."
            },
            cx,
        );

        let prof = self.profile.clone();
        cx.background_executor()
            .spawn(async move {
                if next_paused {
                    let _ = ipc::send_daemon_command(&prof, WM_OP_PAUSE_HOURS, 1);
                } else {
                    let _ = ipc::send_daemon_command(&prof, WM_OP_RESUME, 0);
                }
            })
            .detach();
    }

    pub fn trigger_sweep(&mut self, cx: &mut Context<Self>) {
        let cfg = self.config.clone();
        let prof = self.profile.clone();
        self.show_status_toast("Minimizing open windows...", cx);

        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    if ipc::send_daemon_command(&prof, WM_OP_MINIMIZE_NOW, 0) {
                        None
                    } else {
                        Some(minimize_all_apps_with_config(&cfg))
                    }
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                let msg = match outcome {
                    None => "Sent desktop sweep to background protection service.".to_string(),
                    Some(n) if n > 0 => {
                        format!("Minimized {n} open window(s) and cleared taskbar alerts.")
                    }
                    Some(_) => "Desktop is already clear (no eligible open windows).".to_string(),
                };
                view.show_status_toast(msg.clone(), cx);
                view.set_hover("MINIMIZE NOW", msg, cx);
            });
        })
        .detach();
    }

    pub fn run_uninstall_flow(&mut self, cx: &mut Context<Self>) {
        if self.uninstall_busy || !self.profile.allow_os_integration() {
            return;
        }
        self.uninstall_busy = true;
        self.show_status_toast("Launching clean OLEDProtect uninstall...", cx);
        cx.notify();

        let install_dir = self.profile.install_dir.clone();
        let uninstall_helper = install_dir.join("OLEDProtect-Uninstall.exe");

        cx.spawn(async move |this, cx| {
            let launched_helper = cx
                .background_executor()
                .spawn(async move {
                    if uninstall_helper.exists()
                        && std::process::Command::new(&uninstall_helper)
                            .arg("--uninstall")
                            .spawn()
                            .is_ok()
                    {
                        return Ok(true);
                    }
                    let opts = installer::UninstallOptions::default();
                    installer::run_uninstall(&opts, |_| {}).map(|_| false)
                })
                .await;

            match launched_helper {
                Ok(true) => {
                    let _ = this.update(cx, |_view, cx| {
                        cx.quit();
                    });
                }
                Ok(false) => {
                    let _ = this.update(cx, |view, cx| {
                        view.uninstall_busy = false;
                        view.telemetry.is_installed = false;
                        view.startup_enabled = false;
                        view.show_status_toast(
                            "OLEDProtect uninstalled cleanly. Closing Settings...",
                            cx,
                        );
                        cx.notify();
                    });
                    cx.background_executor()
                        .timer(Duration::from_millis(900))
                        .await;
                    let _ = this.update(cx, |_view, cx| {
                        cx.quit();
                    });
                }
                Err(err) => {
                    let _ = this.update(cx, |view, cx| {
                        view.uninstall_busy = false;
                        view.show_status_toast(format!("Uninstall failed: {err}"), cx);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn perform_reset_defaults(&mut self, cx: &mut Context<Self>) {
        let prev_config = self.config.clone();
        let prev_taskbar = self.taskbar_auto_hide;
        let prev_startup = self.startup_enabled;

        self.config = AppConfig::default();
        self.taskbar_auto_hide = true;
        self.telemetry.taskbar_auto_hide = true;

        self.push_undo_entry(
            "Reset to OLED defaults".to_string(),
            prev_config,
            prev_taskbar,
            prev_startup,
        );
        self.enqueue_config_write();
        self.show_undo_toast("Reset to OLED defaults".to_string(), cx);

        cx.background_executor()
            .spawn(async {
                platform::set_taskbar_auto_hide(true);
            })
            .detach();

        self.set_hover(
            "OLED DEFAULTS RESTORED",
            "Restored recommended OLED defaults (5-minute timer, Discord in Never Block, music apps minimize, Auto-hide taskbar ON). Press Ctrl+Z to undo.",
            cx,
        );
    }

    pub fn perform_undo(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.undo_stack.pop() else {
            self.show_status_toast("Nothing to undo", cx);
            cx.notify();
            return;
        };

        self.config = entry.prev_config;
        self.enqueue_config_write();

        if entry.prev_taskbar != self.taskbar_auto_hide {
            let restore_tb = entry.prev_taskbar;
            self.taskbar_auto_hide = restore_tb;
            self.telemetry.taskbar_auto_hide = restore_tb;
            cx.background_executor()
                .spawn(async move {
                    platform::set_taskbar_auto_hide(restore_tb);
                })
                .detach();
        }

        if self.profile.allow_os_integration()
            && entry.prev_startup != self.startup_enabled
            && !self.startup_busy
        {
            let restore_st = entry.prev_startup;
            self.startup_enabled = restore_st;
            self.startup_busy = true;
            cx.spawn(async move |this, cx| {
                let _ = cx
                    .background_executor()
                    .spawn(async move { installer::set_startup_enabled(restore_st, None) })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    view.startup_busy = false;
                    cx.notify();
                });
            })
            .detach();
        }

        self.undo_toast_label = None;
        let msg = format!("Undid: {}", entry.label);
        self.show_status_toast(msg.clone(), cx);
        self.set_hover("CHANGE UNDONE", msg, cx);
    }

    pub fn refresh_telemetry_now(&mut self, cx: &mut Context<Self>) {
        if TELEMETRY_IN_FLIGHT
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        let prof = self.profile.clone();
        let cfg = self.config.clone();
        cx.spawn(async move |this, cx| {
            let snap = cx
                .background_executor()
                .spawn(async move {
                    struct ResetGuard;
                    impl Drop for ResetGuard {
                        fn drop(&mut self) {
                            TELEMETRY_IN_FLIGHT.store(false, Ordering::Release);
                        }
                    }
                    let _reset = ResetGuard;
                    collect_telemetry_snapshot(&prof, &cfg)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.apply_telemetry_snapshot(snap);
                view.show_status_toast("Live telemetry & running apps refreshed", cx);
                cx.notify();
            });
        })
        .detach();
    }

    // -------------------------------------------------------------------------
    // Smart Rule Groups, On-Demand Add App Picker, Clean .exe Assignment & Browse .exe…
    // -------------------------------------------------------------------------

    /// Switches the Apps & Rules group and resets transient per-group UI state.
    pub fn select_rule_group(&mut self, group: RuleGroup, cx: &mut Context<Self>) {
        self.active_rule_group = group;
        if !group.contains_category(self.active_rule_cat) {
            self.active_rule_cat = group.default_category();
        }
        self.rule_filter.clear();
        self.rule_add_input.clear();
        self.input_selected_all = false;
        if matches!(
            self.active_input,
            ActiveInput::RuleFilter | ActiveInput::RuleAdd
        ) {
            self.active_input = ActiveInput::None;
            self.input_cursor = 0;
        }
        cx.notify();
    }

    /// Opens the on-demand Add App panel and refreshes running apps off-thread.
    pub fn open_add_app_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_app_picker_open = true;
        self.task_picker_filter.clear();
        self.active_input = ActiveInput::TaskPickerFilter;
        self.input_cursor = 0;
        self.input_selected_all = false;
        self.focus_handle.focus(window, cx);
        self.refresh_telemetry_now(cx);
        cx.notify();
    }

    pub fn close_add_app_picker(&mut self, cx: &mut Context<Self>) {
        self.add_app_picker_open = false;
        self.task_picker_filter.clear();
        if matches!(
            self.active_input,
            ActiveInput::TaskPickerFilter | ActiveInput::RuleAdd
        ) {
            self.active_input = ActiveInput::None;
            self.input_cursor = 0;
            self.input_selected_all = false;
        }
        cx.notify();
    }

    pub fn toggle_settings_menu(&mut self, cx: &mut Context<Self>) {
        self.settings_menu_open = !self.settings_menu_open;
        if self.settings_menu_open {
            self.active_modal = None;
            self.active_input = ActiveInput::None;
            self.input_selected_all = false;
            self.refresh_log_presence(cx);
        }
        cx.notify();
    }

    pub fn close_settings_menu(&mut self, cx: &mut Context<Self>) {
        if self.settings_menu_open {
            self.settings_menu_open = false;
            cx.notify();
        }
    }

    /// Re-checks (read-only, off-thread) whether a debug log file exists so `Open Debug Log`
    /// stays disabled and never creates an empty file.
    fn refresh_log_presence(&mut self, cx: &mut Context<Self>) {
        let log_path = self.profile.debug_log_path.clone();
        let data_dir = self.profile.data_dir.clone();
        cx.spawn(async move |this, cx| {
            let ((exists, bytes), dir_exists) = cx
                .background_executor()
                .spawn(async move { (inspect_debug_log(&log_path), data_dir.exists()) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.telemetry.debug_log_exists = exists;
                view.telemetry.debug_log_bytes = bytes;
                view.telemetry.data_dir_exists = dir_exists;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn assign_exe_to_active_category(&mut self, raw_exe: &str, cx: &mut Context<Self>) {
        let cat = self.active_rule_cat;
        self.assign_exe_to_category(cat, raw_exe, cx);
    }

    pub fn assign_exe_to_category(
        &mut self,
        cat: RuleCategory,
        raw_exe: &str,
        cx: &mut Context<Self>,
    ) {
        if !cat.is_process_list() {
            return;
        }
        let cleaned_probe = clean_process_name(raw_exe);
        if cleaned_probe.is_empty() {
            self.rule_add_input = raw_exe.trim().to_string();
            self.active_input = ActiveInput::RuleAdd;
            self.input_cursor = self.rule_add_input.len();
            self.input_selected_all = false;
            self.show_status_toast("Could not read .exe name — enter manually below", cx);
            cx.notify();
            return;
        }

        let prev_config = self.config.clone();
        let mut next_config = prev_config.clone();
        let Some((cleaned, moved_from)) = cat.assign_exe_clean(&mut next_config, raw_exe) else {
            return;
        };

        if next_config == prev_config {
            self.show_status_toast(format!("'{cleaned}' is already in {}", cat.label()), cx);
            cx.notify();
            return;
        }

        let label = if moved_from.is_empty() {
            format!("Added {cleaned} to {}", cat.label())
        } else {
            format!(
                "Moved {cleaned} from {} to {}",
                moved_from.join(", "),
                cat.label()
            )
        };

        self.config = next_config;
        self.config.normalize();
        self.push_undo_entry(
            label.clone(),
            prev_config,
            self.taskbar_auto_hide,
            self.startup_enabled,
        );
        self.enqueue_config_write();
        self.show_undo_toast(label.clone(), cx);
        self.set_hover("RULE UPDATED", label, cx);
    }

    /// Opens the native `.exe` file dialog off-thread (single-flight via `browse_busy`).
    pub fn browse_exe_for_active_category(&mut self, cx: &mut Context<Self>) {
        if self.browse_busy || !self.active_rule_cat.is_process_list() {
            return;
        }
        self.browse_busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async {
                    platform::pick_exe_dialog("Select Application (.exe)").map(path_like_to_string)
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.browse_busy = false;
                if let Some(path_str) = picked {
                    view.assign_exe_to_active_category(&path_str, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Removes one saved rule from a specific category (reversible with Ctrl+Z).
    pub fn remove_rule_item(
        &mut self,
        cat: RuleCategory,
        raw_value: String,
        cx: &mut Context<Self>,
    ) {
        let is_proc = cat.is_process_list();
        let normalized = if is_proc {
            clean_process_name(&raw_value)
        } else {
            raw_value.trim().to_string()
        };
        if normalized.is_empty() {
            return;
        }
        let label = format!("Removed '{normalized}' from {}", cat.label());
        self.commit_config_change(
            label,
            move |cfg| {
                cat.list_mut(cfg).retain(|v| {
                    if is_proc {
                        !clean_process_name(v).eq_ignore_ascii_case(&normalized)
                    } else {
                        !v.eq_ignore_ascii_case(&normalized)
                    }
                });
            },
            cx,
        );
    }

    pub fn commit_custom_rule_entry(&mut self, cx: &mut Context<Self>) {
        let cat = self.active_rule_cat;
        let raw = self.rule_add_input.trim().to_string();
        if raw.is_empty() {
            return;
        }
        self.rule_add_input.clear();
        self.input_cursor = 0;
        self.input_selected_all = false;

        if cat.is_process_list() {
            self.assign_exe_to_active_category(&raw, cx);
            return;
        }

        let already = cat
            .list(&self.config)
            .iter()
            .any(|v| v.eq_ignore_ascii_case(&raw));
        if already {
            self.show_status_toast(format!("'{raw}' is already in {}", cat.label()), cx);
            cx.notify();
            return;
        }

        let label = format!("Added '{raw}' to {}", cat.label());
        self.commit_config_change(
            label,
            move |cfg| {
                cat.list_mut(cfg).push(raw);
            },
            cx,
        );
    }

    // -------------------------------------------------------------------------
    // UTF-8 Cursor & Clipboard Editing (GlobalSearch, RuleFilter, RuleAdd, TaskPickerFilter)
    // -------------------------------------------------------------------------

    fn active_input_buf(&self) -> &str {
        match self.active_input {
            ActiveInput::GlobalSearch => &self.global_search,
            ActiveInput::RuleFilter => &self.rule_filter,
            ActiveInput::RuleAdd => &self.rule_add_input,
            ActiveInput::TaskPickerFilter => &self.task_picker_filter,
            ActiveInput::None => "",
        }
    }

    fn active_input_buf_mut(&mut self) -> &mut String {
        match self.active_input {
            ActiveInput::GlobalSearch => &mut self.global_search,
            ActiveInput::RuleFilter => &mut self.rule_filter,
            ActiveInput::TaskPickerFilter => &mut self.task_picker_filter,
            ActiveInput::RuleAdd | ActiveInput::None => &mut self.rule_add_input,
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let ctrl = ks.modifiers.control;
        let alt = ks.modifiers.alt;

        // Global Ctrl+K / Ctrl+F focuses Command Search
        if ctrl && (ks.key.eq_ignore_ascii_case("k") || ks.key.eq_ignore_ascii_case("f")) {
            self.active_modal = None;
            self.settings_menu_open = false;
            self.active_input = ActiveInput::GlobalSearch;
            self.input_cursor = self.global_search.len();
            self.input_selected_all = !self.global_search.is_empty();
            self.focus_handle.focus(window, cx);
            cx.notify();
            return;
        }

        // Direct Alt+1..4 tab jump
        if alt && !ctrl {
            let target = match ks.key.as_str() {
                "1" => Some(TabId::Protection),
                "2" => Some(TabId::Exemptions),
                "3" => Some(TabId::AppsRules),
                "4" => Some(TabId::Diagnostics),
                _ => None,
            };
            if let Some(tab) = target {
                self.active_tab = tab;
                self.settings_menu_open = false;
                self.global_search.clear();
                self.active_input = ActiveInput::None;
                self.input_cursor = 0;
                self.input_selected_all = false;
                cx.notify();
                return;
            }
        }

        // Ctrl+Z Undo (when not typing in a non-empty text field)
        if ctrl
            && ks.key.eq_ignore_ascii_case("z")
            && (self.active_input == ActiveInput::None || self.active_input_buf().is_empty())
        {
            self.perform_undo(cx);
            return;
        }

        // Layered Escape dismiss: modal -> settings menu -> search -> Add App picker -> blur input -> close window
        if ks.key.eq_ignore_ascii_case("escape") {
            if self.active_modal.is_some() {
                self.active_modal = None;
                cx.notify();
                return;
            }
            if self.settings_menu_open {
                self.settings_menu_open = false;
                cx.notify();
                return;
            }
            if !self.global_search.is_empty() {
                self.global_search.clear();
                self.active_input = ActiveInput::None;
                self.input_cursor = 0;
                self.input_selected_all = false;
                cx.notify();
                return;
            }
            if self.add_app_picker_open {
                self.close_add_app_picker(cx);
                return;
            }
            if self.active_input != ActiveInput::None {
                self.active_input = ActiveInput::None;
                self.input_cursor = 0;
                self.input_selected_all = false;
                cx.notify();
                return;
            }
            window.remove_window();
            return;
        }

        if self.active_modal.is_some()
            || self.settings_menu_open
            || self.active_input == ActiveInput::None
        {
            return;
        }

        // Clipboard & text editing shortcuts when an input is focused
        if ctrl {
            if ks.key.eq_ignore_ascii_case("v") {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                    let clear_all = std::mem::take(&mut self.input_selected_all);
                    let mut cursor = self.input_cursor;
                    let buf = self.active_input_buf_mut();
                    if clear_all {
                        buf.clear();
                        cursor = 0;
                    }
                    cursor = clamp_char_boundary(buf, cursor);
                    buf.insert_str(cursor, &clean);
                    cursor += clean.len();
                    self.input_cursor = cursor;
                    cx.notify();
                }
                return;
            }
            if ks.key.eq_ignore_ascii_case("c") {
                let text = self.active_input_buf().to_string();
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                return;
            }
            if ks.key.eq_ignore_ascii_case("x") {
                let text = std::mem::take(self.active_input_buf_mut());
                self.input_cursor = 0;
                self.input_selected_all = false;
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                cx.notify();
                return;
            }
            if ks.key.eq_ignore_ascii_case("a") {
                let len = self.active_input_buf().len();
                self.input_selected_all = len > 0;
                self.input_cursor = len;
                cx.notify();
                return;
            }
            if ks.key.eq_ignore_ascii_case("backspace") {
                let clear_all = std::mem::take(&mut self.input_selected_all);
                let mut cursor = self.input_cursor;
                let buf = self.active_input_buf_mut();
                if clear_all {
                    buf.clear();
                    cursor = 0;
                } else {
                    delete_word_before_cursor(buf, &mut cursor);
                }
                self.input_cursor = cursor;
                cx.notify();
                return;
            }
            return;
        }

        // Cursor navigation keys: Left, Right, Home, End
        if ks.key.eq_ignore_ascii_case("left") {
            let was_all = std::mem::take(&mut self.input_selected_all);
            let cur = self.input_cursor;
            let next_pos = if was_all {
                0
            } else {
                prev_char_boundary(self.active_input_buf(), cur)
            };
            self.input_cursor = next_pos;
            cx.notify();
            return;
        }
        if ks.key.eq_ignore_ascii_case("right") {
            let was_all = std::mem::take(&mut self.input_selected_all);
            let cur = self.input_cursor;
            let next_pos = if was_all {
                self.active_input_buf().len()
            } else {
                next_char_boundary(self.active_input_buf(), cur)
            };
            self.input_cursor = next_pos;
            cx.notify();
            return;
        }
        if ks.key.eq_ignore_ascii_case("home") {
            self.input_selected_all = false;
            self.input_cursor = 0;
            cx.notify();
            return;
        }
        if ks.key.eq_ignore_ascii_case("end") {
            self.input_selected_all = false;
            self.input_cursor = self.active_input_buf().len();
            cx.notify();
            return;
        }

        if ks.key.eq_ignore_ascii_case("enter") {
            if self.active_input == ActiveInput::RuleAdd {
                self.commit_custom_rule_entry(cx);
            }
            return;
        }

        if ks.key.eq_ignore_ascii_case("backspace") {
            let clear_all = std::mem::take(&mut self.input_selected_all);
            let mut cursor = self.input_cursor;
            let buf = self.active_input_buf_mut();
            if clear_all {
                buf.clear();
                cursor = 0;
            } else {
                cursor = clamp_char_boundary(buf, cursor);
                if cursor > 0 {
                    let prev = prev_char_boundary(buf, cursor);
                    buf.drain(prev..cursor);
                    cursor = prev;
                }
            }
            self.input_cursor = cursor;
            cx.notify();
            return;
        }

        if ks.key.eq_ignore_ascii_case("delete") {
            let clear_all = std::mem::take(&mut self.input_selected_all);
            let mut cursor = self.input_cursor;
            let buf = self.active_input_buf_mut();
            if clear_all {
                buf.clear();
                cursor = 0;
            } else {
                cursor = clamp_char_boundary(buf, cursor);
                if cursor < buf.len() {
                    let next = next_char_boundary(buf, cursor);
                    buf.drain(cursor..next);
                }
            }
            self.input_cursor = cursor;
            cx.notify();
            return;
        }

        if !alt && !ks.modifiers.platform {
            if let Some(ref ch) = ks.key_char {
                if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
                    let clear_all = std::mem::take(&mut self.input_selected_all);
                    let mut cursor = self.input_cursor;
                    let buf = self.active_input_buf_mut();
                    if clear_all {
                        buf.clear();
                        cursor = 0;
                    }
                    cursor = clamp_char_boundary(buf, cursor);
                    buf.insert_str(cursor, ch);
                    cursor += ch.len();
                    self.input_cursor = cursor;
                    cx.notify();
                }
            } else if ks.key.eq_ignore_ascii_case("space") {
                let clear_all = std::mem::take(&mut self.input_selected_all);
                let mut cursor = self.input_cursor;
                let buf = self.active_input_buf_mut();
                if clear_all {
                    buf.clear();
                    cursor = 0;
                }
                cursor = clamp_char_boundary(buf, cursor);
                buf.insert(cursor, ' ');
                cursor += 1;
                self.input_cursor = cursor;
                cx.notify();
            }
        }
    }

    // -------------------------------------------------------------------------
    // Reusable Glass Row Builders (100% Dual Hover Explanations)
    // -------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub fn render_toggle_row(
        &self,
        id: &'static str,
        title: &'static str,
        subtitle: &'static str,
        explanation: &'static str,
        checked: bool,
        palette: &ThemePalette,
        on_toggle: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *palette;

        div()
            .id(id)
            .mx(px(6.0))
            .my(px(2.0))
            .px(px(12.0))
            .py(px(11.0))
            .rounded(tokens::RADIUS_CONTROL)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(14.0))
            .cursor_pointer()
            .hover(move |s| s.bg(p.bg_row_hover))
            .tooltip(build_tooltip(title, explanation, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(title.to_uppercase(), explanation, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                on_toggle(this, window, cx);
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(title),
                            )
                            .child(info_badge(p)),
                    )
                    .child(div().text_xs().text_color(p.text_secondary).child(subtitle)),
            )
            .child(render_toggle_switch(checked, palette))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_action_row(
        &self,
        id: &'static str,
        title: &'static str,
        subtitle: impl Into<SharedString>,
        button_label: &'static str,
        explanation: &'static str,
        accent_style: bool,
        danger_style: bool,
        palette: &ThemePalette,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *palette;
        let btn_id = SharedString::from(format!("{id}-btn"));

        div()
            .id(id)
            .mx(px(6.0))
            .my(px(2.0))
            .px(px(12.0))
            .py(px(11.0))
            .rounded(tokens::RADIUS_CONTROL)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(14.0))
            .hover(move |s| s.bg(p.bg_row_hover))
            .tooltip(build_tooltip(title, explanation, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(title.to_uppercase(), explanation, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(title),
                            )
                            .child(info_badge(p)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(subtitle.into()),
                    ),
            )
            .child(
                div()
                    .id(btn_id)
                    .px(px(13.0))
                    .h(px(31.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .border_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .when(accent_style, |d| {
                        d.bg(p.accent_soft)
                            .border_color(p.accent_border)
                            .text_color(p.accent)
                            .hover(move |s| s.bg(p.accent).text_color(p.text_on_accent))
                    })
                    .when(danger_style, |d| {
                        d.bg(p.danger_soft)
                            .border_color(p.danger_border)
                            .text_color(p.danger_text)
                            .hover(move |s| s.bg(p.danger).text_color(p.text_white))
                    })
                    .when(!accent_style && !danger_style, |d| {
                        d.bg(p.bg_control)
                            .border_color(p.border_hairline)
                            .text_color(p.text_primary)
                            .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
                    })
                    .tooltip(build_tooltip(title, explanation, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(title.to_uppercase(), explanation, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        on_click(this, window, cx);
                    }))
                    .child(button_label),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_slider_row(
        &self,
        id: &'static str,
        title: &'static str,
        subtitle: &'static str,
        explanation: &'static str,
        value_label: String,
        ratio: f32,
        bounds: SliderTrackBounds,
        palette: &ThemePalette,
        on_dec: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        on_inc: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        on_ratio: impl Fn(f32, bool, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *palette;
        let dec_id = SharedString::from(format!("{id}-dec"));
        let inc_id = SharedString::from(format!("{id}-inc"));
        let row_id = SharedString::from(format!("{id}-row"));

        div()
            .id(row_id)
            .mx(px(6.0))
            .my(px(2.0))
            .px(px(12.0))
            .py(px(11.0))
            .rounded(tokens::RADIUS_CONTROL)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .hover(move |s| s.bg(p.bg_row_hover))
            .tooltip(build_tooltip(title, explanation, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(title.to_uppercase(), explanation, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(7.0))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .child(title),
                                    )
                                    .child(info_badge(p)),
                            )
                            .child(div().text_xs().text_color(p.text_secondary).child(subtitle)),
                    )
                    .child(
                        div()
                            .px(px(11.0))
                            .py(px(3.0))
                            .rounded_full()
                            .bg(p.accent_soft)
                            .border_1()
                            .border_color(p.accent_border)
                            .font_family(tokens::FONT_MONO)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .flex_shrink_0()
                            .child(value_label),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .id(dec_id)
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(tokens::RADIUS_CONTROL)
                            .bg(p.bg_control)
                            .border_1()
                            .border_color(p.border_hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_primary)
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
                            .tooltip(build_tooltip_owned(
                                format!("Decrease {title}"),
                                explanation.to_string(),
                                p,
                            ))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                if *hovered {
                                    this.set_hover(title.to_uppercase(), explanation, cx);
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                on_dec(this, window, cx);
                            }))
                            .child("−"),
                    )
                    .child(render_glass_slider(id, ratio, bounds, palette, on_ratio))
                    .child(
                        div()
                            .id(inc_id)
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(tokens::RADIUS_CONTROL)
                            .bg(p.bg_control)
                            .border_1()
                            .border_color(p.border_hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_primary)
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
                            .tooltip(build_tooltip_owned(
                                format!("Increase {title}"),
                                explanation.to_string(),
                                p,
                            ))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                if *hovered {
                                    this.set_hover(title.to_uppercase(), explanation, cx);
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                on_inc(this, window, cx);
                            }))
                            .child("+"),
                    ),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_expander_header(
        &self,
        id: &'static str,
        title: &'static str,
        summary: String,
        explanation: &'static str,
        expanded: bool,
        palette: &ThemePalette,
        on_toggle: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *palette;

        div()
            .id(id)
            .w_full()
            .px(px(16.0))
            .py(px(12.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .cursor_pointer()
            .hover(move |s| s.bg(p.bg_row_hover))
            .tooltip(build_tooltip(title, explanation, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(title.to_uppercase(), explanation, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                on_toggle(this, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(title),
                    )
                    .child(info_badge(p)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .px(px(9.0))
                            .py(px(2.0))
                            .rounded_full()
                            .bg(p.bg_control)
                            .border_1()
                            .border_color(p.border_subtle)
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(summary),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(if expanded { "▾" } else { "▸" }),
                    ),
            )
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Left 4-Tab Sidebar Rail: 196px labeled <-> 64px crisp icon-only (zero labels/badges collapsed)
    // -------------------------------------------------------------------------
    fn render_sidebar_rail(&self, palette: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let p = *palette;
        let in_search = !self.global_search.trim().is_empty();
        let total_rules: usize = RuleCategory::ALL
            .iter()
            .map(|c| c.list(&self.config).len())
            .sum();
        let expanded = self.rail_expanded;
        let icon_size = if expanded {
            tokens::ICON_SM
        } else {
            tokens::ICON_LG
        };

        let mut nav_col = div().flex().flex_col().gap(px(4.0)).w_full();
        if !expanded {
            nav_col = nav_col.items_center();
        }

        for (idx, tab) in TabId::ALL.into_iter().enumerate() {
            let active = !in_search && self.active_tab == tab;
            let tab_label = tab.label();
            let tab_help = tab.hover_help();
            let icon_color = if active { p.accent } else { p.text_secondary };
            let badge = (expanded && tab == TabId::AppsRules).then(|| total_rules.to_string());
            let tooltip_title = format!("{tab_label} (Alt+{})", idx + 1);

            nav_col = nav_col.child(
                div()
                    .id(SharedString::from(format!("rail-tab-{idx}")))
                    .relative()
                    .flex()
                    .items_center()
                    .rounded(tokens::RADIUS_CONTROL)
                    .cursor_pointer()
                    .when(expanded, |d| {
                        d.w_full()
                            .h(px(40.0))
                            .px(px(12.0))
                            .gap(px(12.0))
                            .justify_between()
                    })
                    .when(!expanded, |d| {
                        d.w(tokens::RAIL_ICON_BTN)
                            .h(tokens::RAIL_ICON_BTN)
                            .justify_center()
                    })
                    .when(active, |d| d.bg(p.accent_soft))
                    .when(!active, |d| d.hover(move |s| s.bg(p.bg_row_hover)))
                    .tooltip(build_tooltip_owned(tooltip_title, tab_help.to_string(), p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(tab_label.to_uppercase(), tab_help, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.global_search.clear();
                        this.active_input = ActiveInput::None;
                        this.input_selected_all = false;
                        this.settings_menu_open = false;
                        this.active_tab = tab;
                        if tab == TabId::AppsRules || tab == TabId::Diagnostics {
                            this.refresh_telemetry_now(cx);
                        }
                        cx.notify();
                    }))
                    .when(active, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left(px(0.0))
                                .top(px(11.0))
                                .bottom(px(11.0))
                                .w(px(3.0))
                                .rounded_full()
                                .bg(p.accent),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(12.0))
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_shrink_0()
                                    .child(icons::tab_icon_sized(tab, icon_size, icon_color)),
                            )
                            .when(expanded, |d| {
                                d.child(
                                    div()
                                        .text_sm()
                                        .font_weight(if active {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(if active {
                                            p.text_primary
                                        } else {
                                            p.text_secondary
                                        })
                                        .whitespace_nowrap()
                                        .truncate()
                                        .child(tab_label),
                                )
                            }),
                    )
                    .when_some(badge, |d, b| {
                        d.child(
                            div()
                                .px(px(7.0))
                                .py(px(1.0))
                                .rounded_full()
                                .bg(p.bg_control)
                                .font_family(tokens::FONT_MONO)
                                .text_xs()
                                .text_color(if active { p.accent } else { p.text_tertiary })
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .child(b),
                        )
                    }),
            );
        }

        // Footer: Settings menu entry (Reset Defaults, Debug mode, Windows integration live there).
        let settings_title = "Settings";
        let settings_body = "Open the Settings menu: Windows integration, tray icon, opt-in Debug mode, and Reset Defaults.";
        let settings_open = self.settings_menu_open;
        let settings_color = if settings_open {
            p.accent
        } else {
            p.text_secondary
        };

        let settings_btn = div()
            .id("rail-settings-btn")
            .flex()
            .items_center()
            .rounded(tokens::RADIUS_CONTROL)
            .cursor_pointer()
            .when(expanded, |d| {
                d.w_full()
                    .h(px(40.0))
                    .px(px(12.0))
                    .gap(px(12.0))
                    .justify_start()
            })
            .when(!expanded, |d| {
                d.w(tokens::RAIL_ICON_BTN)
                    .h(tokens::RAIL_ICON_BTN)
                    .justify_center()
            })
            .when(settings_open, |d| d.bg(p.accent_soft))
            .when(!settings_open, |d| d.hover(move |s| s.bg(p.bg_row_hover)))
            .tooltip(build_tooltip(settings_title, settings_body, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(settings_title.to_uppercase(), settings_body, cx);
                }
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_settings_menu(cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .child(icons::icon(
                        icons::IconKind::Settings,
                        icon_size,
                        settings_color,
                    )),
            )
            .when(expanded, |d| {
                d.child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if settings_open {
                            p.text_primary
                        } else {
                            p.text_secondary
                        })
                        .whitespace_nowrap()
                        .truncate()
                        .child("Settings"),
                )
            });

        div()
            .w(if expanded {
                tokens::RAIL_EXPANDED_W
            } else {
                tokens::RAIL_COLLAPSED_W
            })
            .h_full()
            .rounded(tokens::RADIUS_PANE)
            .bg(p.bg_rail)
            .border_1()
            .border_color(p.border_hairline)
            .shadow(p.card_shadows())
            .p(px(8.0))
            .flex()
            .flex_col()
            .justify_between()
            .when(!expanded, |d| d.items_center())
            .flex_shrink_0()
            .child(nav_col)
            .child(settings_btn)
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Settings Menu: Windows integration, Debug mode (opt-in), Maintenance.
    // Rendered as a SIBLING overlay (scrim + drawer) so the page behind never scroll-traps.
    // -------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn render_settings_button(
        &self,
        id: &'static str,
        label: String,
        enabled: bool,
        tip_title: &'static str,
        tip_body: String,
        palette: &ThemePalette,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *palette;
        let hover_body = tip_body.clone();
        div()
            .id(id)
            .h(px(32.0))
            .px(px(13.0))
            .rounded(tokens::RADIUS_CONTROL)
            .border_1()
            .flex()
            .items_center()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .when(enabled, |d| {
                d.bg(p.bg_control)
                    .border_color(p.border_hairline)
                    .text_color(p.text_primary)
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
            })
            .when(!enabled, |d| {
                d.bg(p.bg_control_disabled)
                    .border_color(p.border_hairline)
                    .text_color(p.text_disabled)
            })
            .tooltip(build_tooltip_owned(tip_title.to_string(), tip_body, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(tip_title.to_uppercase(), hover_body.clone(), cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                if enabled {
                    on_click(this, window, cx);
                }
            }))
            .child(label)
            .into_any_element()
    }

    fn render_settings_menu(&self, palette: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let p = *palette;
        let installed_mode = self.profile.allow_os_integration();

        // ── Runtime / Windows integration ──────────────────────────────────
        let tray_row = self.render_toggle_row(
            "settings-tray-icon",
            "Show tray icon",
            "Keep OLEDProtect's monitor icon visible in the system tray.",
            "Displays OLEDProtect's 0 MB GPU VRAM tray icon for quick pause, sweep, and Settings access (showTrayIcon).",
            self.config.show_tray_icon,
            palette,
            |this, _win, cx| {
                let next = !this.config.show_tray_icon;
                this.commit_config_change(
                    if next {
                        "Show tray icon ON"
                    } else {
                        "Show tray icon OFF"
                    },
                    move |cfg| cfg.show_tray_icon = next,
                    cx,
                );
            },
            cx,
        );

        let runtime_section = if installed_mode {
            let startup_sub = if self.startup_busy {
                "Updating Windows logon task..."
            } else {
                "Launch OLEDProtect automatically when you sign in."
            };
            glass_section(
                "Windows integration",
                palette,
                vec![
                    self.render_toggle_row(
                        "settings-startup-toggle",
                        "Start with Windows",
                        startup_sub,
                        "Registers a clean per-user Windows Task Scheduler logon task (OLEDProtect_AutoStart) via native COM ITaskService — zero admin rights and zero HKLM or HKCU\\Run registry writes.",
                        self.startup_enabled,
                        palette,
                        |this, _win, cx| {
                            this.toggle_startup(cx);
                        },
                        cx,
                    ),
                    tray_row,
                    self.render_action_row(
                        "settings-uninstall-action",
                        "Uninstall OLEDProtect",
                        "Stop protection, restore taskbar auto-hide, and remove installed files.",
                        "Uninstall…",
                        "Opens a confirmation dialog before launching clean uninstall: removes OLEDProtect_AutoStart, restores your original taskbar auto-hide from backup_state.json, and deletes all installed files.",
                        false,
                        true,
                        palette,
                        |this, _win, cx| {
                            this.settings_menu_open = false;
                            this.active_modal = Some(ModalKind::Uninstall);
                            cx.notify();
                        },
                        cx,
                    ),
                ],
            )
        } else {
            let portable_tip = "OLEDProtect Portable stores optional config next to the executable in an isolated namespace and never writes to the Windows Registry, Task Scheduler, or Start Menu.";
            let portable_row = div()
                .id("settings-portable-row")
                .mx(px(6.0))
                .my(px(2.0))
                .px(px(12.0))
                .py(px(10.0))
                .rounded(tokens::RADIUS_CONTROL)
                .flex()
                .items_center()
                .gap(px(9.0))
                .hover(move |s| s.bg(p.bg_row_hover))
                .tooltip(build_tooltip("Portable mode", portable_tip, p))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover("PORTABLE MODE", portable_tip, cx);
                    }
                }))
                .child(
                    div()
                        .w(px(5.0))
                        .h(px(5.0))
                        .rounded_full()
                        .bg(p.text_tertiary)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(p.text_secondary)
                        .whitespace_nowrap()
                        .child("Portable mode · Zero OS writes"),
                )
                .into_any_element();
            glass_section("Runtime", palette, vec![portable_row, tray_row])
        };

        // ── Diagnostics & Debug (strictly opt-in, zero-log by default) ──────
        let mut best_log = 2usize;
        let mut best_diff = i64::MAX;
        for (i, &kb) in LOG_SIZE_KB.iter().enumerate() {
            let diff = (i64::from(self.config.max_log_size_kb) - i64::from(kb)).abs();
            if diff < best_diff {
                best_diff = diff;
                best_log = i;
            }
        }
        let debug_on = self.config.log_enabled || self.profile.debug_cli;

        let debug_sub: &'static str = if self.profile.debug_cli {
            "Active for this session via --debug. Toggle to keep logging on next launch."
        } else {
            "Off by default. Record bounded rotating logs to oledprotect-debug.log."
        };
        let mut debug_rows: Vec<AnyElement> = vec![self.render_toggle_row(
            "settings-debug-toggle",
            "Debug mode",
            debug_sub,
            "Zero logs are written by default. Enable Debug mode here or pass --debug on the command line to record bounded rotating diagnostic logs to oledprotect-debug.log on a non-blocking background thread.",
            self.config.log_enabled,
            palette,
            |this, _win, cx| {
                let next = !this.config.log_enabled;
                this.commit_config_change(
                    if next {
                        "Debug mode ON"
                    } else {
                        "Debug mode OFF"
                    },
                    move |cfg| cfg.log_enabled = next,
                    cx,
                );
            },
            cx,
        )];

        if debug_on {
            let size_title = "Max log size";
            let size_tip = "Maximum size of oledprotect-debug.log (maxLogSizeKB) before automatically rotating to .old. Default: 512 KB.";
            let dec_idx = best_log.saturating_sub(1);
            let inc_idx = (best_log + 1).min(LOG_SIZE_KB.len() - 1);
            let build_step_btn = |id: &'static str,
                                  tip_title: &'static str,
                                  glyph: &'static str,
                                  target: usize,
                                  disabled: bool,
                                  cx: &mut Context<Self>| {
                let kb = LOG_SIZE_KB[target];
                let lbl = LOG_SIZE_LABELS[target];
                div()
                    .id(id)
                    .w(px(28.0))
                    .h(px(28.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .bg(p.bg_control)
                    .border_1()
                    .border_color(p.border_hairline)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .when(disabled, |d| d.text_color(p.text_disabled))
                    .when(!disabled, |d| {
                        d.text_color(p.text_primary)
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
                    })
                    .tooltip(build_tooltip(tip_title, size_tip, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(tip_title.to_uppercase(), size_tip, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !disabled {
                            this.commit_config_change(
                                format!("Max log size -> {lbl}"),
                                move |cfg| cfg.max_log_size_kb = kb,
                                cx,
                            );
                        }
                    }))
                    .child(glyph)
            };
            let dec_btn = build_step_btn(
                "settings-log-dec",
                "Decrease max log size",
                "−",
                dec_idx,
                best_log == 0,
                cx,
            );
            let inc_btn = build_step_btn(
                "settings-log-inc",
                "Increase max log size",
                "+",
                inc_idx,
                best_log + 1 >= LOG_SIZE_KB.len(),
                cx,
            );
            debug_rows.push(
                div()
                    .id("settings-log-size-row")
                    .mx(px(6.0))
                    .my(px(2.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .hover(move |s| s.bg(p.bg_row_hover))
                    .tooltip(build_tooltip(size_title, size_tip, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(size_title.to_uppercase(), size_tip, cx);
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(size_title),
                            )
                            .child(info_badge(p)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .flex_shrink_0()
                            .child(dec_btn)
                            .child(
                                div()
                                    .min_w(px(54.0))
                                    .flex()
                                    .justify_center()
                                    .font_family(tokens::FONT_MONO)
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(LOG_SIZE_LABELS[best_log]),
                            )
                            .child(inc_btn),
                    )
                    .into_any_element(),
            );
        }

        let log_exists = self.telemetry.debug_log_exists;
        let dir_exists = self.telemetry.data_dir_exists;
        let open_log_label = if log_exists {
            format!(
                "Open Debug Log ({})",
                format_log_bytes(self.telemetry.debug_log_bytes)
            )
        } else {
            "Open Debug Log".to_string()
        };
        let open_log_tip = if log_exists {
            format!(
                "Opens {} in Notepad.",
                self.profile.debug_log_path.display()
            )
        } else {
            "No debug log file exists yet. Turn on Debug mode or launch with --debug to create one — OLEDProtect never creates empty log files.".to_string()
        };
        let open_dir_tip = if dir_exists {
            format!(
                "Opens {} in Windows File Explorer.",
                self.profile.data_dir.display()
            )
        } else {
            "The OLEDProtect data folder does not exist yet — nothing has been written to disk."
                .to_string()
        };

        let open_log_btn = self.render_settings_button(
            "settings-open-debug-log",
            open_log_label,
            log_exists,
            "Open Debug Log",
            open_log_tip,
            palette,
            |this, _win, cx| {
                if !this.telemetry.debug_log_exists {
                    return;
                }
                let path = this.profile.debug_log_path.clone();
                cx.background_executor()
                    .spawn(async move {
                        // Strict zero-create guard: only open if the file actually exists.
                        if path.exists() {
                            platform::open_file_in_notepad(&path);
                        }
                    })
                    .detach();
            },
            cx,
        );
        let open_dir_btn = self.render_settings_button(
            "settings-open-folder",
            "Open folder".to_string(),
            dir_exists,
            "Open folder",
            open_dir_tip,
            palette,
            |this, _win, cx| {
                let dir = this.profile.data_dir.clone();
                cx.background_executor()
                    .spawn(async move {
                        if dir.exists() {
                            platform::open_folder_in_explorer(&dir);
                        }
                    })
                    .detach();
            },
            cx,
        );
        debug_rows.push(
            div()
                .id("settings-debug-actions")
                .mx(px(6.0))
                .my(px(2.0))
                .px(px(12.0))
                .py(px(10.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(open_log_btn)
                .child(open_dir_btn)
                .into_any_element(),
        );
        let debug_section = glass_section("Diagnostics & debug", palette, debug_rows);

        // ── Maintenance ─────────────────────────────────────────────────────
        let maintenance_section = glass_section(
            "Maintenance",
            palette,
            vec![self.render_action_row(
                "settings-reset-defaults",
                "Reset defaults",
                "Restore the recommended 5-minute timer, exemptions, and app rules.",
                "Reset Defaults…",
                "Opens a confirmation dialog before restoring OLEDProtect's recommended OLED defaults (5-minute timer, Auto-hide taskbar ON, Discord in Never Block). Reversible with Ctrl+Z.",
                false,
                true,
                palette,
                |this, _win, cx| {
                    this.settings_menu_open = false;
                    this.active_modal = Some(ModalKind::ResetDefaults);
                    cx.notify();
                },
                cx,
            )],
        );

        let close_title = "Close Settings menu";
        let close_body = "Dismiss the Settings menu (Esc).";
        let drawer = div()
            .id("settings-menu-drawer")
            .absolute()
            .top(px(10.0))
            .right(px(10.0))
            .bottom(px(10.0))
            .w(tokens::SETTINGS_MENU_W)
            .rounded(tokens::RADIUS_PANE)
            .bg(p.bg_menu)
            .border_1()
            .border_color(p.border_strong)
            .shadow(p.menu_shadows())
            .occlude()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(52.0))
                    .px(px(18.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .child(
                        div()
                            .font_family(tokens::FONT_DISPLAY)
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("Settings"),
                    )
                    .child(
                        div()
                            .id("settings-menu-close")
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(tokens::RADIUS_CONTROL)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_row_hover))
                            .tooltip(build_tooltip(close_title, close_body, p))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                if *hovered {
                                    this.set_hover(close_title.to_uppercase(), close_body, cx);
                                }
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_settings_menu(cx);
                            }))
                            .child(icons::icon_close(p.text_secondary)),
                    ),
            )
            .child(
                div()
                    .id("settings-menu-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(runtime_section)
                    .child(debug_section)
                    .child(maintenance_section),
            );

        div()
            .absolute()
            .top(tokens::TITLEBAR_H)
            .left_0()
            .right_0()
            .bottom_0()
            .child(
                div()
                    .id("settings-menu-scrim")
                    .absolute()
                    .inset_0()
                    .bg(p.bg_modal_scrim)
                    .occlude()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_settings_menu(cx);
                    })),
            )
            .child(drawer)
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Pure OLED Stage Hero Header
    // -------------------------------------------------------------------------
    fn render_hero_header(&self, palette: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let p = *palette;
        let in_search = !self.global_search.trim().is_empty();
        let title = if in_search {
            "Search settings".to_string()
        } else {
            self.active_tab.label().to_string()
        };
        let subtitle = if in_search {
            format!(
                "Matches for \"{}\" — click any result to jump straight to its setting.",
                self.global_search.trim()
            )
        } else {
            self.active_tab.subtitle().to_string()
        };

        let undo_count = self.undo_stack.len();
        let undo_tip =
            "Undo your most recent change (Ctrl+Z). OLEDProtect keeps up to 20 instant undo steps.";
        let auto_tip = "Changes save automatically on a background thread via atomic file replacement and hot-reload the tray daemon.";

        div()
            .w_full()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(p.wizard_hero_tint(false), 0.0),
                linear_color_stop(p.transparent(), 1.0),
            ))
            .border_b_1()
            .border_color(p.border_subtle)
            .px(px(22.0))
            .py(px(14.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .font_family(tokens::FONT_DISPLAY)
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .truncate()
                            .child(subtitle),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .flex_shrink_0()
                    .when(undo_count > 0, |d| {
                        d.child(
                            div()
                                .id("header-undo-pill")
                                .h(px(28.0))
                                .px(px(11.0))
                                .rounded_full()
                                .bg(p.bg_control)
                                .border_1()
                                .border_color(p.border_strong)
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .cursor_pointer()
                                .hover(move |s| {
                                    s.bg(p.bg_control_hover).border_color(p.accent_border)
                                })
                                .tooltip(build_tooltip("Undo (Ctrl+Z)", undo_tip, p))
                                .on_hover(cx.listener(move |this, hovered, _, cx| {
                                    if *hovered {
                                        this.set_hover("UNDO (CTRL+Z)", undo_tip, cx);
                                    }
                                }))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.perform_undo(cx);
                                }))
                                .child(format!("↶ Undo ({undo_count})")),
                        )
                    })
                    .child(
                        div()
                            .id("header-autosaved-pill")
                            .h(px(28.0))
                            .px(px(8.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .tooltip(build_tooltip("Auto-saved", auto_tip, p))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                if *hovered {
                                    this.set_hover("AUTO-SAVED", auto_tip, cx);
                                }
                            }))
                            .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(p.accent))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_tertiary)
                                    .child("Auto-saved"),
                            ),
                    ),
            )
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Floating Cider Telemetry Dock + Instant Undo Pill (Sibling Outside Scroll!)
    // -------------------------------------------------------------------------
    fn render_floating_dock(&self, palette: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let p = *palette;
        let idle = self.effective_idle_secs();
        let timeout_u = self.config.idle_timeout_seconds.max(10);
        let timeout_f = f64::from(timeout_u);
        let ratio = (idle / timeout_f).clamp(0.0, 1.0) as f32;

        let (dot_col, state_label) = if self.local_paused {
            (p.warning, "Paused".to_string())
        } else if self.telemetry.report.exempt {
            let reason = self
                .telemetry
                .report
                .reasons
                .first()
                .cloned()
                .unwrap_or_else(|| "Exempt".to_string());
            (p.warning, format!("Exempt · {reason}"))
        } else {
            (p.accent, "Guarding".to_string())
        };

        let countdown = format!(
            "{} / {}",
            format_mm_ss(idle as u32),
            format_mm_ss(timeout_u)
        );
        let is_paused = self.local_paused;

        let pause_title = if is_paused {
            "Resume protection"
        } else {
            "Pause for 1 hour"
        };
        let pause_body = if is_paused {
            "Resume automatic OLED idle window minimization immediately."
        } else {
            "Temporarily pause OLED idle minimization for 1 hour across Settings and the background daemon."
        };
        let sweep_title = "Minimize now";
        let sweep_body = "Immediately minimize eligible open windows and clear taskbar alerts.";
        let dock_tip_body = "Live OLED idle countdown and quick actions synced with the 0 MB GPU tray daemon over lock-free shared memory.";

        // Passive centering wrapper — NEVER put `.occlude()` here!
        let mut stack = div()
            .absolute()
            .bottom(px(46.0))
            .left_0()
            .right_0()
            .px(px(16.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0));

        // Sibling Floating Instant Undo Pill (or status toast)
        if let Some(ref lbl) = self.undo_toast_label {
            let toast_text = format!("✓ {lbl}");
            let undo_body = "Click or press Ctrl+Z to immediately revert this change.";
            stack = stack.child(
                div()
                    .id("floating-undo-toast")
                    .occlude()
                    .rounded_full()
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(Hsla::from(p.bg_floating_dock_top), 0.0),
                        linear_color_stop(Hsla::from(p.bg_floating_dock_bottom), 1.0),
                    ))
                    .border_1()
                    .border_color(p.accent_border)
                    .shadow(p.dock_shadows())
                    .pl(px(14.0))
                    .pr(px(6.0))
                    .py(px(5.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(toast_text),
                    )
                    .child(
                        div()
                            .id("floating-undo-btn")
                            .px(px(10.0))
                            .py(px(3.0))
                            .rounded_full()
                            .bg(p.accent_soft)
                            .border_1()
                            .border_color(p.accent_border)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.accent).text_color(p.text_on_accent))
                            .tooltip(build_tooltip("Undo (Ctrl+Z)", undo_body, p))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                if *hovered {
                                    this.set_hover("UNDO (CTRL+Z)", undo_body, cx);
                                }
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.perform_undo(cx);
                            }))
                            .child("Undo Ctrl+Z"),
                    ),
            );
        } else if let Some(ref msg) = self.status_toast {
            stack = stack.child(
                div()
                    .id("floating-status-toast")
                    .occlude()
                    .rounded_full()
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(Hsla::from(p.bg_floating_dock_top), 0.0),
                        linear_color_stop(Hsla::from(p.bg_floating_dock_bottom), 1.0),
                    ))
                    .border_1()
                    .border_color(p.border_strong)
                    .shadow(p.dock_shadows())
                    .px(px(14.0))
                    .py(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(p.info))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(msg.clone()),
                    ),
            );
        }

        // Main Floating Telemetry Dock Pill (`.occlude()` strictly on this inner pill, ZERO material chip!)
        let dock_pill = div()
            .id("floating-telemetry-dock")
            .occlude()
            .rounded_full()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(Hsla::from(p.bg_floating_dock_top), 0.0),
                linear_color_stop(Hsla::from(p.bg_floating_dock_bottom), 1.0),
            ))
            .border_1()
            .border_color(p.border_dock_specular)
            .shadow(p.dock_shadows())
            .pl(px(14.0))
            .pr(px(8.0))
            .py(px(6.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .id("dock-telemetry-readout")
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .tooltip(build_tooltip("Live telemetry", dock_tip_body, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover("LIVE TELEMETRY", dock_tip_body, cx);
                        }
                    }))
                    .child(
                        div()
                            .w(px(7.5))
                            .h(px(7.5))
                            .rounded_full()
                            .bg(dot_col)
                            .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .max_w(px(150.0))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .truncate()
                            .child(state_label),
                    )
                    .child(
                        div()
                            .font_family(tokens::FONT_MONO)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .child(countdown),
                    )
                    .child(
                        div()
                            .w(px(76.0))
                            .h(px(4.5))
                            .rounded_full()
                            .bg(p.slider_track)
                            .overflow_hidden()
                            .child(div().h_full().w(relative(ratio)).rounded_full().bg(dot_col)),
                    ),
            )
            .child(div().w(px(1.0)).h(px(16.0)).bg(p.border_hairline))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("dock-pause-btn")
                            .w(px(28.0))
                            .h(px(26.0))
                            .rounded_full()
                            .bg(if is_paused {
                                p.warning_soft
                            } else {
                                p.bg_control
                            })
                            .border_1()
                            .border_color(if is_paused {
                                p.warning_border
                            } else {
                                p.border_hairline
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
                            .tooltip(build_tooltip(pause_title, pause_body, p))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                if *hovered {
                                    this.set_hover(pause_title.to_uppercase(), pause_body, cx);
                                }
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_pause(cx);
                            }))
                            .child(icons::pause_or_play_icon(
                                is_paused,
                                if is_paused { p.warning } else { p.text_primary },
                            )),
                    )
                    .child(
                        div()
                            .id("dock-sweep-btn")
                            .w(px(28.0))
                            .h(px(26.0))
                            .rounded_full()
                            .bg(p.bg_control)
                            .border_1()
                            .border_color(p.border_hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.accent_soft).border_color(p.accent_border))
                            .tooltip(build_tooltip(sweep_title, sweep_body, p))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                if *hovered {
                                    this.set_hover(sweep_title.to_uppercase(), sweep_body, cx);
                                }
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.trigger_sweep(cx);
                            }))
                            .child(icons::sweep_icon(p.accent)),
                    ),
            );

        // Live Diagnostics already shows the same countdown in its status hero, so the floating
        // telemetry pill stays hidden there (toasts above still appear).
        let hide_pill =
            self.active_tab == TabId::Diagnostics && self.global_search.trim().is_empty();
        if hide_pill {
            return stack.into_any_element();
        }
        stack.child(dock_pill).into_any_element()
    }
}

impl Render for OLEDProtectShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette();
        let in_search = !self.global_search.trim().is_empty();

        let body_content = if in_search {
            search::render_search_results(self, &palette, cx)
        } else {
            match self.active_tab {
                TabId::Protection => pages::protection::render_protection_page(self, &palette, cx),
                TabId::Exemptions => pages::exemptions::render_exemptions_page(self, &palette, cx),
                TabId::AppsRules => pages::apps_rules::render_apps_rules_page(self, &palette, cx),
                TabId::Diagnostics => {
                    pages::diagnostics::render_diagnostics_page(self, &palette, cx)
                }
            }
        };

        let titlebar = render_titlebar(
            window,
            &palette,
            self.profile.is_portable(),
            self.profile.window_title(),
            self.rail_expanded,
            &self.global_search,
            self.active_input == ActiveInput::GlobalSearch,
            self.input_cursor,
            self.input_selected_all,
            self.settings_menu_open,
            |_win, cx| {
                Self::with_shell(cx, |this, cx| {
                    this.rail_expanded = !this.rail_expanded;
                    cx.notify();
                });
            },
            |_win, cx| {
                Self::with_shell(cx, |this, cx| {
                    this.toggle_settings_menu(cx);
                });
            },
            |win, cx| {
                Self::with_shell(cx, |this, cx| {
                    this.settings_menu_open = false;
                    this.active_input = ActiveInput::GlobalSearch;
                    this.input_cursor = this.global_search.len();
                    this.input_selected_all = false;
                    this.focus_handle.focus(win, cx);
                    cx.notify();
                });
            },
            |_win, cx| {
                Self::with_shell(cx, |this, cx| {
                    this.global_search.clear();
                    this.active_input = ActiveInput::None;
                    this.input_cursor = 0;
                    this.input_selected_all = false;
                    cx.notify();
                });
            },
            Self::on_component_hover,
        );

        let settings_overlay = self
            .settings_menu_open
            .then(|| self.render_settings_menu(&palette, cx));

        let modal_overlay = self.active_modal.map(|kind| match kind {
            ModalKind::ResetDefaults => render_confirm_modal(
                "Reset to OLED defaults?",
                "This restores recommended OLED settings: 5-minute idle timer, Auto-hide taskbar ON, Discord in Never Block, and music apps minimizing automatically. You can undo this anytime with Ctrl+Z.",
                "Reset defaults",
                &palette,
                |_win, cx| {
                    Self::with_shell(cx, |this, cx| {
                        this.active_modal = None;
                        cx.notify();
                    });
                },
                |_win, cx| {
                    Self::with_shell(cx, |this, cx| {
                        this.active_modal = None;
                        this.perform_reset_defaults(cx);
                    });
                },
                Self::on_component_hover,
            ),
            ModalKind::Uninstall => render_confirm_modal(
                "Uninstall OLEDProtect?",
                "Stops the background tray daemon, removes OLEDProtect_AutoStart, restores your original Windows taskbar auto-hide setting from backup_state.json, removes Start Menu & Installed Apps entries, and deletes installed files.",
                "Uninstall OLEDProtect",
                &palette,
                |_win, cx| {
                    Self::with_shell(cx, |this, cx| {
                        this.active_modal = None;
                        cx.notify();
                    });
                },
                |_win, cx| {
                    Self::with_shell(cx, |this, cx| {
                        this.active_modal = None;
                        this.run_uninstall_flow(cx);
                    });
                },
                Self::on_component_hover,
            ),
        });

        div()
            .id("oledprotect-root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .size_full()
            .bg(palette.bg_window)
            .text_color(palette.text_primary)
            .font_family(tokens::FONT_TEXT)
            .flex()
            .flex_col()
            .child(titlebar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p(px(10.0))
                    .flex()
                    .gap(px(10.0))
                    .child(self.render_sidebar_rail(&palette, cx))
                    // Right Pure #000000 OLED Stage
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .rounded(tokens::RADIUS_PANE)
                            .bg(palette.bg_stage)
                            .border_1()
                            .border_color(palette.border_hairline)
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(self.render_hero_header(&palette, cx))
                            .child(
                                div()
                                    .id("stage-scroll-content")
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .overflow_y_scroll()
                                    .px(px(22.0))
                                    .pt(px(14.0))
                                    .pb(tokens::FLOATING_DOCK_CLEARANCE)
                                    .child(body_content),
                            )
                            // Floating Telemetry Dock rendered as sibling outside scroll
                            .child(self.render_floating_dock(&palette, cx))
                            // Shared non-truncated bottom Hover Inspector Dock
                            .child(render_inspector_dock(&self.hover, &palette)),
                    ),
            )
            .when_some(settings_overlay, |d, menu| d.child(menu))
            .when_some(modal_overlay, |d, modal| d.child(modal))
    }
}

fn inspect_debug_log(path: &Path) -> (bool, u64) {
    match fs::metadata(path) {
        Ok(meta) if meta.is_file() => (true, meta.len()),
        _ => (false, 0),
    }
}

fn path_like_to_string(p: impl AsRef<Path>) -> String {
    p.as_ref().to_string_lossy().into_owned()
}

fn collect_telemetry_snapshot(profile: &RuntimeProfile, cfg: &AppConfig) -> TelemetrySnapshot {
    let daemon_state = ipc::read_runtime_state(profile);
    let daemon_connected = daemon_state
        .as_ref()
        .map(|s| ipc::is_daemon_state_fresh_for(s, u64::from(cfg.poll_interval_seconds)))
        .unwrap_or(false);

    // Lazily start Raw Input off-thread ONLY when daemon is disconnected (zero startup stall).
    if !daemon_connected && !platform::is_raw_input_tracker_active() {
        platform::start_real_input_tracker(profile.raw_input_wnd_class());
    }

    let (idle_secs, os_idle_secs, filtered_phantom_count, report, taskbar_auto_hide) =
        if daemon_connected && let Some(ref st) = daemon_state {
            let rep = evaluate_activity_from_daemon(cfg, st);
            (
                st.idle_secs,
                st.os_idle_secs,
                st.filtered_phantom_count,
                rep,
                st.taskbar_auto_hide,
            )
        } else {
            let idle = platform::get_input_idle_seconds();
            let os_idle = platform::get_os_last_input_seconds();
            let phantoms = platform::get_filtered_phantom_input_count();
            let rep = evaluate_activity_with_config(cfg);
            let tb = platform::get_taskbar_auto_hide();
            (idle, os_idle, phantoms, rep, tb)
        };

    let is_installed = if profile.allow_os_integration() {
        installer::is_installed()
    } else {
        false
    };
    let (debug_log_exists, debug_log_bytes) = inspect_debug_log(&profile.debug_log_path);
    let data_dir_exists = profile.data_dir.exists();
    let running_tasks = platform::enumerate_running_tasks(&report.active_audio_sessions);

    TelemetrySnapshot {
        idle_secs,
        os_idle_secs,
        filtered_phantom_count,
        report,
        taskbar_auto_hide,
        is_installed,
        debug_log_exists,
        debug_log_bytes,
        data_dir_exists,
        daemon_state,
        daemon_connected,
        running_tasks,
    }
}

fn format_log_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_mm_ss(total_secs: u32) -> String {
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

fn clamp_char_boundary(s: &str, idx: usize) -> usize {
    let mut pos = idx.min(s.len());
    while pos > 0 && !s.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let pos = clamp_char_boundary(s, idx);
    s[..pos]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let pos = clamp_char_boundary(s, idx);
    if pos >= s.len() {
        return s.len();
    }
    s[pos..]
        .chars()
        .next()
        .map(|c| pos + c.len_utf8())
        .unwrap_or(s.len())
}

fn delete_word_before_cursor(buf: &mut String, cursor: &mut usize) {
    let end = clamp_char_boundary(buf, *cursor);
    if end == 0 {
        *cursor = 0;
        return;
    }
    let mut start = end;
    while start > 0 {
        let prev = prev_char_boundary(buf, start);
        if buf[prev..start].chars().all(|c| c.is_whitespace()) {
            start = prev;
        } else {
            break;
        }
    }
    while start > 0 {
        let prev = prev_char_boundary(buf, start);
        if buf[prev..start].chars().all(|c| !c.is_whitespace()) {
            start = prev;
        } else {
            break;
        }
    }
    buf.drain(start..end);
    *cursor = start;
}

pub fn format_with_caret(text: &str, cursor: usize) -> String {
    let pos = clamp_char_boundary(text, cursor);
    let mut out = String::with_capacity(text.len() + 1);
    out.push_str(&text[..pos]);
    out.push('|');
    out.push_str(&text[pos..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_helpers_handle_ascii_and_utf8() {
        let s = "ab⚡cd";
        assert_eq!(format_with_caret(s, 0), "|ab⚡cd");
        assert_eq!(format_with_caret(s, 2), "ab|⚡cd");
        let after_bolt = next_char_boundary(s, 2);
        assert_eq!(format_with_caret(s, after_bolt), "ab⚡|cd");
        assert_eq!(prev_char_boundary(s, after_bolt), 2);
        assert_eq!(format_with_caret(s, 999), "ab⚡cd|");

        let mut buf = "hello world test".to_string();
        let mut cursor = 11;
        delete_word_before_cursor(&mut buf, &mut cursor);
        assert_eq!(buf, "hello  test");
        assert_eq!(cursor, 6);
    }
}
