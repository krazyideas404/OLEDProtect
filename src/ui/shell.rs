// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// StillGuard v3.0 Iteration C Shell: Slim Cider Mini-Rail + Pure #000000 OLED Stage +
// Floating Telemetry Dock + Instant Auto-Apply & 20-step Ctrl+Z Undo + Dual Hover Inspector.

use crate::config::{AppConfig, clean_process_name};
use crate::engine::{ActivityReport, evaluate_activity_with_config, minimize_all_apps_with_config};
use crate::installer;
use crate::ipc::{
    self, WM_SG_MINIMIZE_NOW, WM_SG_PAUSE_HOURS, WM_SG_RELOAD_CONFIG, WM_SG_RESUME,
};
use crate::platform;
use crate::ui::components::modal::render_confirm_modal;
use crate::ui::components::slider::{
    SliderTrackBounds, new_slider_track_bounds, render_glass_slider,
};
use crate::ui::components::titlebar::render_titlebar;
use crate::ui::components::toggle::render_toggle_switch;
use crate::ui::components::tooltip::{build_tooltip, build_tooltip_owned, info_badge};
use crate::ui::icons;
use crate::ui::pages;
use crate::ui::search;
use crate::ui::state::{
    ActiveInput, HoverInfo, ModalKind, RuleCategory, TabId, TelemetrySnapshot, UndoEntry,
};
use crate::ui::theme::ThemePalette;
use crate::ui::tokens;
use gpui::{
    AnyElement, App, ClipboardItem, Context, FocusHandle, FontWeight, Global, Hsla, KeyDownEvent,
    SharedString, WeakEntity, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
    relative,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

const MAX_UNDO_STEPS: usize = 20;

/// Global weak handle enabling zero-capture (`Copy`) component callbacks to dispatch into `StillGuardShell`.
struct ShellHandle(WeakEntity<StillGuardShell>);
impl Global for ShellHandle {}

pub struct StillGuardShell {
    pub focus_handle: FocusHandle,
    pub app_dir: PathBuf,
    pub config_path: PathBuf,
    pub config: AppConfig,

    pub taskbar_auto_hide: bool,
    pub startup_enabled: bool,
    pub startup_busy: bool,
    pub install_busy: bool,

    pub win11_mica_supported: bool,
    pub transparency_enabled: bool,
    pub reduced_motion: bool,

    pub active_tab: TabId,
    pub rail_expanded: bool,
    pub active_rule_cat: RuleCategory,

    pub active_input: ActiveInput,
    pub input_cursor: usize,
    pub input_selected_all: bool,
    pub global_search: String,
    pub rule_filter: String,
    pub rule_add_input: String,

    pub selected_only: bool,
    pub running_only: bool,

    pub expand_timing: bool,
    pub expand_adv_signals: bool,
    pub expand_logging: bool,

    pub idle_slider_bounds: SliderTrackBounds,
    pub poll_slider_bounds: SliderTrackBounds,
    pub cooldown_slider_bounds: SliderTrackBounds,
    slider_drag_snapshot: Option<AppConfig>,

    pub telemetry: TelemetrySnapshot,
    pub local_paused: bool,

    pub undo_stack: Vec<UndoEntry>,
    pub undo_toast_label: Option<String>,
    pub undo_toast_gen: u64,
    pub status_toast: Option<String>,
    pub status_toast_gen: u64,

    pub hover: HoverInfo,
    pub active_modal: Option<ModalKind>,
}

impl StillGuardShell {
    pub fn new(
        app_dir: PathBuf,
        config_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.set_global(ShellHandle(cx.entity().downgrade()));

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let config = AppConfig::load_from_file(&config_path).unwrap_or_default();
        let win11_mica_supported = platform::is_win11_mica_supported();
        let transparency_enabled = platform::is_transparency_enabled();
        let reduced_motion = platform::is_reduced_motion_enabled();
        let taskbar_auto_hide = platform::get_taskbar_auto_hide();
        let is_installed = installer::is_installed();

        let initial_telemetry = TelemetrySnapshot {
            idle_secs: platform::get_input_idle_seconds(),
            os_idle_secs: platform::get_os_last_input_seconds(),
            filtered_phantom_count: platform::get_filtered_phantom_input_count(),
            report: ActivityReport {
                is_exempt_active: false,
                reasons: Vec::new(),
                notification_state: 0,
                execution_state: 0,
                foreground: None,
                visible_windows: Vec::new(),
            },
            taskbar_auto_hide,
            is_installed,
            daemon_state: None,
            daemon_connected: false,
            running_apps: BTreeMap::new(),
        };

        // Query Windows Task Scheduler startup state off the UI thread so first frame never stalls.
        cx.spawn(async move |this, cx| {
            let enabled = cx
                .background_executor()
                .spawn(async { installer::is_startup_enabled() })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.startup_enabled = enabled;
                view.startup_busy = false;
                cx.notify();
            });
        })
        .detach();

        // Continuous 1-second off-thread telemetry refresh loop (runs immediate initial scan first).
        cx.spawn(async move |this, cx| {
            let mut first = true;
            loop {
                if !first {
                    cx.background_executor()
                        .timer(Duration::from_secs(1))
                        .await;
                }
                first = false;

                let inputs = this.update(cx, |view, _| {
                    (view.app_dir.clone(), view.config.clone())
                });
                let Ok((dir, cfg_snapshot)) = inputs else {
                    break;
                };

                let snap = cx
                    .background_executor()
                    .spawn(async move { collect_telemetry_snapshot(dir, cfg_snapshot) })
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
            app_dir,
            config_path,
            config,
            taskbar_auto_hide,
            startup_enabled: false,
            startup_busy: true,
            install_busy: false,
            win11_mica_supported,
            transparency_enabled,
            reduced_motion,
            active_tab: TabId::Protection,
            rail_expanded: false,
            active_rule_cat: RuleCategory::NeverBlock,
            active_input: ActiveInput::None,
            input_cursor: 0,
            input_selected_all: false,
            global_search: String::new(),
            rule_filter: String::new(),
            rule_add_input: String::new(),
            selected_only: false,
            running_only: false,
            expand_timing: false,
            expand_adv_signals: false,
            expand_logging: false,
            idle_slider_bounds: new_slider_track_bounds(),
            poll_slider_bounds: new_slider_track_bounds(),
            cooldown_slider_bounds: new_slider_track_bounds(),
            slider_drag_snapshot: None,
            telemetry: initial_telemetry,
            local_paused: false,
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
        f: impl FnOnce(&mut StillGuardShell, &mut Context<StillGuardShell>),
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
        ThemePalette::for_material(self.config.ui_material, self.transparency_enabled)
    }

    pub fn log_path(&self) -> PathBuf {
        self.app_dir.join("oled_protect.log")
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
            self.local_paused = st.is_manual_paused;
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
            cx.background_executor()
                .timer(Duration::from_secs(5))
                .await;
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
            cx.background_executor()
                .timer(Duration::from_secs(4))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.status_toast_gen == toast_gen {
                    view.status_toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn persist_config_and_notify_daemon(&self, cx: &mut Context<Self>) -> Result<(), String> {
        self.config.save_to_file(&self.config_path)?;
        cx.background_executor()
            .spawn(async {
                let _ = ipc::send_daemon_command(WM_SG_RELOAD_CONFIG, 0);
            })
            .detach();
        Ok(())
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
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let prev_config = self
            .slider_drag_snapshot
            .take()
            .unwrap_or_else(|| self.config.clone());
        let prev_material = self.config.ui_material;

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

        if let Err(err) = self.persist_config_and_notify_daemon(cx) {
            self.show_status_toast(format!("Save error: {err}"), cx);
        } else {
            self.show_undo_toast(label_str, cx);
        }

        if self.config.ui_material != prev_material
            && let Some(win) = window
        {
            let appearance = ThemePalette::backdrop_appearance(
                self.config.ui_material,
                self.win11_mica_supported,
                self.transparency_enabled,
            );
            win.set_background_appearance(appearance);
        }

        cx.notify();
    }

    pub fn toggle_taskbar(&mut self, cx: &mut Context<Self>) {
        let prev_taskbar = self.taskbar_auto_hide;
        let next = !prev_taskbar;
        self.taskbar_auto_hide = next;
        self.telemetry.taskbar_auto_hide = next;

        let label = if next {
            "Taskbar Auto-Hide ON".to_string()
        } else {
            "Taskbar Auto-Hide OFF".to_string()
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
        if self.startup_busy {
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
                "StillGuard is actively monitoring idle time and smart exemptions to protect your OLED panel."
            },
            cx,
        );

        cx.background_executor()
            .spawn(async move {
                if next_paused {
                    let _ = ipc::send_daemon_command(WM_SG_PAUSE_HOURS, 1);
                } else {
                    let _ = ipc::send_daemon_command(WM_SG_RESUME, 0);
                }
            })
            .detach();
    }

    pub fn trigger_sweep(&mut self, cx: &mut Context<Self>) {
        let cfg = self.config.clone();
        self.show_status_toast("Running OLED desktop sweep...", cx);

        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    if ipc::send_daemon_command(WM_SG_MINIMIZE_NOW, 0) {
                        None
                    } else {
                        Some(minimize_all_apps_with_config(&cfg))
                    }
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                let msg = match outcome {
                    None => "Sent OLED desktop sweep to background tray daemon.".to_string(),
                    Some(n) if n > 0 => format!(
                        "Minimized {n} open window(s) and cleared taskbar attention flashes."
                    ),
                    Some(_) => {
                        "Desktop is already clear (no eligible open windows to minimize)."
                            .to_string()
                    }
                };
                view.show_status_toast(msg.clone(), cx);
                view.set_hover("OLED DESKTOP SWEEP", msg, cx);
            });
        })
        .detach();
    }

    pub fn run_install_off_thread(&mut self, cx: &mut Context<Self>) {
        if self.install_busy {
            return;
        }
        self.install_busy = true;
        self.show_status_toast("Installing StillGuard to LocalAppData...", cx);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async { installer::install(false, false, true) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.install_busy = false;
                match res {
                    Ok(_) => {
                        view.telemetry.is_installed = true;
                        view.startup_enabled = true;
                        view.taskbar_auto_hide = true;
                        view.telemetry.taskbar_auto_hide = true;
                        view.show_status_toast(
                            "Installed cleanly to LocalAppData with Start Menu & Installed Apps.",
                            cx,
                        );
                    }
                    Err(err) => {
                        view.show_status_toast(format!("Install failed: {err}"), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn run_uninstall_off_thread(&mut self, cx: &mut Context<Self>) {
        if self.install_busy {
            return;
        }
        self.install_busy = true;
        self.show_status_toast("Uninstalling StillGuard & restoring taskbar...", cx);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async {
                    let running_inside = installer::is_running_from_install_dir();
                    let out = installer::uninstall(false, false, true);
                    let tb = platform::get_taskbar_auto_hide();
                    (out, tb, running_inside)
                })
                .await;
            let (out, tb, running_inside) = res;
            let should_quit = out.is_ok() && running_inside;
            let _ = this.update(cx, |view, cx| {
                view.install_busy = false;
                match out {
                    Ok(_) => {
                        view.telemetry.is_installed = false;
                        view.startup_enabled = false;
                        view.taskbar_auto_hide = tb;
                        view.telemetry.taskbar_auto_hide = tb;
                        if running_inside {
                            view.show_status_toast(
                                "StillGuard uninstalled. Closing Settings to complete cleanup...",
                                cx,
                            );
                        } else {
                            view.show_status_toast(
                                "StillGuard uninstalled cleanly and taskbar auto-hide restored.",
                                cx,
                            );
                        }
                    }
                    Err(err) => {
                        view.show_status_toast(format!("Uninstall failed: {err}"), cx);
                    }
                }
                cx.notify();
            });
            if should_quit {
                cx.background_executor()
                    .timer(Duration::from_millis(1_200))
                    .await;
                let _ = this.update(cx, |_view, cx| {
                    cx.quit();
                });
            }
        })
        .detach();
    }

    pub fn perform_reset_defaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prev_config = self.config.clone();
        let prev_taskbar = self.taskbar_auto_hide;
        let prev_startup = self.startup_enabled;
        let prev_material = self.config.ui_material;

        self.config = AppConfig::default();
        self.taskbar_auto_hide = true;
        self.telemetry.taskbar_auto_hide = true;

        self.push_undo_entry(
            "Reset to OLED Defaults".to_string(),
            prev_config,
            prev_taskbar,
            prev_startup,
        );

        if let Err(err) = self.persist_config_and_notify_daemon(cx) {
            self.show_status_toast(format!("Reset save error: {err}"), cx);
        } else {
            self.show_undo_toast("Reset to OLED Defaults".to_string(), cx);
        }

        if self.config.ui_material != prev_material {
            let appearance = ThemePalette::backdrop_appearance(
                self.config.ui_material,
                self.win11_mica_supported,
                self.transparency_enabled,
            );
            window.set_background_appearance(appearance);
        }

        cx.background_executor()
            .spawn(async {
                platform::set_taskbar_auto_hide(true);
            })
            .detach();

        self.set_hover(
            "OLED DEFAULTS RESTORED",
            "Recommended OLED-safe defaults (5-minute timeout, Discord never blocks, music apps minimize, Taskbar Auto-Hide ON) are active. Press Ctrl+Z to undo.",
            cx,
        );
    }

    pub fn perform_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.undo_stack.pop() else {
            self.show_status_toast("Nothing to undo", cx);
            cx.notify();
            return;
        };

        let prev_material = self.config.ui_material;
        self.config = entry.prev_config;
        let _ = self.persist_config_and_notify_daemon(cx);

        if self.config.ui_material != prev_material {
            let appearance = ThemePalette::backdrop_appearance(
                self.config.ui_material,
                self.win11_mica_supported,
                self.transparency_enabled,
            );
            window.set_background_appearance(appearance);
        }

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

        if entry.prev_startup != self.startup_enabled && !self.startup_busy {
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
        let dir = self.app_dir.clone();
        let cfg = self.config.clone();
        cx.spawn(async move |this, cx| {
            let snap = cx
                .background_executor()
                .spawn(async move { collect_telemetry_snapshot(dir, cfg) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.apply_telemetry_snapshot(snap);
                view.show_status_toast("Live diagnostics & running apps refreshed", cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_rule_item(&mut self, raw_value: String, cx: &mut Context<Self>) {
        let cat = self.active_rule_cat;
        let is_proc = cat.is_process_list();
        let normalized = if is_proc {
            clean_process_name(&raw_value)
        } else {
            raw_value.trim().to_string()
        };
        if normalized.is_empty() {
            return;
        }
        let exists = cat
            .list(&self.config)
            .iter()
            .any(|v| v.eq_ignore_ascii_case(&normalized));
        let label = if exists {
            format!("Removed '{}' from {}", normalized, cat.label())
        } else {
            format!("Added '{}' to {}", normalized, cat.label())
        };

        self.commit_config_change(
            label,
            move |cfg| {
                let list = cat.list_mut(cfg);
                if let Some(pos) = list
                    .iter()
                    .position(|v| v.eq_ignore_ascii_case(&normalized))
                {
                    list.remove(pos);
                } else {
                    list.push(normalized);
                }
            },
            None,
            cx,
        );
    }

    pub fn commit_custom_rule_entry(&mut self, cx: &mut Context<Self>) {
        let cat = self.active_rule_cat;
        let raw = self.rule_add_input.trim().to_string();
        let cleaned = if cat.is_process_list() {
            clean_process_name(&raw)
        } else {
            raw
        };
        if cleaned.is_empty() {
            return;
        }
        self.rule_add_input.clear();
        self.input_cursor = 0;
        self.input_selected_all = false;

        let already = cat
            .list(&self.config)
            .iter()
            .any(|v| v.eq_ignore_ascii_case(&cleaned));
        if already {
            self.show_status_toast(
                format!("'{}' is already in {}", cleaned, cat.label()),
                cx,
            );
            cx.notify();
            return;
        }

        let label = format!("Added '{}' to {}", cleaned, cat.label());
        self.commit_config_change(
            label,
            move |cfg| {
                cat.list_mut(cfg).push(cleaned);
            },
            None,
            cx,
        );
    }

    fn active_input_buf(&self) -> &str {
        match self.active_input {
            ActiveInput::GlobalSearch => &self.global_search,
            ActiveInput::RuleFilter => &self.rule_filter,
            ActiveInput::RuleAdd => &self.rule_add_input,
            ActiveInput::None => "",
        }
    }

    fn active_input_buf_mut(&mut self) -> &mut String {
        match self.active_input {
            ActiveInput::GlobalSearch => &mut self.global_search,
            ActiveInput::RuleFilter => &mut self.rule_filter,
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
                "3" => Some(TabId::AppsMedia),
                "4" => Some(TabId::SystemLive),
                _ => None,
            };
            if let Some(tab) = target {
                self.active_tab = tab;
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
            self.perform_undo(window, cx);
            return;
        }

        // Layered Escape dismiss: modal -> search -> blur input -> close window
        if ks.key.eq_ignore_ascii_case("escape") {
            if self.active_modal.is_some() {
                self.active_modal = None;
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

        if self.active_modal.is_some() || self.active_input == ActiveInput::None {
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
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(subtitle),
                    ),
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
                            .hover(move |s| {
                                s.bg(p.bg_control_hover).border_color(p.border_strong)
                            })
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
        let slider_id: &'static str = id;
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
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .child(subtitle),
                            ),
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
                            .hover(move |s| {
                                s.bg(p.bg_control_hover).border_color(p.border_strong)
                            })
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
                    .child(render_glass_slider(slider_id, ratio, bounds, palette, on_ratio))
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
                            .hover(move |s| {
                                s.bg(p.bg_control_hover).border_color(p.border_strong)
                            })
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
    // Left Slim Cider Mini-Rail
    // -------------------------------------------------------------------------
    fn render_mini_rail(&self, palette: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let p = *palette;
        let in_search = !self.global_search.trim().is_empty();
        let total_rules = RuleCategory::total_rule_count(&self.config);
        let expanded = self.rail_expanded;

        let mut nav_col = div().flex().flex_col().gap(px(6.0)).w_full();

        for tab in TabId::ALL {
            let active = !in_search && self.active_tab == tab;
            let tab_title = tab.title();
            let tab_sub = tab.subtitle();
            let icon_color = if active { p.accent } else { p.text_secondary };
            let badge = if tab == TabId::AppsMedia {
                Some(total_rules.to_string())
            } else {
                None
            };

            let shortcut_hint = format!("Alt+{}", tab.index() + 1);
            let tooltip_title = format!("{tab_title} ({shortcut_hint})");

            nav_col = nav_col.child(
                div()
                    .id(SharedString::from(format!("rail-tab-{}", tab.index())))
                    .relative()
                    .w_full()
                    .when(expanded, |d| {
                        d.h(px(40.0))
                            .px(px(10.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                    })
                    .when(!expanded, |d| {
                        d.h(px(50.0))
                            .px(px(4.0))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(4.0))
                    })
                    .rounded(tokens::RADIUS_CONTROL)
                    .border_1()
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(p.accent_soft).border_color(p.accent_border)
                    })
                    .when(!active, |d| {
                        d.border_color(p.transparent())
                            .hover(move |s| s.bg(p.bg_row_hover))
                    })
                    .tooltip(build_tooltip_owned(
                        tooltip_title,
                        tab_sub.to_string(),
                        p,
                    ))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(tab_title.to_uppercase(), tab_sub, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.global_search.clear();
                        this.active_input = ActiveInput::None;
                        this.input_selected_all = false;
                        this.active_tab = tab;
                        if tab == TabId::AppsMedia || tab == TabId::SystemLive {
                            this.refresh_telemetry_now(cx);
                        }
                        cx.notify();
                    }))
                    // Glowing 3px vertical emerald active selection indicator
                    .when(active, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left(px(0.0))
                                .top(px(9.0))
                                .bottom(px(9.0))
                                .w(px(3.0))
                                .rounded_full()
                                .bg(p.accent)
                                .shadow(p.accent_glow_shadow()),
                        )
                    })
                    .when(expanded, |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .min_w_0()
                                .flex_1()
                                .child(icons::nav_icon(tab.index(), icon_color))
                                .child(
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
                                        .truncate()
                                        .child(tab.label()),
                                ),
                        )
                        .when_some(badge.clone(), |inner, b| {
                            inner.child(
                                div()
                                    .px(px(6.0))
                                    .py(px(1.0))
                                    .rounded_full()
                                    .bg(if active { p.accent_soft } else { p.bg_control })
                                    .border_1()
                                    .border_color(if active {
                                        p.accent_border
                                    } else {
                                        p.border_subtle
                                    })
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if active { p.accent } else { p.text_tertiary })
                                    .child(b),
                            )
                        })
                    })
                    .when(!expanded, |d| {
                        d.child(icons::nav_icon(tab.index(), icon_color))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if active {
                                        p.text_primary
                                    } else {
                                        p.text_tertiary
                                    })
                                    .child(tab.short_label()),
                            )
                            .when_some(badge, |inner, b| {
                                inner.child(
                                    div()
                                        .absolute()
                                        .top(px(3.0))
                                        .right(px(4.0))
                                        .px(px(4.0))
                                        .rounded_full()
                                        .bg(p.bg_control)
                                        .border_1()
                                        .border_color(p.border_subtle)
                                        .text_xs()
                                        .text_color(if active {
                                            p.accent
                                        } else {
                                            p.text_tertiary
                                        })
                                        .child(b),
                                )
                            })
                    }),
            );
        }

        let reset_title = "Reset to OLED Defaults";
        let reset_body = "Opens a confirmation dialog before restoring StillGuard's recommended OLED-safe settings (5-minute timeout, Taskbar Auto-Hide ON, Discord never blocks). Reversible with Ctrl+Z.";

        let reset_btn = div()
            .id("rail-reset-defaults")
            .w_full()
            .h(px(36.0))
            .px(px(8.0))
            .rounded(tokens::RADIUS_CONTROL)
            .bg(p.bg_control)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.text_secondary)
            .cursor_pointer()
            .hover(move |s| {
                s.bg(p.bg_control_hover)
                    .border_color(p.border_strong)
                    .text_color(p.text_primary)
            })
            .tooltip(build_tooltip(reset_title, reset_body, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(reset_title.to_uppercase(), reset_body, cx);
                }
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.active_modal = Some(ModalKind::ResetDefaults);
                cx.notify();
            }))
            .child("↺")
            .when(expanded, |d| d.child("Reset Defaults"));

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
            .flex_shrink_0()
            .child(nav_col)
            .child(reset_btn)
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Subtle Page-Glow Hero Header
    // -------------------------------------------------------------------------
    fn render_hero_header(&self, palette: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let p = *palette;
        let in_search = !self.global_search.trim().is_empty();
        let title = if in_search {
            "Search Settings".to_string()
        } else {
            self.active_tab.title().to_string()
        };
        let subtitle = if in_search {
            format!(
                "Matches for \"{}\" — click any item to jump directly to its control.",
                self.global_search.trim()
            )
        } else {
            self.active_tab.subtitle().to_string()
        };

        let undo_count = self.undo_stack.len();
        let undo_tip = "Undo your most recent setting change (Ctrl+Z). StillGuard keeps up to 20 instant auto-save history steps.";
        let auto_tip = "Every toggle, preset, slider release, and app rule writes atomically to config.json and hot-reloads the background daemon immediately.";

        div()
            .w_full()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(p.page_glow(self.active_tab, in_search), 0.0),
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
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.perform_undo(window, cx);
                                }))
                                .child(format!("↶ Undo ({undo_count})")),
                        )
                    })
                    .child(
                        div()
                            .id("header-autosaved-pill")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded_full()
                            .bg(p.accent_soft)
                            .border_1()
                            .border_color(p.accent_border)
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .tooltip(build_tooltip("Auto-Saved Live", auto_tip, p))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                if *hovered {
                                    this.set_hover("AUTO-SAVED LIVE", auto_tip, cx);
                                }
                            }))
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(p.accent))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.accent)
                                    .child("Auto-Saved"),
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
        } else if self.telemetry.report.is_exempt_active {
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
        let mat_short = self.config.ui_material.short_label();
        let mat_next = self.config.ui_material.next();
        let mat_tip = format!(
            "Current surface: {}. Click to cycle to {} (Mica -> Glass -> Pure #000000 OLED).",
            self.config.ui_material.display_name(),
            mat_next.display_name()
        );

        let pause_title = if is_paused {
            "Resume OLED Protection"
        } else {
            "Pause Protection (1 Hour)"
        };
        let pause_body = if is_paused {
            "Resume automatic OLED idle window minimization immediately."
        } else {
            "Temporarily pause OLED idle minimization for 1 hour across both the Settings UI and background tray daemon."
        };
        let sweep_title = "Minimize All Now (OLED Sweep)";
        let sweep_body = "Immediately minimize eligible open windows and clear taskbar flashes to test OLED desktop protection.";
        let dock_tip_body = "Real-time OLED countdown and quick controls floating above every tab. Synchronized live with StillGuard's 0.0 MB VRAM background tray daemon.";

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
            let undo_body = "Click or press Ctrl+Z to immediately revert this setting and restore config.json.";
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
                            .tooltip(build_tooltip("Undo Change (Ctrl+Z)", undo_body, p))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                if *hovered {
                                    this.set_hover("UNDO CHANGE (CTRL+Z)", undo_body, cx);
                                }
                            }))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.perform_undo(window, cx);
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

        // Main Floating Cider Telemetry Dock Pill (`.occlude()` ONLY on this inner pill!)
        let dock_pill = div()
            .id("floating-cider-dock")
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
            // Status indicator + countdown + mini progress bar
            .child(
                div()
                    .id("dock-telemetry-readout")
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .tooltip(build_tooltip("Live OLED Telemetry Dock", dock_tip_body, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover("LIVE OLED TELEMETRY DOCK", dock_tip_body, cx);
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
                            .max_w(px(140.0))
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
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(ratio))
                                    .rounded_full()
                                    .bg(dot_col),
                            ),
                    ),
            )
            // Hairline separator
            .child(div().w(px(1.0)).h(px(16.0)).bg(p.border_hairline))
            // Quick actions: Pause/Resume, Sweep, Material Cycle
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
                            .hover(move |s| {
                                s.bg(p.bg_control_hover).border_color(p.border_strong)
                            })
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
                            .hover(move |s| {
                                s.bg(p.accent_soft).border_color(p.accent_border)
                            })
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
                    )
                    .child(
                        div()
                            .id("dock-material-chip")
                            .h(px(26.0))
                            .px(px(10.0))
                            .rounded_full()
                            .bg(p.bg_control)
                            .border_1()
                            .border_color(p.border_hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(tokens::FONT_MONO)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_secondary)
                            .cursor_pointer()
                            .hover(move |s| {
                                s.bg(p.bg_control_hover)
                                    .border_color(p.border_strong)
                                    .text_color(p.text_primary)
                            })
                            .tooltip(build_tooltip_owned(
                                "Cycle OLED Surface Material".to_string(),
                                mat_tip.clone(),
                                p,
                            ))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                if *hovered {
                                    this.set_hover(
                                        "OLED SURFACE MATERIAL",
                                        mat_tip.clone(),
                                        cx,
                                    );
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let next = this.config.ui_material.next();
                                this.commit_config_change(
                                    format!("Surface Material -> {}", next.display_name()),
                                    move |cfg| cfg.ui_material = next,
                                    Some(window),
                                    cx,
                                );
                            }))
                            .child(mat_short),
                    ),
            );

        stack.child(dock_pill).into_any_element()
    }

    // -------------------------------------------------------------------------
    // Instant Non-Truncated Bottom Inspector Dock
    // -------------------------------------------------------------------------
    fn render_inspector_dock(&self, palette: &ThemePalette) -> AnyElement {
        let p = *palette;

        div()
            .w_full()
            .min_h(tokens::INSPECTOR_DOCK_MIN_H)
            .bg(p.bg_inspector)
            .border_t_1()
            .border_color(p.border_subtle)
            .px(px(16.0))
            .py(px(8.0))
            .flex()
            .items_start()
            .gap(px(10.0))
            .flex_shrink_0()
            .child(
                div()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(tokens::RADIUS_CHIP)
                    .bg(p.info_soft)
                    .border_1()
                    .border_color(p.info_border)
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.info)
                    .flex_shrink_0()
                    .child(self.hover.title.clone()),
            )
            // Deliberately NO `.truncate()` so every hover explanation reads cleanly without clipping!
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .child(self.hover.body.clone()),
            )
            .into_any_element()
    }
}

impl Render for StillGuardShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette();
        let in_search = !self.global_search.trim().is_empty();

        let body_content = if in_search {
            search::render_search_results(self, &palette, cx)
        } else {
            match self.active_tab {
                TabId::Protection => pages::protection::render_protection_page(self, &palette, cx),
                TabId::Exemptions => pages::exemptions::render_exemptions_page(self, &palette, cx),
                TabId::AppsMedia => pages::apps_media::render_apps_media_page(self, &palette, cx),
                TabId::SystemLive => {
                    pages::system_live::render_system_live_page(self, &palette, cx)
                }
            }
        };

        let titlebar = render_titlebar(
            window,
            &palette,
            self.rail_expanded,
            &self.global_search,
            self.active_input == ActiveInput::GlobalSearch,
            self.input_cursor,
            self.input_selected_all,
            |_win, cx| {
                Self::with_shell(cx, |this, cx| {
                    this.rail_expanded = !this.rail_expanded;
                    cx.notify();
                });
            },
            |win, cx| {
                Self::with_shell(cx, |this, cx| {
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

        let modal_overlay = self.active_modal.map(|kind| match kind {
            ModalKind::ResetDefaults => render_confirm_modal(
                "Reset to Recommended OLED Defaults?",
                "This restores StillGuard's OLED-safe defaults: 5-minute idle timeout, Taskbar Auto-Hide ON, Discord in Never Block, and music apps minimizing automatically. You can reverse this anytime with Ctrl+Z.",
                "Reset Defaults",
                &palette,
                |_win, cx| {
                    Self::with_shell(cx, |this, cx| {
                        this.active_modal = None;
                        cx.notify();
                    });
                },
                |win, cx| {
                    Self::with_shell(cx, |this, cx| {
                        this.active_modal = None;
                        this.perform_reset_defaults(win, cx);
                    });
                },
                Self::on_component_hover,
            ),
            ModalKind::Uninstall => render_confirm_modal(
                "Cleanly Uninstall StillGuard?",
                "Stops the background tray daemon, removes the StillGuard_AutoStart logon task, removes Start Menu shortcuts & Installed Apps entry, deletes LocalAppData files, and restores your original Windows Taskbar Auto-Hide setting from backup_state.json.",
                "Uninstall StillGuard",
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
                        this.run_uninstall_off_thread(cx);
                    });
                },
                Self::on_component_hover,
            ),
        });

        div()
            .id("stillguard-root")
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
                    .child(self.render_mini_rail(&palette, cx))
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
                            // Floating Cider Telemetry Dock rendered as sibling outside scroll!
                            .child(self.render_floating_dock(&palette, cx))
                            .child(self.render_inspector_dock(&palette)),
                    ),
            )
            .when_some(modal_overlay, |d, modal| d.child(modal))
    }
}

fn collect_telemetry_snapshot(app_dir: PathBuf, cfg: AppConfig) -> TelemetrySnapshot {
    let idle_secs = platform::get_input_idle_seconds();
    let os_idle_secs = platform::get_os_last_input_seconds();
    let filtered_phantom_count = platform::get_filtered_phantom_input_count();
    let report = evaluate_activity_with_config(&cfg);
    let taskbar_auto_hide = platform::get_taskbar_auto_hide();
    let is_installed = installer::is_installed();
    let daemon_state = ipc::read_runtime_state(&app_dir);
    let daemon_connected = daemon_state
        .as_ref()
        .map(|s| ipc::is_daemon_state_fresh_for(s, cfg.poll_interval_seconds as u64))
        .unwrap_or(false);
    let running_apps = scan_running_apps_from_report(&report);

    TelemetrySnapshot {
        idle_secs,
        os_idle_secs,
        filtered_phantom_count,
        report,
        taskbar_auto_hide,
        is_installed,
        daemon_state,
        daemon_connected,
        running_apps,
    }
}

fn scan_running_apps_from_report(report: &ActivityReport) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for w in &report.visible_windows {
        if w.process_name.trim().is_empty() {
            continue;
        }
        let key = w.process_name.clone();
        if !map.keys().any(|k: &String| k.eq_ignore_ascii_case(&key)) {
            let short = if w.title.chars().count() > 38 {
                let s: String = w.title.chars().take(38).collect();
                format!("{s}...")
            } else {
                w.title.clone()
            };
            map.insert(key, short);
        }
    }
    for a in platform::get_active_audio_sessions() {
        if !a.is_system_sounds
            && !a.process_name.trim().is_empty()
            && !map
                .keys()
                .any(|k: &String| k.eq_ignore_ascii_case(&a.process_name))
        {
            map.insert(a.process_name, "Playing Audio".to_string());
        }
    }
    map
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
    s[..pos].char_indices().next_back().map(|(i, _)| i).unwrap_or(0)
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
        let mut cursor = 11; // right after "world"
        delete_word_before_cursor(&mut buf, &mut cursor);
        assert_eq!(buf, "hello  test");
        assert_eq!(cursor, 6);
    }
}
