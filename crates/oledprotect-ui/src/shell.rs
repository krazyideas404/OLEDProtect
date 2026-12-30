// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect v0.5.2 Settings Shell — Pure #000000 OLED Black, 6-tab collapsible sidebar
// (Protection, Exemptions, Apps & Rules, Filters, Presets, Live Activity), 30Hz smooth Android
// Live Activities Guarding pill, off-thread coalescing ConfigWriter, lock-free Seqlock SHM
// telemetry, slide-over Add App drawer, zero-jump Rule Picker, Tag Editor, Save Preset modal,
// Settings menu (with settings-only Reset), 20-step Ctrl+Z Undo, and zero bottom Inspector Dock.

use crate::components::glass_card::{disclosure_chevron, glass_section};
use crate::components::modal::render_confirm_modal;
use crate::components::slider::{SliderTrackBounds, new_slider_track_bounds, render_glass_slider};
use crate::components::titlebar::render_titlebar;
use crate::components::toggle::render_toggle_switch;
use crate::components::tooltip::{build_tooltip, build_tooltip_owned};
use crate::icons::{self, IconKind};
use crate::pages;
use crate::pages::apps_rules::rule_colors;
use crate::search;
use crate::state::{
    ActiveInput, AppRuleKind, AppScope, FilterField, ModalKind, TabId, TelemetrySnapshot, UndoEntry,
};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{
    AnyElement, App, ClipboardItem, Context, FocusHandle, FontWeight, Global, Hsla, KeyDownEvent,
    Rgba, SharedString, WeakEntity, Window, div, linear_color_stop, linear_gradient, prelude::*,
    px, relative,
};
use oledprotect_core::config::{
    AppConfig, ConfigWriter, SavedWindowBounds, UpdateChannel, clean_process_name,
};
use oledprotect_core::engine::{
    ActivityReport, evaluate_activity_from_daemon, evaluate_activity_with_config,
    evaluate_activity_without_audio, minimize_all_apps_with_config,
};
use oledprotect_core::installer;
use oledprotect_core::ipc::{
    self, WM_OP_MINIMIZE_NOW, WM_OP_PAUSE_HOURS, WM_OP_QUIT, WM_OP_RESUME, WM_OP_SYNC_STATE,
};
use oledprotect_core::platform;
use oledprotect_core::profile::{APP_VERSION, RuntimeProfile};
use oledprotect_core::updater::{self, UpdateCheckOutcome, UpdateError, VerifiedRelease};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

const MAX_UNDO_STEPS: usize = 20;
const PAUSE_GUARD_TIMEOUT: Duration = Duration::from_secs(3);
const LIVE_INTERPOLATION_INTERVAL: Duration = Duration::from_millis(33);
const LIVE_PULSE_CYCLE_SECS: f32 = 2.0;

const LOG_SIZE_KB: [u32; 5] = [128, 256, 512, 1024, 2048];
const LOG_SIZE_LABELS: [&str; 5] = ["128 KB", "256 KB", "512 KB", "1 MB", "2 MB"];
const DEFAULT_SUGGESTED_TAGS: [&str; 5] = ["Chat", "Music", "Streaming", "Work", "Utilities"];

static TELEMETRY_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct ShellHandle(WeakEntity<OLEDProtectShell>);
impl Global for ShellHandle {}

#[derive(Debug, Clone, Copy)]
pub struct GuardProgress {
    pub in_buffer: bool,
    pub buffer_mins: u32,
    pub elapsed_secs: u32,
    pub target_secs: u32,
    pub ratio: f32,
}

struct StartupInitBatch {
    is_installed: bool,
    taskbar_auto_hide: bool,
    startup_enabled: bool,
    debug_log_exists: bool,
    debug_log_bytes: u64,
    data_dir_exists: bool,
}

/// Smoothly interpolates idle countdown between coarse daemon SHM pings (default 5 s) without
/// snapping backwards on repeated stale SHM reads, while snapping immediately on genuine user
/// input resets and freezing cleanly across Pause/Exempt transitions.
#[derive(Debug, Clone)]
pub(crate) struct IdleClock {
    anchor_secs: f64,
    anchor_at: Instant,
    initialized: bool,
    last_daemon_updated_ms: u64,
    frozen: bool,
}

impl IdleClock {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            anchor_secs: 0.0,
            anchor_at: now,
            initialized: false,
            last_daemon_updated_ms: 0,
            frozen: false,
        }
    }

    pub(crate) fn current_secs(&self, max_secs: f64, now: Instant) -> f64 {
        if self.frozen {
            return self.anchor_secs.clamp(0.0, max_secs);
        }
        let elapsed = now.saturating_duration_since(self.anchor_at).as_secs_f64();
        (self.anchor_secs + elapsed).clamp(0.0, max_secs)
    }

    pub(crate) fn set_frozen(&mut self, frozen: bool, max_secs: f64, now: Instant) {
        if self.frozen == frozen {
            return;
        }
        if frozen {
            self.anchor_secs = self.current_secs(max_secs, now);
            self.anchor_at = now;
            self.frozen = true;
        } else {
            self.anchor_at = now;
            self.frozen = false;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync_daemon(
        &mut self,
        idle_secs: f64,
        updated_unix_ms: u64,
        now_unix_ms: u64,
        poll_interval_secs: u32,
        frozen: bool,
        max_secs: f64,
        now: Instant,
    ) {
        self.set_frozen(frozen, max_secs, now);

        // Skip repeated UI reads of the exact same daemon snapshot so the timer never snaps back
        // to the stale 5-second sample every 1 second.
        if self.initialized
            && updated_unix_ms != 0
            && updated_unix_ms == self.last_daemon_updated_ms
        {
            return;
        }

        let max_age = f64::from(poll_interval_secs.max(1)) + 2.0;
        let age = if !frozen && updated_unix_ms != 0 && now_unix_ms >= updated_unix_ms {
            ((now_unix_ms - updated_unix_ms) as f64 / 1000.0).clamp(0.0, max_age)
        } else {
            0.0
        };
        let measured = (idle_secs + age).clamp(0.0, max_secs);

        self.reconcile(measured, max_secs, now);
        self.last_daemon_updated_ms = updated_unix_ms;
    }

    pub(crate) fn sync_local(&mut self, idle_secs: f64, frozen: bool, max_secs: f64, now: Instant) {
        self.set_frozen(frozen, max_secs, now);
        self.last_daemon_updated_ms = 0;
        let measured = idle_secs.clamp(0.0, max_secs);
        self.reconcile(measured, max_secs, now);
    }

    fn reconcile(&mut self, measured: f64, max_secs: f64, now: Instant) {
        let current = self.current_secs(max_secs, now);
        if !self.initialized || self.frozen {
            self.anchor_secs = measured;
            self.anchor_at = now;
            self.initialized = true;
            return;
        }

        // Genuine user input reset (idle dropped noticeably) or large jump (> 2 s): snap cleanly.
        if measured + 0.65 < current || (measured - current).abs() > 2.0 {
            self.anchor_secs = measured;
            self.anchor_at = now;
        } else if measured > current {
            // Gently absorb small forward clock skew without any visible stutter.
            let blended = (current + (measured - current) * 0.35).clamp(0.0, max_secs);
            self.anchor_secs = blended;
            self.anchor_at = now;
        }
        // If `measured` is slightly behind `current` (<= 0.65 s jitter), stay monotonic forward
        // so neither the progress bar nor `MM:SS` ever ticks backwards.
    }
}

fn filter_idx(field: FilterField) -> usize {
    match field {
        FilterField::MusicTabs => 0,
        FilterField::Browsers => 1,
        FilterField::ScreenShare => 2,
        FilterField::IgnoredMics => 3,
        FilterField::VideoPlayers => 4,
    }
}

/// Toggles a filter disclosure row and collapses any dependent child when its parent collapses.
pub(crate) fn toggle_filter_expand_state(state: &mut [bool; 5], field: FilterField) {
    let idx = filter_idx(field);
    let next = !state[idx];
    state[idx] = next;
    if field == FilterField::MusicTabs && !next {
        state[filter_idx(FilterField::Browsers)] = false;
    }
}

/// Expands a target filter row (and its parent if it is a dependent child) for search navigation.
pub(crate) fn expand_filter_state_for_nav(state: &mut [bool; 5], field: FilterField) {
    if field == FilterField::Browsers {
        state[filter_idx(FilterField::MusicTabs)] = true;
    }
    state[filter_idx(field)] = true;
}

#[derive(Debug, Clone)]
pub enum UpdateUiState {
    Idle,
    Checking,
    UpToDate,
    Available(Box<VerifiedRelease>),
    Downloading {
        release: Box<VerifiedRelease>,
        downloaded: u64,
        total: u64,
    },
    Verifying(Box<VerifiedRelease>),
    Restarting(Box<VerifiedRelease>),
    SecurityBlocked(String),
    Error(String),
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

    // Apps & Rules state
    pub app_scope: AppScope,
    pub app_rule_filter: Option<AppRuleKind>,
    pub app_tag_filter: Option<String>,
    pub rule_menu_app: Option<String>,
    pub tag_editor_app: Option<String>,
    pub drawer_rule: AppRuleKind,
    pub drawer_tag: Option<String>,
    pub add_app_picker_open: bool,
    pub browse_busy: bool,
    pub settings_menu_open: bool,

    // Text inputs
    pub active_input: ActiveInput,
    pub input_cursor: usize,
    pub input_selected_all: bool,
    pub global_search: String,
    pub rule_filter: String,
    pub drawer_manual_input: String,
    pub filter_inputs: [String; 5],
    pub new_tag_input: String,
    pub preset_name_input: String,

    // Expandable drawers
    pub expand_timing: bool,
    pub expand_adv_signals: bool,
    pub expanded_filters: [bool; 5],

    // Sliders
    pub idle_slider_bounds: SliderTrackBounds,
    pub buffer_slider_bounds: SliderTrackBounds,
    pub idle_tb_slider_bounds: SliderTrackBounds,
    pub poll_slider_bounds: SliderTrackBounds,
    pub cooldown_slider_bounds: SliderTrackBounds,
    slider_drag_snapshot: Option<AppConfig>,

    // Live telemetry + 30 Hz smooth interpolation & Live Activities pulse clock
    pub telemetry: TelemetrySnapshot,
    pub local_paused: bool,
    pending_pause_guard: Option<(u64, Instant)>,
    idle_clock: IdleClock,
    anim_started_at: Instant,

    // Verified in-app updater state
    pub update_state: UpdateUiState,
    update_check_gen: u64,
    update_cancel: Option<Arc<AtomicBool>>,

    // Undo & toasts
    pub undo_stack: Vec<UndoEntry>,
    pub undo_toast_label: Option<String>,
    pub undo_toast_gen: u64,
    pub status_toast: Option<String>,
    pub status_toast_gen: u64,

    pub active_modal: Option<ModalKind>,

    // Window bounds tracking (zero idle disk writes; persisted on close only when moved/resized)
    initial_observed_bounds: Option<SavedWindowBounds>,
    last_observed_bounds: Option<SavedWindowBounds>,
    last_normal_bounds: Option<SavedWindowBounds>,
    bounds_persisted_on_close: bool,
}

impl Drop for OLEDProtectShell {
    fn drop(&mut self) {
        if !self.bounds_persisted_on_close {
            self.persist_window_bounds_if_changed(false);
        }
        self.config_writer
            .flush_and_shutdown(Duration::from_millis(500));
    }
}

impl OLEDProtectShell {
    pub fn new(profile: RuntimeProfile, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new_with_options(profile, false, false, window, cx)
    }

    pub fn new_with_options(
        profile: RuntimeProfile,
        open_updates_drawer: bool,
        show_updated_toast: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.set_global(ShellHandle(cx.entity().downgrade()));

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        // Read-only config load (returns defaults in RAM if file does not exist; zero disk writes).
        let config = AppConfig::load_from_file(&profile.config_path).unwrap_or_default();
        let config_writer = ConfigWriter::spawn();

        // Off-thread startup init batch (zero sync OS/registry/Task Scheduler queries in `new()`).
        let init_profile = profile.clone();
        cx.spawn(async move |this, cx| {
            let batch = cx
                .background_executor()
                .spawn(async move {
                    // Wake a quietly sleeping daemon once so SHM reflects current state on open.
                    let _ = ipc::send_daemon_command(&init_profile, WM_OP_SYNC_STATE, 0);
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

        // Apply saved window bounds (clamped to nearest connected display) and Always on Top live.
        let win_title = profile.window_title();
        let saved_bounds = if config.remember_window_bounds {
            config.window_bounds
        } else {
            None
        };
        let initial_topmost = config.always_on_top;
        let bounds_applied_now = saved_bounds.is_none_or(|b| {
            platform::restore_current_process_window_bounds(
                win_title,
                b,
                tokens::WIN_MIN_W as u32,
                tokens::WIN_MIN_H as u32,
            )
        });
        let topmost_applied_now =
            !initial_topmost || platform::set_current_process_window_topmost(win_title, true);

        cx.spawn(async move |this, cx| {
            if !bounds_applied_now || !topmost_applied_now {
                cx.background_executor()
                    .timer(Duration::from_millis(35))
                    .await;
                if let Some(b) = saved_bounds
                    && !bounds_applied_now
                {
                    let _ = platform::restore_current_process_window_bounds(
                        win_title,
                        b,
                        tokens::WIN_MIN_W as u32,
                        tokens::WIN_MIN_H as u32,
                    );
                }
                if initial_topmost && !topmost_applied_now {
                    let _ = platform::set_current_process_window_topmost(win_title, true);
                }
            }
            cx.background_executor()
                .timer(Duration::from_millis(60))
                .await;
            let baseline = platform::get_current_process_window_bounds(win_title);
            let _ = this.update(cx, |view, _cx| {
                view.initial_observed_bounds = baseline;
                view.record_observed_bounds(baseline);
            });
        })
        .detach();

        // Off-thread single-flight telemetry poll: lightweight SHM-only check every 3s during
        // quiet Standby buffer (zero window/registry/process/WASAPI scans), and 1s while viewing
        // Live Activity, Add App picker, or an active Guarding countdown.
        cx.spawn(async move |this, cx| {
            let mut first = true;
            let mut next_delay = Duration::from_secs(1);
            loop {
                if !first {
                    cx.background_executor().timer(next_delay).await;
                }
                first = false;

                let inputs = this.update(cx, |view, cx| {
                    if let Some(err) = view.config_writer.take_last_error() {
                        view.show_status_toast(format!("Save error: {err}"), cx);
                    }
                    let detailed =
                        view.active_tab == TabId::LiveActivity || view.add_app_picker_open;
                    let allow_local_audio = view.active_tab == TabId::LiveActivity;
                    let quiet_standby =
                        !detailed && !view.local_paused && view.guard_progress().in_buffer;
                    (
                        view.profile.clone(),
                        view.config.clone(),
                        detailed,
                        allow_local_audio,
                        quiet_standby,
                        view.telemetry.is_installed,
                    )
                });
                let Ok((
                    prof,
                    cfg_snapshot,
                    detailed_scan,
                    allow_local_audio,
                    quiet_standby,
                    prev_installed,
                )) = inputs
                else {
                    break;
                };
                next_delay = if quiet_standby {
                    Duration::from_secs(3)
                } else {
                    Duration::from_secs(1)
                };

                if TELEMETRY_IN_FLIGHT
                    .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                    .is_err()
                {
                    continue;
                }

                let (snap, observed_bounds) = cx
                    .background_executor()
                    .spawn(async move {
                        struct ResetGuard;
                        impl Drop for ResetGuard {
                            fn drop(&mut self) {
                                TELEMETRY_IN_FLIGHT.store(false, Ordering::Release);
                            }
                        }
                        let _reset = ResetGuard;
                        let bounds = if cfg_snapshot.remember_window_bounds {
                            platform::get_current_process_window_bounds(prof.window_title())
                        } else {
                            None
                        };
                        (
                            collect_telemetry_snapshot(
                                &prof,
                                &cfg_snapshot,
                                detailed_scan,
                                allow_local_audio,
                                prev_installed,
                            ),
                            bounds,
                        )
                    })
                    .await;

                let keep_going = this.update(cx, |view, cx| {
                    view.record_observed_bounds(observed_bounds);
                    view.apply_telemetry_snapshot(snap);
                    cx.notify();
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        // 30 Hz (33 ms) smooth UI interpolation & Live Activities pulse loop (0 repaints while
        // Paused, Exempt, Idle Protected, or in quiet Standby buffer).
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(LIVE_INTERPOLATION_INTERVAL)
                    .await;
                let keep_going = this.update(cx, |view, cx| {
                    if !view.local_paused
                        && !view.telemetry.report.exempt
                        && !view.is_idle_protected()
                        && !view.guard_progress().in_buffer
                    {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        let now = Instant::now();
        let initial_normal = config.window_bounds.filter(|b| !b.maximized);

        let mut shell = Self {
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
            app_scope: AppScope::MyRules,
            app_rule_filter: None,
            app_tag_filter: None,
            rule_menu_app: None,
            tag_editor_app: None,
            drawer_rule: AppRuleKind::IgnoreAudio,
            drawer_tag: None,
            add_app_picker_open: false,
            browse_busy: false,
            settings_menu_open: open_updates_drawer,
            active_input: ActiveInput::None,
            input_cursor: 0,
            input_selected_all: false,
            global_search: String::new(),
            rule_filter: String::new(),
            drawer_manual_input: String::new(),
            filter_inputs: Default::default(),
            new_tag_input: String::new(),
            preset_name_input: String::new(),
            expand_timing: false,
            expand_adv_signals: false,
            expanded_filters: [false; 5],
            idle_slider_bounds: new_slider_track_bounds(),
            buffer_slider_bounds: new_slider_track_bounds(),
            idle_tb_slider_bounds: new_slider_track_bounds(),
            poll_slider_bounds: new_slider_track_bounds(),
            cooldown_slider_bounds: new_slider_track_bounds(),
            slider_drag_snapshot: None,
            telemetry: TelemetrySnapshot::default(),
            local_paused: false,
            pending_pause_guard: None,
            idle_clock: IdleClock::new(now),
            anim_started_at: now,
            update_state: UpdateUiState::Idle,
            update_check_gen: 0,
            update_cancel: None,
            undo_stack: Vec::new(),
            undo_toast_label: None,
            undo_toast_gen: 0,
            status_toast: None,
            status_toast_gen: 0,
            active_modal: None,
            initial_observed_bounds: None,
            last_observed_bounds: None,
            last_normal_bounds: initial_normal,
            bounds_persisted_on_close: false,
        };

        if show_updated_toast {
            shell.show_status_toast(format!("Updated to OLEDProtect v{APP_VERSION}"), cx);
        }
        if open_updates_drawer
            || (shell.config.auto_check_updates && updater::has_pinned_release_key())
        {
            shell.check_for_updates_now(open_updates_drawer, cx);
        }

        shell
    }

    fn record_observed_bounds(&mut self, bounds: Option<SavedWindowBounds>) {
        if let Some(b) = bounds {
            self.last_observed_bounds = Some(b);
            if !b.maximized {
                self.last_normal_bounds = Some(b);
            }
        }
    }

    pub fn apply_always_on_top_live(&self, topmost: bool) {
        let _ = platform::set_current_process_window_topmost(self.profile.window_title(), topmost);
    }

    pub fn toggle_always_on_top(&mut self, cx: &mut Context<Self>) {
        let next = !self.config.always_on_top;
        self.apply_always_on_top_live(next);
        self.commit_config_change(
            if next {
                "Always on top ON"
            } else {
                "Always on top OFF"
            },
            move |cfg| cfg.always_on_top = next,
            cx,
        );
    }

    fn persist_window_bounds_if_changed(&mut self, flush: bool) {
        self.bounds_persisted_on_close = true;
        if !self.config.remember_window_bounds {
            if flush {
                self.config_writer
                    .flush_and_shutdown(Duration::from_millis(500));
            }
            return;
        }

        let live = platform::get_current_process_window_bounds(self.profile.window_title())
            .or(self.last_observed_bounds);
        if let Some(mut candidate) = live {
            if candidate.maximized
                && let Some(normal) = self.last_normal_bounds.or(self.config.window_bounds)
            {
                candidate.x = normal.x;
                candidate.y = normal.y;
                candidate.width = normal.width;
                candidate.height = normal.height;
            }

            let reference = self.config.window_bounds.or(self.initial_observed_bounds);
            let changed = match reference {
                Some(prev) => bounds_differ_meaningfully(prev, candidate),
                None => false,
            };

            if changed {
                self.config.window_bounds = Some(candidate);
                // Persist quietly without pinging the tray daemon (daemon does not use UI bounds).
                self.config_writer.enqueue(
                    self.config.clone(),
                    self.profile.config_path.clone(),
                    None,
                );
            }
        }

        if flush {
            self.config_writer
                .flush_and_shutdown(Duration::from_millis(500));
        }
    }

    pub fn hide_window_to_tray(&mut self, window: &mut Window, _cx: &mut Context<Self>) {
        self.persist_window_bounds_if_changed(true);
        window.remove_window();
    }

    pub fn handle_minimize_button(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.minimize_to_tray {
            self.hide_window_to_tray(window, cx);
        } else {
            window.minimize_window();
        }
    }

    pub fn handle_close_button(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.close_to_quit {
            self.quit_application_completely(window, cx);
        } else {
            self.hide_window_to_tray(window, cx);
        }
    }

    pub fn quit_application_completely(&mut self, window: &mut Window, _cx: &mut Context<Self>) {
        self.persist_window_bounds_if_changed(true);
        let _ = ipc::send_daemon_command(&self.profile, WM_OP_QUIT, 0);
        window.remove_window();
    }

    pub fn has_available_update(&self) -> bool {
        matches!(
            self.update_state,
            UpdateUiState::Available(_)
                | UpdateUiState::Downloading { .. }
                | UpdateUiState::Verifying(_)
                | UpdateUiState::Restarting(_)
        )
    }

    pub fn set_update_channel(&mut self, channel: UpdateChannel, cx: &mut Context<Self>) {
        if self.config.update_channel == channel {
            return;
        }
        if let Some(cancel) = self.update_cancel.take() {
            cancel.store(true, Ordering::Release);
        }
        self.commit_config_change(
            format!("Update channel -> {}", channel.label()),
            move |cfg| cfg.update_channel = channel,
            cx,
        );
        self.check_for_updates_now(true, cx);
    }

    pub fn check_for_updates_now(&mut self, user_initiated: bool, cx: &mut Context<Self>) {
        if matches!(
            self.update_state,
            UpdateUiState::Downloading { .. }
                | UpdateUiState::Verifying(_)
                | UpdateUiState::Restarting(_)
        ) {
            return;
        }
        self.update_check_gen = self.update_check_gen.wrapping_add(1);
        let check_gen = self.update_check_gen;
        let channel = self.config.update_channel;
        let mode = self.profile.mode;

        if user_initiated || matches!(self.update_state, UpdateUiState::Idle) {
            self.update_state = UpdateUiState::Checking;
            cx.notify();
        }

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { updater::check_for_updates(channel, mode) })
                .await;

            let _ = this.update(cx, |view, cx| {
                if view.update_check_gen != check_gen {
                    return;
                }
                match result {
                    Ok(UpdateCheckOutcome::UpToDate) => {
                        view.update_state = UpdateUiState::UpToDate;
                    }
                    Ok(UpdateCheckOutcome::UpdateAvailable(rel)) => {
                        view.update_state = UpdateUiState::Available(rel);
                    }
                    Err(UpdateError::VerificationBlocked(msg)) => {
                        if user_initiated || updater::has_pinned_release_key() {
                            view.update_state = UpdateUiState::SecurityBlocked(msg);
                        } else {
                            view.update_state = UpdateUiState::Idle;
                        }
                    }
                    Err(UpdateError::Network(msg)) => {
                        if user_initiated {
                            view.update_state = UpdateUiState::Error(msg);
                        } else {
                            view.update_state = UpdateUiState::Idle;
                        }
                    }
                    Err(UpdateError::Cancelled) => {
                        view.update_state = UpdateUiState::Idle;
                    }
                    Err(UpdateError::Io(msg)) => {
                        view.update_state = UpdateUiState::Error(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn cancel_update_download(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = self.update_cancel.take() {
            cancel.store(true, Ordering::Release);
        }
        if let UpdateUiState::Downloading { release, .. } = self.update_state.clone() {
            self.update_state = UpdateUiState::Available(release);
            cx.notify();
        }
    }

    pub fn start_one_click_update(&mut self, cx: &mut Context<Self>) {
        let release = match self.update_state.clone() {
            UpdateUiState::Available(rel) => rel,
            _ => return,
        };

        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new((AtomicU64::new(0), AtomicU64::new(release.asset.size)));
        self.update_cancel = Some(Arc::clone(&cancel));
        self.update_state = UpdateUiState::Downloading {
            release: release.clone(),
            downloaded: 0,
            total: release.asset.size,
        };
        cx.notify();

        // Smooth 20 Hz UI progress poller while download streams off-thread.
        let poll_progress = Arc::clone(&progress);
        let poll_done = Arc::new(AtomicBool::new(false));
        let poll_done_worker = Arc::clone(&poll_done);
        cx.spawn(async move |this, cx| {
            while !poll_done.load(Ordering::Acquire) {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let dl = poll_progress.0.load(Ordering::Relaxed);
                let tot = poll_progress.1.load(Ordering::Relaxed);
                let keep = this.update(cx, |view, cx| {
                    if let UpdateUiState::Downloading {
                        ref mut downloaded,
                        ref mut total,
                        ref release,
                    } = view.update_state
                    {
                        *downloaded = dl;
                        *total = tot;
                        if dl >= tot && tot > 0 {
                            view.update_state = UpdateUiState::Verifying(release.clone());
                        }
                        cx.notify();
                    }
                });
                if keep.is_err() {
                    break;
                }
            }
        })
        .detach();

        let prof = self.profile.clone();
        let rel_worker = release.clone();
        let prog_worker = Arc::clone(&progress);
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let res = updater::download_verify_and_launch_update(
                        &prof,
                        &rel_worker,
                        true,
                        &cancel,
                        |p| {
                            prog_worker.0.store(p.downloaded_bytes, Ordering::Relaxed);
                            prog_worker.1.store(p.total_bytes, Ordering::Relaxed);
                        },
                    );
                    poll_done_worker.store(true, Ordering::Release);
                    res
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.update_cancel = None;
                match outcome {
                    Ok(()) => {
                        view.update_state = UpdateUiState::Restarting(release.clone());
                        cx.notify();
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(250))
                                .await;
                            let _ = this.update(cx, |_view, cx| {
                                cx.quit();
                            });
                        })
                        .detach();
                    }
                    Err(UpdateError::Cancelled) => {
                        view.update_state = UpdateUiState::Available(release);
                        cx.notify();
                    }
                    Err(UpdateError::VerificationBlocked(msg)) => {
                        view.update_state = UpdateUiState::SecurityBlocked(msg);
                        cx.notify();
                    }
                    Err(UpdateError::Network(msg)) | Err(UpdateError::Io(msg)) => {
                        view.update_state = UpdateUiState::Error(msg);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn with_shell(
        cx: &mut App,
        f: impl FnOnce(&mut OLEDProtectShell, &mut Context<OLEDProtectShell>),
    ) {
        if let Some(shell) = cx.try_global::<ShellHandle>().and_then(|h| h.0.upgrade()) {
            shell.update(cx, f);
        }
    }

    /// Hover callback for shared UI components. Pointer-anchored 10-second tooltips handle all
    /// hover explanations directly without triggering root view re-renders.
    pub fn on_component_hover(
        _title: &'static str,
        _body: &'static str,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    pub fn set_hover(
        &mut self,
        _title: impl Into<SharedString>,
        _body: impl Into<SharedString>,
        _cx: &mut Context<Self>,
    ) {
    }

    pub fn palette(&self) -> ThemePalette {
        ThemePalette::oled()
    }

    pub fn raw_idle_secs(&self) -> f64 {
        if self.telemetry.daemon_connected
            && let Some(ref st) = self.telemetry.daemon_state
        {
            return st.idle_secs;
        }
        self.telemetry.idle_secs
    }

    /// Total idle seconds across the quiet activity buffer plus the guarding countdown.
    fn total_idle_window_secs(&self) -> f64 {
        f64::from(
            self.config
                .activity_buffer_seconds
                .saturating_add(self.config.idle_timeout_seconds.max(10)),
        )
    }

    /// Smoothly interpolated idle seconds (30 Hz) between 5-second daemon pings so the Guarding
    /// progress bar and `MM:SS` readout glide seamlessly and snap cleanly on genuine user input.
    pub fn smooth_idle_secs(&self) -> f64 {
        let max_secs = self.total_idle_window_secs();
        self.idle_clock.current_secs(max_secs, Instant::now())
    }

    /// Returns `true` when the daemon is currently in idle-protected Guarding state.
    pub fn is_idle_protected(&self) -> bool {
        self.telemetry
            .daemon_state
            .as_ref()
            .is_some_and(|st| st.status_text.starts_with("Protected"))
    }

    /// Splits the smooth idle clock into either the quiet Activity Buffer phase or the active
    /// Guarding countdown phase (`00:00 / timeout`).
    pub fn guard_progress(&self) -> GuardProgress {
        let idle = self.smooth_idle_secs();
        let buffer_u = self.config.activity_buffer_seconds;
        let buffer_mins = (buffer_u / 60).max(u32::from(buffer_u > 0));
        let timeout_u = self.config.idle_timeout_seconds.max(10);
        if buffer_u > 0 && idle < f64::from(buffer_u) {
            GuardProgress {
                in_buffer: true,
                buffer_mins,
                elapsed_secs: idle.floor() as u32,
                target_secs: buffer_u,
                ratio: (idle / f64::from(buffer_u)).clamp(0.0, 1.0) as f32,
            }
        } else {
            let countdown = (idle - f64::from(buffer_u)).clamp(0.0, f64::from(timeout_u));
            GuardProgress {
                in_buffer: false,
                buffer_mins,
                elapsed_secs: countdown.floor() as u32,
                target_secs: timeout_u,
                ratio: (countdown / f64::from(timeout_u)).clamp(0.0, 1.0) as f32,
            }
        }
    }

    /// Normalized `[0.0, 1.0)` phase for the 2-second Android Live Activities cobalt pulse ring.
    pub fn live_pulse_phase(&self) -> f32 {
        (self.anim_started_at.elapsed().as_secs_f32() % LIVE_PULSE_CYCLE_SECS)
            / LIVE_PULSE_CYCLE_SECS
    }

    /// Human-readable remaining pause duration (e.g. `59m left`) for Live Activities indicators.
    pub fn pause_remaining_label(&self) -> String {
        if let Some(ref st) = self.telemetry.daemon_state
            && let Some(until) = st.paused_until_unix_secs
        {
            let now = ipc::now_unix_secs();
            let rem_secs = until.saturating_sub(now);
            let mins = rem_secs.div_ceil(60).max(1);
            return format!("{mins}m left");
        }
        "1h pause".to_string()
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

        let now = Instant::now();
        let max_secs = self.total_idle_window_secs();
        let frozen = self.local_paused || self.telemetry.report.exempt || self.is_idle_protected();

        if self.telemetry.daemon_connected
            && let Some(ref st) = self.telemetry.daemon_state
            && ipc::is_daemon_state_fresh_for(st, u64::from(self.config.poll_interval_seconds))
        {
            self.idle_clock.sync_daemon(
                st.idle_secs,
                st.updated_unix_ms,
                ipc::now_unix_ms(),
                self.config.poll_interval_seconds,
                frozen,
                max_secs,
                now,
            );
        } else {
            self.idle_clock
                .sync_local(self.telemetry.idle_secs, frozen, max_secs, now);
        }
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
        let max_secs = self.total_idle_window_secs();
        self.idle_clock.set_frozen(
            next_paused || self.telemetry.report.exempt,
            max_secs,
            Instant::now(),
        );

        let status_msg = if next_paused {
            "Protection paused for 1 hour"
        } else {
            "OLED protection resumed"
        };
        self.show_status_toast(status_msg, cx);
        cx.notify();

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
        self.show_status_toast("Minimizing open windows…", cx);
        cx.notify();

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
                    None => "Minimized idle windows.".to_string(),
                    Some(n) if n > 0 => format!("Minimized {n} open window(s)."),
                    Some(_) => "Desktop is already clear.".to_string(),
                };
                view.show_status_toast(msg, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn run_uninstall_flow(&mut self, cx: &mut Context<Self>) {
        if self.uninstall_busy || !self.profile.allow_os_integration() {
            return;
        }
        self.uninstall_busy = true;
        self.show_status_toast("Launching OLEDProtect Uninstall…", cx);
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
                        view.show_status_toast("OLEDProtect uninstalled cleanly.", cx);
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

    /// Resets ONLY application settings (timers, exemption toggles, audio sensitivity, tray icon,
    /// debug mode, taskbar auto-hide). Preserves all user rules, tags, filters, and presets, and
    /// never resurrects a deleted Default preset.
    pub fn perform_reset_settings(&mut self, cx: &mut Context<Self>) {
        let prev_config = self.config.clone();
        let prev_taskbar = self.taskbar_auto_hide;
        let prev_startup = self.startup_enabled;

        self.config.reset_settings_only();
        if prev_config.always_on_top != self.config.always_on_top {
            self.apply_always_on_top_live(self.config.always_on_top);
        }
        self.taskbar_auto_hide = true;
        self.telemetry.taskbar_auto_hide = true;

        let label = "Reset settings (rules & presets kept)".to_string();
        self.push_undo_entry(label.clone(), prev_config, prev_taskbar, prev_startup);
        self.enqueue_config_write();
        self.show_undo_toast(label, cx);

        cx.background_executor()
            .spawn(async {
                platform::set_taskbar_auto_hide(true);
            })
            .detach();
        cx.notify();
    }

    pub fn perform_undo(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.undo_stack.pop() else {
            self.show_status_toast("Nothing to undo", cx);
            cx.notify();
            return;
        };

        let prev_topmost = self.config.always_on_top;
        self.config = entry.prev_config;
        if prev_topmost != self.config.always_on_top {
            self.apply_always_on_top_live(self.config.always_on_top);
        }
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
        self.show_status_toast(format!("Undid: {}", entry.label), cx);
        cx.notify();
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
        let allow_local_audio = self.active_tab == TabId::LiveActivity;
        let prev_installed = self.telemetry.is_installed;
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
                    let _ = ipc::send_daemon_command(&prof, WM_OP_SYNC_STATE, 0);
                    std::thread::sleep(Duration::from_millis(25));
                    collect_telemetry_snapshot(&prof, &cfg, true, allow_local_audio, prev_installed)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.apply_telemetry_snapshot(snap);
                view.show_status_toast("Refreshed", cx);
                cx.notify();
            });
        })
        .detach();
    }

    // -------------------------------------------------------------------------
    // Apps & Rules, Category Tags, Filters, and Presets Actions
    // -------------------------------------------------------------------------

    pub fn tags_for_app(&self, app: &str) -> Vec<String> {
        let needle = clean_process_name(app);
        self.config
            .app_tags
            .iter()
            .find(|(k, _)| clean_process_name(k).eq_ignore_ascii_case(&needle))
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    }

    pub fn all_known_tags(&self) -> Vec<String> {
        let mut set: BTreeSet<String> = DEFAULT_SUGGESTED_TAGS
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        for tags in self.config.app_tags.values() {
            for t in tags {
                if !t.trim().is_empty() {
                    set.insert(t.clone());
                }
            }
        }
        set.into_iter().collect()
    }

    pub fn open_add_app_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rule_menu_app = None;
        self.add_app_picker_open = true;
        self.drawer_manual_input.clear();
        self.focus_handle.focus(window, cx);
        self.refresh_telemetry_now(cx);
        cx.notify();
    }

    pub fn close_add_app_picker(&mut self, cx: &mut Context<Self>) {
        self.add_app_picker_open = false;
        self.drawer_manual_input.clear();
        if self.active_input == ActiveInput::DrawerManual {
            self.active_input = ActiveInput::None;
            self.input_cursor = 0;
            self.input_selected_all = false;
        }
        cx.notify();
    }

    pub fn assign_app_from_drawer(&mut self, raw_exe: &str, cx: &mut Context<Self>) {
        let cleaned = clean_process_name(raw_exe);
        if cleaned.is_empty() {
            return;
        }
        let rule = self.drawer_rule;
        let opt_tag = self.drawer_tag.clone();
        let label = format!("{cleaned} -> {}", rule.label());
        self.commit_config_change(
            label,
            move |cfg| {
                rule.assign_exclusive(cfg, &cleaned);
                if let Some(tag) = opt_tag
                    && !tag.trim().is_empty()
                {
                    let key = cfg
                        .app_tags
                        .keys()
                        .find(|k| clean_process_name(k).eq_ignore_ascii_case(&cleaned))
                        .cloned()
                        .unwrap_or_else(|| cleaned.clone());
                    let entry = cfg.app_tags.entry(key).or_default();
                    if !entry.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
                        entry.push(tag);
                    }
                }
                cfg.active_preset_id = None;
            },
            cx,
        );
    }

    pub fn browse_exe_from_drawer(&mut self, cx: &mut Context<Self>) {
        if self.browse_busy {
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
                    view.assign_app_from_drawer(&path_str, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn commit_drawer_manual_entry(&mut self, cx: &mut Context<Self>) {
        let raw = self.drawer_manual_input.trim().to_string();
        if raw.is_empty() {
            return;
        }
        self.drawer_manual_input.clear();
        self.input_cursor = 0;
        self.input_selected_all = false;
        self.assign_app_from_drawer(&raw, cx);
    }

    pub fn select_app_rule(&mut self, app: &str, rule: AppRuleKind, cx: &mut Context<Self>) {
        let cleaned = clean_process_name(app);
        self.rule_menu_app = None;
        if cleaned.is_empty() {
            cx.notify();
            return;
        }
        let label = format!("{cleaned} -> {}", rule.label());
        self.commit_config_change(
            label,
            move |cfg| {
                rule.assign_exclusive(cfg, &cleaned);
                cfg.active_preset_id = None;
            },
            cx,
        );
    }

    pub fn revert_builtin_app_rule(&mut self, app: &str, cx: &mut Context<Self>) {
        self.rule_menu_app = None;
        let Some(def) = AppRuleKind::default_rule_for(app) else {
            cx.notify();
            return;
        };
        let cleaned = clean_process_name(app);
        let label = format!("Reverted {cleaned} -> {}", def.label());
        self.commit_config_change(
            label,
            move |cfg| {
                def.assign_exclusive(cfg, &cleaned);
                cfg.active_preset_id = None;
            },
            cx,
        );
    }

    pub fn remove_custom_app_rule(&mut self, app: &str, cx: &mut Context<Self>) {
        let cleaned = clean_process_name(app);
        self.rule_menu_app = None;
        if cleaned.is_empty() {
            cx.notify();
            return;
        }
        let label = format!("Removed {cleaned}");
        self.commit_config_change(
            label,
            move |cfg| {
                AppRuleKind::remove_from_all(cfg, &cleaned);
                cfg.active_preset_id = None;
            },
            cx,
        );
    }

    pub fn open_tag_editor(&mut self, app: String, window: &mut Window, cx: &mut Context<Self>) {
        self.rule_menu_app = None;
        self.tag_editor_app = Some(app);
        self.new_tag_input.clear();
        self.active_modal = Some(ModalKind::TagEditor);
        self.focus_input(ActiveInput::NewTag, window, cx);
    }

    pub fn toggle_tag_for_app(&mut self, app: &str, tag: &str, cx: &mut Context<Self>) {
        let cleaned = clean_process_name(app);
        let tag_owned = tag.trim().to_string();
        if cleaned.is_empty() || tag_owned.is_empty() {
            return;
        }
        let label = format!("Updated tags for {cleaned}");
        self.commit_config_change(
            label,
            move |cfg| {
                let key = cfg
                    .app_tags
                    .keys()
                    .find(|k| clean_process_name(k).eq_ignore_ascii_case(&cleaned))
                    .cloned()
                    .unwrap_or_else(|| cleaned.clone());
                let list = cfg.app_tags.entry(key.clone()).or_default();
                if list.iter().any(|t| t.eq_ignore_ascii_case(&tag_owned)) {
                    list.retain(|t| !t.eq_ignore_ascii_case(&tag_owned));
                } else {
                    list.push(tag_owned);
                }
                if list.is_empty() {
                    cfg.app_tags.remove(&key);
                }
            },
            cx,
        );
    }

    pub fn commit_new_tag(&mut self, cx: &mut Context<Self>) {
        let tag = self.new_tag_input.trim().to_string();
        let Some(app) = self.tag_editor_app.clone() else {
            return;
        };
        if tag.is_empty() {
            return;
        }
        self.new_tag_input.clear();
        self.input_cursor = 0;
        self.input_selected_all = false;
        self.toggle_tag_for_app(&app, &tag, cx);
    }

    pub fn is_filter_expanded(&self, field: FilterField) -> bool {
        self.expanded_filters[filter_idx(field)]
    }

    pub fn any_filter_expanded(&self) -> bool {
        self.expanded_filters.iter().any(|&v| v)
    }

    pub fn toggle_filter_expanded(&mut self, field: FilterField, cx: &mut Context<Self>) {
        toggle_filter_expand_state(&mut self.expanded_filters, field);
        if let ActiveInput::FilterAdd(active_field) = self.active_input
            && !self.is_filter_expanded(active_field)
        {
            self.active_input = ActiveInput::None;
            self.input_cursor = 0;
            self.input_selected_all = false;
        }
        cx.notify();
    }

    pub fn toggle_all_filters_expanded(&mut self, cx: &mut Context<Self>) {
        let next = !self.any_filter_expanded();
        self.expanded_filters = [next; 5];
        if !next && matches!(self.active_input, ActiveInput::FilterAdd(_)) {
            self.active_input = ActiveInput::None;
            self.input_cursor = 0;
            self.input_selected_all = false;
        }
        cx.notify();
    }

    pub fn expand_filter_for_navigation(&mut self, field: FilterField) {
        expand_filter_state_for_nav(&mut self.expanded_filters, field);
    }

    pub fn filter_input_for(&self, field: FilterField) -> &str {
        &self.filter_inputs[filter_idx(field)]
    }

    pub fn commit_filter_entry(&mut self, field: FilterField, cx: &mut Context<Self>) {
        let idx = filter_idx(field);
        let raw = self.filter_inputs[idx].trim().to_string();
        if raw.is_empty() {
            return;
        }
        let value = if field.is_process_list() {
            clean_process_name(&raw)
        } else {
            raw
        };
        if value.is_empty() {
            return;
        }
        self.filter_inputs[idx].clear();
        self.input_cursor = 0;
        self.input_selected_all = false;

        let already = field
            .list(&self.config)
            .iter()
            .any(|v| v.eq_ignore_ascii_case(&value));
        if already {
            self.show_status_toast(format!("'{value}' is already in {}", field.label()), cx);
            cx.notify();
            return;
        }
        let label = format!("Added '{value}' to {}", field.label());
        self.commit_config_change(
            label,
            move |cfg| {
                field.list_mut(cfg).push(value);
            },
            cx,
        );
    }

    pub fn remove_filter_entry(
        &mut self,
        field: FilterField,
        raw_value: String,
        cx: &mut Context<Self>,
    ) {
        let is_proc = field.is_process_list();
        let normalized = if is_proc {
            clean_process_name(&raw_value)
        } else {
            raw_value.trim().to_string()
        };
        if normalized.is_empty() {
            return;
        }
        let label = format!("Removed '{normalized}' from {}", field.label());
        self.commit_config_change(
            label,
            move |cfg| {
                field.list_mut(cfg).retain(|v| {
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

    pub fn open_save_preset_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rule_menu_app = None;
        self.preset_name_input.clear();
        self.active_modal = Some(ModalKind::SavePreset);
        self.focus_input(ActiveInput::PresetName, window, cx);
    }

    pub fn commit_save_preset(&mut self, cx: &mut Context<Self>) {
        let name = self.preset_name_input.trim().to_string();
        if name.is_empty() {
            return;
        }
        self.preset_name_input.clear();
        self.active_modal = None;
        self.active_input = ActiveInput::None;
        self.input_cursor = 0;
        self.input_selected_all = false;

        let label = format!("Saved preset '{name}'");
        self.commit_config_change(
            label,
            move |cfg| {
                let _ = cfg.save_current_as_preset(&name);
            },
            cx,
        );
    }

    pub fn apply_preset_by_id(&mut self, preset_id: &str, cx: &mut Context<Self>) {
        let Some(name) = self
            .config
            .presets
            .iter()
            .find(|p| p.id == preset_id)
            .map(|p| p.name.clone())
        else {
            return;
        };
        let id_owned = preset_id.to_string();
        let label = format!("Applied preset '{name}'");
        self.commit_config_change(
            label,
            move |cfg| {
                let _ = cfg.apply_preset(&id_owned);
            },
            cx,
        );
    }

    pub fn delete_preset_by_id(&mut self, preset_id: &str, cx: &mut Context<Self>) {
        let Some(name) = self
            .config
            .presets
            .iter()
            .find(|p| p.id == preset_id)
            .map(|p| p.name.clone())
        else {
            return;
        };
        let id_owned = preset_id.to_string();
        let label = format!("Deleted preset '{name}'");
        self.commit_config_change(
            label,
            move |cfg| {
                let _ = cfg.delete_preset(&id_owned);
            },
            cx,
        );
    }

    pub fn toggle_settings_menu(&mut self, cx: &mut Context<Self>) {
        self.settings_menu_open = !self.settings_menu_open;
        if self.settings_menu_open {
            self.rule_menu_app = None;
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

    // -------------------------------------------------------------------------
    // UTF-8 Cursor & Clipboard Editing
    // -------------------------------------------------------------------------

    pub fn focus_input(&mut self, kind: ActiveInput, window: &mut Window, cx: &mut Context<Self>) {
        self.active_input = kind;
        self.input_cursor = self.active_input_buf().len();
        self.input_selected_all = false;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn active_input_buf(&self) -> &str {
        match self.active_input {
            ActiveInput::GlobalSearch => &self.global_search,
            ActiveInput::RuleFilter => &self.rule_filter,
            ActiveInput::DrawerManual => &self.drawer_manual_input,
            ActiveInput::FilterAdd(field) => &self.filter_inputs[filter_idx(field)],
            ActiveInput::NewTag => &self.new_tag_input,
            ActiveInput::PresetName => &self.preset_name_input,
            ActiveInput::None => "",
        }
    }

    fn active_input_buf_mut(&mut self) -> &mut String {
        match self.active_input {
            ActiveInput::GlobalSearch => &mut self.global_search,
            ActiveInput::RuleFilter => &mut self.rule_filter,
            ActiveInput::DrawerManual => &mut self.drawer_manual_input,
            ActiveInput::FilterAdd(field) => &mut self.filter_inputs[filter_idx(field)],
            ActiveInput::NewTag => &mut self.new_tag_input,
            ActiveInput::PresetName => &mut self.preset_name_input,
            ActiveInput::None => &mut self.global_search,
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
        if ctrl && !alt && (ks.key.eq_ignore_ascii_case("k") || ks.key.eq_ignore_ascii_case("f")) {
            self.rule_menu_app = None;
            self.active_modal = None;
            self.settings_menu_open = false;
            self.active_input = ActiveInput::GlobalSearch;
            self.input_cursor = self.global_search.len();
            self.input_selected_all = !self.global_search.is_empty();
            self.focus_handle.focus(window, cx);
            cx.notify();
            return;
        }

        // Standard desktop shortcuts: Ctrl+W (hide to tray), Ctrl+Q (quit completely), Ctrl+, (Settings drawer)
        if ctrl && !alt {
            if ks.key.eq_ignore_ascii_case("w") {
                self.hide_window_to_tray(window, cx);
                return;
            }
            if ks.key.eq_ignore_ascii_case("q") {
                self.quit_application_completely(window, cx);
                return;
            }
            if ks.key == "," {
                self.rule_menu_app = None;
                self.active_modal = None;
                self.toggle_settings_menu(cx);
                return;
            }
        }

        // Direct Ctrl+1..6 or Alt+1..6 tab jump
        if ctrl != alt {
            let target = match ks.key.as_str() {
                "1" => Some(TabId::Protection),
                "2" => Some(TabId::Exemptions),
                "3" => Some(TabId::AppsRules),
                "4" => Some(TabId::Filters),
                "5" => Some(TabId::Presets),
                "6" => Some(TabId::LiveActivity),
                _ => None,
            };
            if let Some(tab) = target {
                self.active_tab = tab;
                self.settings_menu_open = false;
                self.rule_menu_app = None;
                if tab != TabId::AppsRules {
                    self.add_app_picker_open = false;
                }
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

        // Layered Escape dismiss
        if ks.key.eq_ignore_ascii_case("escape") {
            if self.rule_menu_app.is_some() {
                self.rule_menu_app = None;
                cx.notify();
                return;
            }
            if self.active_modal.is_some() {
                self.active_modal = None;
                self.tag_editor_app = None;
                if matches!(
                    self.active_input,
                    ActiveInput::NewTag | ActiveInput::PresetName
                ) {
                    self.active_input = ActiveInput::None;
                    self.input_cursor = 0;
                    self.input_selected_all = false;
                }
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
            self.hide_window_to_tray(window, cx);
            return;
        }

        // Allow typing inside SavePreset / TagEditor modals, block only on confirm modals or settings menu
        let confirm_modal_open = matches!(
            self.active_modal,
            Some(ModalKind::ResetDefaults | ModalKind::Uninstall)
        );
        if confirm_modal_open || self.settings_menu_open || self.active_input == ActiveInput::None {
            return;
        }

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

        if ks.key.eq_ignore_ascii_case("left") {
            let was_all = std::mem::take(&mut self.input_selected_all);
            let cur = self.input_cursor;
            self.input_cursor = if was_all {
                0
            } else {
                prev_char_boundary(self.active_input_buf(), cur)
            };
            cx.notify();
            return;
        }
        if ks.key.eq_ignore_ascii_case("right") {
            let was_all = std::mem::take(&mut self.input_selected_all);
            let cur = self.input_cursor;
            self.input_cursor = if was_all {
                self.active_input_buf().len()
            } else {
                next_char_boundary(self.active_input_buf(), cur)
            };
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
            match self.active_input {
                ActiveInput::DrawerManual => self.commit_drawer_manual_entry(cx),
                ActiveInput::FilterAdd(field) => self.commit_filter_entry(field, cx),
                ActiveInput::NewTag => self.commit_new_tag(cx),
                ActiveInput::PresetName => self.commit_save_preset(cx),
                _ => {}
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
    // Reusable Glass Row Builders (10-second Pointer Tooltips)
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
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(title),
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
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(title),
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
                    .h(px(30.0))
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
                            .text_color(p.live_accent)
                            .hover(move |s| s.bg(p.accent).text_color(p.text_white))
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
                    .on_click(cx.listener(move |this, _, window, cx| {
                        on_click(this, window, cx);
                    }))
                    .child(button_label),
            )
            .into_any_element()
    }

    /// Minimalist slider row (no inline subtitle clutter — full explanation on 10s hover).
    #[allow(clippy::too_many_arguments)]
    pub fn render_compact_slider_row(
        &self,
        id: &'static str,
        title: &'static str,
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(title),
                    )
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(2.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .bg(p.bg_card_recessed)
                            .border_1()
                            .border_color(p.border_whisper)
                            .font_family(tokens::FONT_MONO)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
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
                            .w(px(26.0))
                            .h(px(26.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .bg(p.bg_control)
                            .border_1()
                            .border_color(p.border_whisper)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_subtle))
                            .tooltip(build_tooltip_owned(
                                format!("Decrease {title}"),
                                explanation.to_string(),
                                p,
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                on_dec(this, window, cx);
                            }))
                            .child(icons::icon(IconKind::Minus, 13.0, p.text_secondary)),
                    )
                    .child(render_glass_slider(id, ratio, bounds, palette, on_ratio))
                    .child(
                        div()
                            .id(inc_id)
                            .w(px(26.0))
                            .h(px(26.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .bg(p.bg_control)
                            .border_1()
                            .border_color(p.border_whisper)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_subtle))
                            .tooltip(build_tooltip_owned(
                                format!("Increase {title}"),
                                explanation.to_string(),
                                p,
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                on_inc(this, window, cx);
                            }))
                            .child(icons::icon(IconKind::Plus, 13.0, p.text_secondary)),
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
            .on_click(cx.listener(move |this, _, _, cx| {
                on_toggle(this, cx);
            }))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_primary)
                    .child(title),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_tertiary)
                            .whitespace_nowrap()
                            .child(summary),
                    )
                    .child(disclosure_chevron(expanded, false, palette)),
            )
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Left 6-Tab Collapsible Sidebar Rail (196px labeled <-> 64px crisp icon-only)
    // -------------------------------------------------------------------------
    fn render_sidebar_rail(&self, palette: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let p = *palette;
        let in_search = !self.global_search.trim().is_empty();
        let expanded = self.rail_expanded;
        let icon_size = if expanded {
            tokens::ICON_SM
        } else {
            tokens::ICON_LG
        };

        let mut nav_col = div().flex().flex_col().gap(px(3.0)).w_full();
        if !expanded {
            nav_col = nav_col.items_center();
        }

        for (idx, tab) in TabId::ALL.into_iter().enumerate() {
            let active = !in_search && self.active_tab == tab;
            let tab_label = tab.label();
            let tab_help = tab.hover_help();
            let icon_color = if active {
                p.text_primary
            } else {
                p.text_secondary
            };
            let tooltip_title = format!("{tab_label} (Alt+{})", idx + 1);

            nav_col = nav_col.child(
                div()
                    .id(SharedString::from(format!("rail-tab-{idx}")))
                    .relative()
                    .flex()
                    .items_center()
                    .rounded(tokens::RADIUS_CONTROL)
                    .border_1()
                    .cursor_pointer()
                    .when(expanded, |d| {
                        d.w_full()
                            .h(px(38.0))
                            .px(px(11.0))
                            .gap(px(11.0))
                            .justify_start()
                    })
                    .when(!expanded, |d| {
                        d.w(tokens::RAIL_ICON_BTN)
                            .h(tokens::RAIL_ICON_BTN)
                            .justify_center()
                    })
                    .when(active, |d| {
                        d.bg(p.bg_surface_raised).border_color(p.border_subtle)
                    })
                    .when(!active, |d| {
                        d.border_color(p.transparent())
                            .hover(move |s| s.bg(p.bg_row_hover))
                    })
                    .tooltip(build_tooltip_owned(tooltip_title, tab_help.to_string(), p))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.global_search.clear();
                        this.active_input = ActiveInput::None;
                        this.input_selected_all = false;
                        this.settings_menu_open = false;
                        this.rule_menu_app = None;
                        if tab != TabId::AppsRules {
                            this.add_app_picker_open = false;
                        }
                        this.active_tab = tab;
                        if tab == TabId::AppsRules || tab == TabId::LiveActivity {
                            this.refresh_telemetry_now(cx);
                        }
                        cx.notify();
                    }))
                    .child(icons::tab_icon_sized(tab, icon_size, icon_color))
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
            );
        }

        let settings_open = self.settings_menu_open;
        let settings_color = if settings_open {
            p.text_primary
        } else {
            p.text_secondary
        };

        let settings_btn = div()
            .id("rail-settings-btn")
            .flex()
            .items_center()
            .rounded(tokens::RADIUS_CONTROL)
            .border_1()
            .cursor_pointer()
            .when(expanded, |d| {
                d.w_full()
                    .h(px(38.0))
                    .px(px(11.0))
                    .gap(px(11.0))
                    .justify_start()
            })
            .when(!expanded, |d| {
                d.w(tokens::RAIL_ICON_BTN)
                    .h(tokens::RAIL_ICON_BTN)
                    .justify_center()
            })
            .when(settings_open, |d| {
                d.bg(p.bg_surface_raised).border_color(p.border_subtle)
            })
            .when(!settings_open, |d| {
                d.border_color(p.transparent())
                    .hover(move |s| s.bg(p.bg_row_hover))
            })
            .tooltip(build_tooltip(
                "Settings",
                "Startup, tray icon, opt-in debug logs, reset settings, and uninstall.",
                p,
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_settings_menu(cx);
            }))
            .child(icons::icon(IconKind::Settings, icon_size, settings_color))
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
    // Settings Menu Drawer (Windows integration, opt-in Debug logs, Settings-Only Reset)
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
        div()
            .id(id)
            .h(px(30.0))
            .px(px(12.0))
            .rounded(tokens::RADIUS_CONTROL)
            .border_1()
            .flex()
            .items_center()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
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

        let tray_row = self.render_toggle_row(
            "settings-tray-icon",
            "Show tray icon",
            "Display OLEDProtect in the Windows notification area.",
            "Displays OLEDProtect's 0 MB GPU VRAM tray icon for quick pause, sweep, and Settings access.",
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
                "Updating Windows logon task…"
            } else {
                "Launch OLEDProtect silently when you sign in."
            };
            glass_section(
                "Windows integration",
                palette,
                vec![
                    self.render_toggle_row(
                        "settings-startup-toggle",
                        "Start with Windows",
                        startup_sub,
                        "Registers a per-user Windows Task Scheduler logon task (OLEDProtect_AutoStart) via native COM ITaskService — zero admin rights and zero registry Run writes.",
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
                        "Stop protection, restore taskbar, and remove installed files.",
                        "Uninstall…",
                        "Stops the daemon, removes OLEDProtect_AutoStart, restores your original Windows taskbar setting, and deletes installed files.",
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
                .tooltip(build_tooltip(
                    "Portable mode",
                    "Standalone portable mode: zero registry, Task Scheduler, or Start Menu changes.",
                    p,
                ))
                .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(p.text_tertiary))
                .child(
                    div()
                        .text_xs()
                        .text_color(p.text_secondary)
                        .child("Portable mode · Zero OS writes"),
                )
                .into_any_element();
            glass_section("Runtime", palette, vec![portable_row, tray_row])
        };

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
            "Active for this session via --debug."
        } else {
            "Off by default — zero log files written unless enabled."
        };
        let mut debug_rows: Vec<AnyElement> = vec![self.render_toggle_row(
            "settings-debug-toggle",
            "Debug logs",
            debug_sub,
            "Off by default. Enable here or pass --debug to write bounded rotating diagnostic logs to oledprotect-debug.log.",
            self.config.log_enabled,
            palette,
            |this, _win, cx| {
                let next = !this.config.log_enabled;
                this.commit_config_change(
                    if next {
                        "Debug logs ON"
                    } else {
                        "Debug logs OFF"
                    },
                    move |cfg| cfg.log_enabled = next,
                    cx,
                );
            },
            cx,
        )];

        if debug_on {
            let dec_idx = best_log.saturating_sub(1);
            let inc_idx = (best_log + 1).min(LOG_SIZE_KB.len() - 1);
            let kb_dec = LOG_SIZE_KB[dec_idx];
            let lbl_dec = LOG_SIZE_LABELS[dec_idx];
            let kb_inc = LOG_SIZE_KB[inc_idx];
            let lbl_inc = LOG_SIZE_LABELS[inc_idx];
            let can_dec = best_log > 0;
            let can_inc = best_log + 1 < LOG_SIZE_KB.len();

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
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child("Max log size"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("settings-log-dec")
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded(tokens::RADIUS_CHIP)
                                    .bg(p.bg_control)
                                    .border_1()
                                    .border_color(p.border_hairline)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(can_dec, |d| {
                                        d.cursor_pointer().hover(move |s| s.bg(p.bg_control_hover))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if can_dec {
                                            this.commit_config_change(
                                                format!("Max log size -> {lbl_dec}"),
                                                move |cfg| cfg.max_log_size_kb = kb_dec,
                                                cx,
                                            );
                                        }
                                    }))
                                    .child(icons::icon(
                                        IconKind::Minus,
                                        12.0,
                                        if can_dec {
                                            p.text_primary
                                        } else {
                                            p.text_disabled
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .min_w(px(52.0))
                                    .flex()
                                    .justify_center()
                                    .font_family(tokens::FONT_MONO)
                                    .text_xs()
                                    .text_color(p.text_primary)
                                    .child(LOG_SIZE_LABELS[best_log]),
                            )
                            .child(
                                div()
                                    .id("settings-log-inc")
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded(tokens::RADIUS_CHIP)
                                    .bg(p.bg_control)
                                    .border_1()
                                    .border_color(p.border_hairline)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(can_inc, |d| {
                                        d.cursor_pointer().hover(move |s| s.bg(p.bg_control_hover))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if can_inc {
                                            this.commit_config_change(
                                                format!("Max log size -> {lbl_inc}"),
                                                move |cfg| cfg.max_log_size_kb = kb_inc,
                                                cx,
                                            );
                                        }
                                    }))
                                    .child(icons::icon(
                                        IconKind::Plus,
                                        12.0,
                                        if can_inc {
                                            p.text_primary
                                        } else {
                                            p.text_disabled
                                        },
                                    )),
                            ),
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
            "No debug log file exists yet. Enable Debug logs or pass --debug to create one."
                .to_string()
        };
        let open_dir_tip = if dir_exists {
            format!(
                "Opens {} in File Explorer.",
                self.profile.data_dir.display()
            )
        } else {
            "Data folder does not exist yet — nothing has been written to disk.".to_string()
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
                .gap(px(8.0))
                .child(open_log_btn)
                .child(open_dir_btn)
                .into_any_element(),
        );
        let debug_section = glass_section("Diagnostics & debug", palette, debug_rows);

        let window_tray_section = self.render_window_tray_section(palette, cx);
        let updates_section = self.render_updates_section(palette, cx);

        let maintenance_section = glass_section(
            "Maintenance",
            palette,
            vec![
                self.render_action_row(
                    "settings-reset-defaults",
                    "Reset settings",
                    "Reset timers and toggles. Keeps your rules, tags, filters, and presets.",
                    "Reset…",
                    "Resets timers, toggles, window controls, and exemption settings to defaults. Leaves all Apps & Rules, category tags, filters, and presets untouched.",
                    false,
                    false,
                    palette,
                    |this, _win, cx| {
                        this.settings_menu_open = false;
                        this.active_modal = Some(ModalKind::ResetDefaults);
                        cx.notify();
                    },
                    cx,
                ),
                self.render_action_row(
                    "settings-quit-app",
                    "Quit OLEDProtect",
                    "Stop the tray daemon and close this window (Ctrl+Q).",
                    "Quit",
                    "Cleanly stops background OLED protection, removes the tray icon, and closes this window without hunting in the system tray overflow. Shortcut: Ctrl+Q.",
                    false,
                    true,
                    palette,
                    |this, win, cx| {
                        this.quit_application_completely(win, cx);
                    },
                    cx,
                ),
            ],
        );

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
                    .h(px(48.0))
                    .px(px(16.0))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .child(
                        div()
                            .font_family(tokens::FONT_DISPLAY)
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("Settings"),
                    )
                    .child(
                        div()
                            .id("settings-menu-close")
                            .w(px(26.0))
                            .h(px(26.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_row_hover))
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
                    .gap(px(14.0))
                    .child(window_tray_section)
                    .child(runtime_section)
                    .child(updates_section)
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

    fn render_window_tray_section(
        &self,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *palette;
        let close_to_quit = self.config.close_to_quit;
        let close_sub = if close_to_quit {
            "Clicking × stops the tray daemon and exits completely."
        } else {
            "Clicking × hides to the tray at 0 MB GPU VRAM."
        };

        let close_action_row = div()
            .id("settings-close-action-row")
            .mx(px(6.0))
            .my(px(2.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(tokens::RADIUS_CONTROL)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .tooltip(build_tooltip(
                "Close (×) button action",
                "Hide to tray closes this GPU window (0 MB VRAM) while protection continues in the background. Quit app stops the tray daemon and exits OLEDProtect completely.",
                p,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child("Close (×) action"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_tertiary)
                            .child(close_sub),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .p(px(2.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .bg(p.bg_window)
                    .border_1()
                    .border_color(p.border_whisper)
                    .child(
                        div()
                            .id("settings-close-hide")
                            .flex_1()
                            .h(px(26.0))
                            .px(px(8.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .when(!close_to_quit, |d| {
                                d.bg(p.bg_surface_raised).text_color(p.text_primary)
                            })
                            .when(close_to_quit, |d| {
                                d.text_color(p.text_tertiary)
                                    .hover(move |s| s.text_color(p.text_primary))
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.config.close_to_quit {
                                    this.commit_config_change(
                                        "Close (×) -> Hide to tray",
                                        |cfg| cfg.close_to_quit = false,
                                        cx,
                                    );
                                }
                            }))
                            .child("Hide to tray"),
                    )
                    .child(
                        div()
                            .id("settings-close-quit")
                            .flex_1()
                            .h(px(26.0))
                            .px(px(8.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .when(close_to_quit, |d| {
                                d.bg(p.danger_soft).text_color(p.danger_text)
                            })
                            .when(!close_to_quit, |d| {
                                d.text_color(p.text_tertiary)
                                    .hover(move |s| s.text_color(p.danger_text))
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.config.close_to_quit {
                                    this.commit_config_change(
                                        "Close (×) -> Quit app",
                                        |cfg| cfg.close_to_quit = true,
                                        cx,
                                    );
                                }
                            }))
                            .child("Quit app"),
                    ),
            )
            .into_any_element();

        let minimize_to_tray_row = self.render_toggle_row(
            "settings-minimize-to-tray",
            "Minimize to tray",
            "Clicking _ hides to tray (0 MB VRAM) instead of taskbar.",
            "When enabled, clicking the Minimize (_) caption button dismisses this GPU window cleanly to the system tray with 0 MB VRAM and no taskbar icon.",
            self.config.minimize_to_tray,
            palette,
            |this, _win, cx| {
                let next = !this.config.minimize_to_tray;
                this.commit_config_change(
                    if next {
                        "Minimize to tray ON"
                    } else {
                        "Minimize to tray OFF"
                    },
                    move |cfg| cfg.minimize_to_tray = next,
                    cx,
                );
            },
            cx,
        );

        let start_minimized_row = self.render_toggle_row(
            "settings-start-minimized",
            "Start minimized to tray",
            "Launch silently in the tray even when opened manually.",
            "Skips opening this window on fresh manual launches (Windows logon auto-start already stays silent). Launching OLEDProtect again while running still opens Settings.",
            self.config.start_minimized_to_tray,
            palette,
            |this, _win, cx| {
                let next = !this.config.start_minimized_to_tray;
                this.commit_config_change(
                    if next {
                        "Start minimized to tray ON"
                    } else {
                        "Start minimized to tray OFF"
                    },
                    move |cfg| cfg.start_minimized_to_tray = next,
                    cx,
                );
            },
            cx,
        );

        let always_on_top_row = self.render_toggle_row(
            "settings-always-on-top",
            "Always on top",
            "Keep this settings window pinned above other apps.",
            "Uses native Win32 HWND_TOPMOST to float this window above other apps live without restarting. Click the Pinned on top badge in the titlebar anytime to unpin.",
            self.config.always_on_top,
            palette,
            |this, _win, cx| {
                this.toggle_always_on_top(cx);
            },
            cx,
        );

        let remember_bounds_row = self.render_toggle_row(
            "settings-remember-bounds",
            "Remember window size",
            "Restore window size & position safely across displays.",
            "Saves window geometry on close only when moved or resized (zero idle disk writes) and clamps automatically onto connected displays if a monitor is unplugged.",
            self.config.remember_window_bounds,
            palette,
            |this, _win, cx| {
                let next = !this.config.remember_window_bounds;
                this.commit_config_change(
                    if next {
                        "Remember window size ON"
                    } else {
                        "Remember window size OFF"
                    },
                    move |cfg| {
                        cfg.remember_window_bounds = next;
                        if !next {
                            cfg.window_bounds = None;
                        }
                    },
                    cx,
                );
            },
            cx,
        );

        glass_section(
            "Window & tray",
            palette,
            vec![
                close_action_row,
                minimize_to_tray_row,
                start_minimized_row,
                always_on_top_row,
                remember_bounds_row,
            ],
        )
    }

    fn render_updates_section(&self, palette: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let p = *palette;
        let current_chan = self.config.update_channel;
        let is_stable = current_chan == UpdateChannel::Stable;
        let auto_check = self.config.auto_check_updates;

        let channel_row = div()
            .id("settings-update-channel-row")
            .mx(px(6.0))
            .my(px(2.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(tokens::RADIUS_CONTROL)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .tooltip(build_tooltip(
                "Update channel",
                "Stable delivers Ed25519-signed production releases only. Beta adds early preview builds and graduates cleanly to the next Stable release.",
                p,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child("Update channel"),
                    )
                    .child(
                        div()
                            .font_family(tokens::FONT_MONO)
                            .text_xs()
                            .text_color(p.text_tertiary)
                            .child(format!("v{APP_VERSION}")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .p(px(2.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .bg(p.bg_window)
                    .border_1()
                    .border_color(p.border_whisper)
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("update-chan-stable")
                            .h(px(24.0))
                            .px(px(9.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .when(is_stable, |d| {
                                d.bg(p.bg_surface_raised).text_color(p.text_primary)
                            })
                            .when(!is_stable, |d| {
                                d.text_color(p.text_tertiary)
                                    .hover(move |s| s.text_color(p.text_primary))
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_update_channel(UpdateChannel::Stable, cx);
                            }))
                            .child("Stable"),
                    )
                    .child(
                        div()
                            .id("update-chan-beta")
                            .h(px(24.0))
                            .px(px(9.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .when(!is_stable, |d| {
                                d.bg(p.bg_surface_raised).text_color(p.live_accent)
                            })
                            .when(is_stable, |d| {
                                d.text_color(p.text_tertiary)
                                    .hover(move |s| s.text_color(p.live_accent))
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_update_channel(UpdateChannel::Beta, cx);
                            }))
                            .child("Beta"),
                    ),
            )
            .into_any_element();

        let auto_check_row = div()
            .id("settings-auto-check-updates")
            .mx(px(6.0))
            .my(px(2.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(tokens::RADIUS_CONTROL)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .cursor_pointer()
            .hover(move |s| s.bg(p.bg_row_hover))
            .tooltip(build_tooltip(
                "Check automatically",
                "Performs a quiet in-memory check over TLS 1.2/1.3 once per 24 hours. Writes zero files to disk and never restarts without your click.",
                p,
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                let next = !this.config.auto_check_updates;
                this.commit_config_change(
                    if next {
                        "Auto-check updates enabled"
                    } else {
                        "Auto-check updates disabled"
                    },
                    move |cfg| cfg.auto_check_updates = next,
                    cx,
                );
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child("Check automatically"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_tertiary)
                            .child("Quiet 24h check · never auto-restarts"),
                    ),
            )
            .child(render_toggle_switch(auto_check, palette))
            .into_any_element();

        let status_body: AnyElement = match &self.update_state {
            UpdateUiState::Idle | UpdateUiState::UpToDate => {
                let is_checked = matches!(self.update_state, UpdateUiState::UpToDate);
                div()
                    .id("settings-update-idle")
                    .mx(px(6.0))
                    .my(px(4.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .min_w_0()
                            .child(div().w(px(6.5)).h(px(6.5)).rounded_full().bg(if is_checked {
                                p.success
                            } else {
                                p.text_tertiary
                            }))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .truncate()
                                    .child(if is_checked {
                                        "Up to date"
                                    } else {
                                        "Ed25519 verified"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("settings-check-updates-btn")
                            .h(px(26.0))
                            .px(px(10.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .bg(p.bg_control)
                            .border_1()
                            .border_color(p.border_subtle)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
                            .tooltip(build_tooltip(
                                "Check for updates",
                                "Queries GitHub Releases over TLS 1.2/1.3 and verifies the Ed25519 signature in memory.",
                                p,
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.check_for_updates_now(true, cx);
                            }))
                            .child("Check now"),
                    )
                    .into_any_element()
            }
            UpdateUiState::Checking => div()
                .id("settings-update-checking")
                .mx(px(6.0))
                .my(px(4.0))
                .px(px(12.0))
                .py(px(10.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(6.5)).h(px(6.5)).rounded_full().bg(p.live_accent))
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_secondary)
                                .child(format!("Verifying manifest ({})…", current_chan.label())),
                        ),
                )
                .child(
                    div()
                        .font_family(tokens::FONT_MONO)
                        .text_xs()
                        .text_color(p.text_tertiary)
                        .child("TLS 1.3"),
                )
                .into_any_element(),
            UpdateUiState::Available(rel) => {
                let mut notes_col = div().flex().flex_col().gap(px(3.0));
                for line in rel.notes.iter().take(3) {
                    notes_col = notes_col.child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(format!("• {line}")),
                    );
                }
                let size_mb = format!(
                    "{:.1} MB · SHA-256",
                    rel.asset.size as f64 / (1024.0 * 1024.0)
                );
                div()
                    .id("settings-update-available-card")
                    .mx(px(10.0))
                    .my(px(6.0))
                    .p(px(11.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .bg(p.accent_soft)
                    .border_1()
                    .border_color(p.accent_border)
                    .flex()
                    .flex_col()
                    .gap(px(9.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .font_family(tokens::FONT_MONO)
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .child(rel.version_tag.clone()),
                                    )
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.5))
                                            .rounded_full()
                                            .bg(p.bg_control)
                                            .border_1()
                                            .border_color(p.accent_border)
                                            .text_xs()
                                            .text_color(p.live_accent)
                                            .child(rel.channel.label()),
                                    ),
                            )
                            .child(
                                div()
                                    .id("settings-update-ed25519-badge")
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.success)
                                    .tooltip(build_tooltip(
                                        "Cryptographically verified",
                                        "Release manifest passed strict Ed25519 signature verification against OLEDProtect's pinned public key.",
                                        p,
                                    ))
                                    .child(icons::icon(IconKind::Check, 12.0, p.success))
                                    .child("Ed25519"),
                            ),
                    )
                    .when(!rel.notes.is_empty(), |d| d.child(notes_col))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .pt(px(2.0))
                            .child(
                                div()
                                    .font_family(tokens::FONT_MONO)
                                    .text_xs()
                                    .text_color(p.text_tertiary)
                                    .child(size_mb),
                            )
                            .child(
                                div()
                                    .id("settings-update-apply-btn")
                                    .h(px(28.0))
                                    .px(px(11.0))
                                    .rounded(tokens::RADIUS_CHIP)
                                    .bg(p.cta_primary_bg)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.cta_primary_text)
                                    .whitespace_nowrap()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.cta_primary_hover))
                                    .tooltip(build_tooltip(
                                        "Update & restart",
                                        "Downloads the verified release binary, checks its SHA-256 hash under an exclusive lock, swaps atomically, and restarts OLEDProtect with all your settings preserved.",
                                        p,
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_one_click_update(cx);
                                    }))
                                    .child("Update & restart"),
                            ),
                    )
                    .into_any_element()
            }
            UpdateUiState::Downloading {
                release,
                downloaded,
                total,
            } => {
                let ratio = if *total > 0 {
                    (*downloaded as f64 / *total as f64).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                let dl_mb = *downloaded as f64 / (1024.0 * 1024.0);
                let tot_mb = *total as f64 / (1024.0 * 1024.0);
                div()
                    .id("settings-update-downloading")
                    .mx(px(10.0))
                    .my(px(6.0))
                    .p(px(10.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .bg(p.bg_surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_primary)
                                    .child(format!("Downloading {}…", release.version_tag)),
                            )
                            .child(
                                div()
                                    .font_family(tokens::FONT_MONO)
                                    .text_xs()
                                    .text_color(p.live_accent)
                                    .child(format!("{dl_mb:.1} / {tot_mb:.1} MB")),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(5.0))
                            .rounded_full()
                            .bg(p.slider_track)
                            .overflow_hidden()
                            .child(div().h_full().w(relative(ratio)).rounded_full().bg(
                                linear_gradient(
                                    90.0,
                                    linear_color_stop(Hsla::from(p.live_bar_start), 0.0),
                                    linear_color_stop(Hsla::from(p.live_bar_end), 1.0),
                                ),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_tertiary)
                                    .child("Streaming SHA-256 verification…"),
                            )
                            .child(
                                div()
                                    .id("settings-update-cancel")
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .cursor_pointer()
                                    .hover(move |s| s.text_color(p.text_primary))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cancel_update_download(cx);
                                    }))
                                    .child("Cancel"),
                            ),
                    )
                    .into_any_element()
            }
            UpdateUiState::Verifying(rel) => div()
                .id("settings-update-verifying")
                .mx(px(10.0))
                .my(px(6.0))
                .p(px(10.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.accent_soft)
                .border_1()
                .border_color(p.accent_border)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.live_accent)
                        .child(format!("Verifying {} SHA-256 & lock…", rel.version_tag)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(p.text_tertiary)
                        .child("Exclusive read-only handle · zero-TOCTOU check"),
                )
                .into_any_element(),
            UpdateUiState::Restarting(rel) => div()
                .id("settings-update-restarting")
                .mx(px(10.0))
                .my(px(6.0))
                .p(px(10.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.success_soft)
                .border_1()
                .border_color(p.success_border)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.success)
                        .child(format!("✓ Verified · Restarting into {}", rel.version_tag)),
                )
                .child(div().text_xs().text_color(p.text_secondary).child(
                    if self.profile.is_portable() {
                        "Swapping Portable executable with zero OS writes…"
                    } else {
                        "Applying atomic update while preserving all settings & presets…"
                    },
                ))
                .into_any_element(),
            UpdateUiState::SecurityBlocked(reason) => div()
                .id("settings-update-security-blocked")
                .mx(px(10.0))
                .my(px(6.0))
                .p(px(10.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.danger_soft)
                .border_1()
                .border_color(p.danger_border)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.danger_text)
                        .child("Update blocked — verification failed"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(p.text_secondary)
                        .child(reason.clone()),
                )
                .child(
                    div().flex().justify_end().child(
                        div()
                            .id("settings-update-retry-blocked")
                            .h(px(24.0))
                            .px(px(8.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .border_1()
                            .border_color(p.danger_border)
                            .flex()
                            .items_center()
                            .text_xs()
                            .text_color(p.danger_text)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.check_for_updates_now(true, cx);
                            }))
                            .child("Retry"),
                    ),
                )
                .into_any_element(),
            UpdateUiState::Error(msg) => div()
                .id("settings-update-error")
                .mx(px(10.0))
                .my(px(6.0))
                .p(px(10.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.bg_surface)
                .border_1()
                .border_color(p.border_subtle)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(p.text_secondary)
                        .child(msg.clone()),
                )
                .child(
                    div().flex().justify_end().child(
                        div()
                            .id("settings-update-retry-err")
                            .h(px(24.0))
                            .px(px(8.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .bg(p.bg_control)
                            .border_1()
                            .border_color(p.border_subtle)
                            .flex()
                            .items_center()
                            .text_xs()
                            .text_color(p.text_primary)
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_control_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.check_for_updates_now(true, cx);
                            }))
                            .child("Check again"),
                    ),
                )
                .into_any_element(),
        };

        glass_section(
            "Updates",
            palette,
            vec![channel_row, auto_check_row, status_body],
        )
    }

    // -------------------------------------------------------------------------
    // Overlays: Zero-Jump Rule Picker, Category Tag Editor, Save Preset Modal
    // -------------------------------------------------------------------------
    fn render_rule_picker_overlay(
        &self,
        app_name: &str,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *palette;
        let current = AppRuleKind::current_rule_for(&self.config, app_name);
        let default_rule = AppRuleKind::default_rule_for(app_name);
        let is_builtin = default_rule.is_some();
        let modified = default_rule.is_some_and(|d| current.is_some_and(|c| c != d));

        let mut list = div().flex().flex_col().gap(px(3.0));
        for kind in AppRuleKind::ALL {
            let active = current == Some(kind);
            let is_def = default_rule == Some(kind);
            let (fg, _, _) = rule_colors(kind, &p);
            let app_click = app_name.to_string();

            list = list.child(
                div()
                    .id(SharedString::from(format!("rule-pick-{}", kind.slug())))
                    .w_full()
                    .px(px(12.0))
                    .py(px(9.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .when(active, |d| d.bg(p.bg_surface_raised))
                    .hover(move |s| s.bg(p.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_app_rule(&app_click, kind, cx);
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
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(if active { fg } else { p.text_primary })
                                            .child(kind.label()),
                                    )
                                    .when(is_def, |d| {
                                        d.child(
                                            div()
                                                .text_xs()
                                                .text_color(p.text_tertiary)
                                                .child("Default"),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .child(kind.description()),
                            ),
                    )
                    .when(active, |d| {
                        d.child(icons::icon(IconKind::Check, 13.0, p.live_accent))
                    }),
            );
        }

        if modified && let Some(def) = default_rule {
            let app_revert = app_name.to_string();
            list = list
                .child(div().my(px(4.0)).h(px(1.0)).w_full().bg(p.border_whisper))
                .child(
                    div()
                        .id("rule-pick-revert")
                        .w_full()
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(tokens::RADIUS_CONTROL)
                        .flex()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.accent_soft))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.revert_builtin_app_rule(&app_revert, cx);
                        }))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.live_accent)
                                .child("Revert to default"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_tertiary)
                                .child(def.label()),
                        ),
                );
        } else if !is_builtin {
            let app_remove = app_name.to_string();
            list = list
                .child(div().my(px(4.0)).h(px(1.0)).w_full().bg(p.border_whisper))
                .child(
                    div()
                        .id("rule-pick-remove")
                        .w_full()
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(tokens::RADIUS_CONTROL)
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.danger_soft))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_custom_app_rule(&app_remove, cx);
                        }))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.danger_text)
                                .child("Remove rule"),
                        ),
                );
        }

        div()
            .id("rule-picker-scrim")
            .absolute()
            .inset_0()
            .bg(p.bg_modal_scrim)
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.rule_menu_app = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("rule-picker-card")
                    .w(px(360.0))
                    .rounded(tokens::RADIUS_PANE)
                    .bg(p.bg_menu)
                    .border_1()
                    .border_color(p.border_strong)
                    .shadow(p.menu_shadows())
                    .occlude()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .on_click(|_, _, _| {})
                    .child(
                        div()
                            .px(px(6.0))
                            .pb(px(8.0))
                            .border_b_1()
                            .border_color(p.border_whisper)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(format!("Rule · {app_name}")),
                            )
                            .child(
                                div()
                                    .id("rule-picker-close")
                                    .w(px(24.0))
                                    .h(px(24.0))
                                    .rounded(tokens::RADIUS_CHIP)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.bg_control_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.rule_menu_app = None;
                                        cx.notify();
                                    }))
                                    .child(icons::icon(IconKind::Close, 12.0, p.text_secondary)),
                            ),
                    )
                    .child(list),
            )
            .into_any_element()
    }

    fn render_tag_editor_modal(
        &self,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *palette;
        let app_name = self.tag_editor_app.clone().unwrap_or_default();
        let current_tags = self.tags_for_app(&app_name);
        let all_tags = self.all_known_tags();

        let mut chips = div().flex().items_center().gap(px(6.0)).flex_wrap();
        for (idx, tag) in all_tags.iter().enumerate() {
            let active = current_tags.iter().any(|t| t.eq_ignore_ascii_case(tag));
            let app_c = app_name.clone();
            let tag_c = tag.clone();
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("tag-modal-chip-{idx}")))
                    .h(px(26.0))
                    .px(px(10.0))
                    .rounded_full()
                    .border_1()
                    .flex()
                    .items_center()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(p.accent_soft)
                            .border_color(p.accent_border)
                            .text_color(p.live_accent)
                    })
                    .when(!active, |d| {
                        d.bg(p.bg_surface)
                            .border_color(p.border_subtle)
                            .text_color(p.text_secondary)
                            .hover(move |s| s.text_color(p.text_primary))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_tag_for_app(&app_c, &tag_c, cx);
                    }))
                    .child(tag.clone()),
            );
        }

        let focused = self.active_input == ActiveInput::NewTag;
        let selected = focused && self.input_selected_all && !self.new_tag_input.is_empty();
        let shown = if focused {
            format_with_caret(&self.new_tag_input, self.input_cursor)
        } else {
            self.new_tag_input.clone()
        };

        div()
            .id("tag-modal-scrim")
            .absolute()
            .inset_0()
            .bg(p.bg_modal_scrim)
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.active_modal = None;
                this.tag_editor_app = None;
                this.active_input = ActiveInput::None;
                cx.notify();
            }))
            .child(
                div()
                    .id("tag-modal-card")
                    .w(px(340.0))
                    .rounded(tokens::RADIUS_PANE)
                    .bg(p.bg_menu)
                    .border_1()
                    .border_color(p.border_strong)
                    .shadow(p.menu_shadows())
                    .occlude()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .on_click(|_, _, _| {})
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(format!("Category tags · {app_name}")),
                            )
                            .child(
                                div()
                                    .id("tag-modal-done")
                                    .text_xs()
                                    .text_color(p.live_accent)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = None;
                                        this.tag_editor_app = None;
                                        this.active_input = ActiveInput::None;
                                        cx.notify();
                                    }))
                                    .child("Done"),
                            ),
                    )
                    .child(chips)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("tag-modal-input")
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(32.0))
                                    .px(px(10.0))
                                    .rounded(tokens::RADIUS_CONTROL)
                                    .bg(p.bg_surface_raised)
                                    .border_1()
                                    .border_color(if focused {
                                        p.border_focus
                                    } else {
                                        p.border_subtle
                                    })
                                    .flex()
                                    .items_center()
                                    .cursor_text()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.focus_input(ActiveInput::NewTag, window, cx);
                                    }))
                                    .child(if self.new_tag_input.is_empty() && !focused {
                                        div()
                                            .text_xs()
                                            .text_color(p.text_tertiary)
                                            .child("Create new tag…")
                                    } else {
                                        div()
                                            .text_xs()
                                            .text_color(p.text_primary)
                                            .when(selected, |d| {
                                                d.px(px(3.0)).rounded(px(3.0)).bg(p.accent_soft)
                                            })
                                            .truncate()
                                            .child(shown)
                                    }),
                            )
                            .child(
                                div()
                                    .id("tag-modal-add")
                                    .h(px(32.0))
                                    .px(px(12.0))
                                    .rounded(tokens::RADIUS_CONTROL)
                                    .bg(p.cta_primary_bg)
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.cta_primary_text)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.cta_primary_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.commit_new_tag(cx);
                                    }))
                                    .child("Add"),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_save_preset_modal(
        &self,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *palette;
        let focused = self.active_input == ActiveInput::PresetName;
        let selected = focused && self.input_selected_all && !self.preset_name_input.is_empty();
        let shown = if focused {
            format_with_caret(&self.preset_name_input, self.input_cursor)
        } else {
            self.preset_name_input.clone()
        };

        div()
            .id("preset-modal-scrim")
            .absolute()
            .inset_0()
            .bg(p.bg_modal_scrim)
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.active_modal = None;
                this.active_input = ActiveInput::None;
                cx.notify();
            }))
            .child(
                div()
                    .id("preset-modal-card")
                    .w(px(340.0))
                    .rounded(tokens::RADIUS_PANE)
                    .bg(p.bg_menu)
                    .border_1()
                    .border_color(p.border_strong)
                    .shadow(p.menu_shadows())
                    .occlude()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .on_click(|_, _, _| {})
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child("Save as preset"),
                            )
                            .child(
                                div()
                                    .id("preset-modal-close")
                                    .text_xs()
                                    .text_color(p.text_tertiary)
                                    .cursor_pointer()
                                    .hover(move |s| s.text_color(p.text_primary))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = None;
                                        this.active_input = ActiveInput::None;
                                        cx.notify();
                                    }))
                                    .child("Cancel"),
                            ),
                    )
                    .child(
                        div()
                            .id("preset-modal-input")
                            .w_full()
                            .h(px(34.0))
                            .px(px(10.0))
                            .rounded(tokens::RADIUS_CONTROL)
                            .bg(p.bg_surface_raised)
                            .border_1()
                            .border_color(if focused {
                                p.border_focus
                            } else {
                                p.border_subtle
                            })
                            .flex()
                            .items_center()
                            .cursor_text()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.focus_input(ActiveInput::PresetName, window, cx);
                            }))
                            .child(if self.preset_name_input.is_empty() && !focused {
                                div()
                                    .text_xs()
                                    .text_color(p.text_tertiary)
                                    .child("Preset name (e.g. Gaming, Work)…")
                            } else {
                                div()
                                    .text_xs()
                                    .text_color(p.text_primary)
                                    .when(selected, |d| {
                                        d.px(px(3.0)).rounded(px(3.0)).bg(p.accent_soft)
                                    })
                                    .truncate()
                                    .child(shown)
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("preset-modal-cancel")
                                    .h(px(30.0))
                                    .px(px(12.0))
                                    .rounded(tokens::RADIUS_CONTROL)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .cursor_pointer()
                                    .hover(move |s| s.text_color(p.text_primary))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = None;
                                        this.active_input = ActiveInput::None;
                                        cx.notify();
                                    }))
                                    .child("Cancel"),
                            )
                            .child(
                                div()
                                    .id("preset-modal-save")
                                    .h(px(30.0))
                                    .px(px(14.0))
                                    .rounded(tokens::RADIUS_CONTROL)
                                    .bg(p.cta_primary_bg)
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.cta_primary_text)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.cta_primary_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.commit_save_preset(cx);
                                    }))
                                    .child("Save"),
                            ),
                    ),
            )
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Android Live Activities Floating Guarding Pill + Instant Undo Toast
    // -------------------------------------------------------------------------
    fn render_floating_dock(&self, palette: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let p = *palette;
        let gp = self.guard_progress();
        let is_paused = self.local_paused;
        let is_exempt = !is_paused && self.telemetry.report.exempt;
        let is_protected = !is_paused && !is_exempt && self.is_idle_protected();
        let is_standby = !is_paused && !is_exempt && !is_protected && gp.in_buffer;
        let is_actively_guarding = !is_paused && !is_exempt && !is_protected && !is_standby;
        let ratio = if is_paused || is_standby {
            0.0
        } else if is_protected {
            1.0
        } else {
            gp.ratio
        };

        let (dot_col, state_label, readout) = if is_paused {
            (
                p.text_secondary,
                "Paused".to_string(),
                self.pause_remaining_label(),
            )
        } else if is_exempt {
            let reason = self
                .telemetry
                .report
                .reasons
                .first()
                .cloned()
                .unwrap_or_else(|| "Exempt".to_string());
            (
                p.warning,
                format!("Exempt · {reason}"),
                format!(
                    "{} / {}",
                    format_mm_ss(gp.elapsed_secs),
                    format_mm_ss(gp.target_secs)
                ),
            )
        } else if is_protected {
            (
                p.live_accent,
                "Protected".to_string(),
                "Desktop clear".to_string(),
            )
        } else if is_standby {
            (
                p.text_secondary,
                "Standby".to_string(),
                format!("{}m buffer", gp.buffer_mins),
            )
        } else {
            (
                p.live_accent,
                "Guarding".to_string(),
                format!(
                    "{} / {}",
                    format_mm_ss(gp.elapsed_secs),
                    format_mm_ss(gp.target_secs)
                ),
            )
        };

        let pulse_phase = self.live_pulse_phase();
        let pause_title = if is_paused {
            "Resume protection"
        } else {
            "Pause (1h)"
        };
        let pause_body = if is_paused {
            "Resume automatic OLED idle window minimization."
        } else {
            "Pause idle minimization for 1 hour."
        };
        let sweep_title = "Minimize now";
        let sweep_body = "Minimize open windows right away.";

        // Hide the Live Activities pill on Protection & Live Activity tabs (already shown in hero).
        let hide_pill = self.global_search.trim().is_empty()
            && matches!(self.active_tab, TabId::Protection | TabId::LiveActivity);

        // Passive centering wrapper — NEVER put `.occlude()` here so scroll passes through cleanly.
        let mut stack = div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .pt(px(22.0))
            .pb(px(14.0))
            .px(px(16.0))
            .when(!hide_pill, |d| {
                d.bg(linear_gradient(
                    180.0,
                    linear_color_stop(p.transparent(), 0.0),
                    linear_color_stop(Hsla::from(p.bg_stage), 0.72),
                ))
            })
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0));

        if let Some(ref lbl) = self.undo_toast_label {
            let toast_text = format!("✓ {lbl}");
            stack = stack.child(
                div()
                    .id("floating-undo-toast")
                    .occlude()
                    .rounded_full()
                    .bg(p.accent_soft)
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
                            .py(px(2.5))
                            .rounded_full()
                            .bg(p.bg_control)
                            .border_1()
                            .border_color(p.accent_border)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.live_accent)
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.accent).text_color(p.text_white))
                            .tooltip(build_tooltip(
                                "Undo (Ctrl+Z)",
                                "Revert this change immediately.",
                                p,
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.perform_undo(cx);
                            }))
                            .child("Undo"),
                    ),
            );
        } else if let Some(ref msg) = self.status_toast {
            stack = stack.child(
                div()
                    .id("floating-status-toast")
                    .occlude()
                    .rounded_full()
                    .bg(p.live_pill_bg)
                    .border_1()
                    .border_color(p.live_pill_border)
                    .shadow(p.dock_shadows())
                    .px(px(14.0))
                    .py(px(5.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(p.live_accent))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(msg.clone()),
                    ),
            );
        }

        if hide_pill {
            return stack.into_any_element();
        }

        let dock_pill = div()
            .id("floating-telemetry-dock")
            .occlude()
            .h(px(40.0))
            .rounded_full()
            .bg(p.live_pill_bg)
            .border_1()
            .border_color(p.live_pill_border)
            .shadow(p.dock_shadows())
            .pl(px(10.0))
            .pr(px(8.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .tooltip(build_tooltip(
                "OLED Guard",
                "Stays quietly asleep during your activity buffer, then runs the guarding countdown automatically.",
                p,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(render_live_dot(
                        dot_col,
                        7.5,
                        is_actively_guarding,
                        pulse_phase,
                    ))
                    .child(
                        div()
                            .max_w(px(140.0))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .truncate()
                            .child(state_label),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(108.0))
                            .h(px(5.0))
                            .rounded_full()
                            .bg(p.slider_track)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(ratio))
                                    .rounded_full()
                                    .when(is_exempt, |d| d.bg(p.warning))
                                    .when(is_actively_guarding || is_protected, |d| {
                                        d.bg(linear_gradient(
                                            90.0,
                                            linear_color_stop(Hsla::from(p.live_bar_start), 0.0),
                                            linear_color_stop(Hsla::from(p.live_bar_end), 1.0),
                                        ))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .font_family(tokens::FONT_MONO)
                            .text_xs()
                            .text_color(p.text_secondary)
                            .whitespace_nowrap()
                            .child(readout),
                    ),
            )
            .child(div().w(px(1.0)).h(px(16.0)).bg(p.border_hairline))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .id("dock-pause-btn")
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .when(is_paused, |d| d.bg(p.warning_soft))
                            .hover(move |s| s.bg(p.bg_control_hover))
                            .tooltip(build_tooltip(pause_title, pause_body, p))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_pause(cx);
                            }))
                            .child(icons::pause_or_play_icon(
                                is_paused,
                                if is_paused {
                                    p.warning
                                } else {
                                    p.text_secondary
                                },
                            )),
                    )
                    .child(
                        div()
                            .id("dock-sweep-btn")
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.accent_soft))
                            .tooltip(build_tooltip(sweep_title, sweep_body, p))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.trigger_sweep(cx);
                            }))
                            .child(icons::sweep_icon(p.live_accent)),
                    ),
            );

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
                TabId::Filters => pages::filters::render_filters_page(self, &palette, cx),
                TabId::Presets => pages::presets::render_presets_page(self, &palette, cx),
                TabId::LiveActivity => {
                    pages::diagnostics::render_diagnostics_page(self, &palette, cx)
                }
            }
        };

        let show_add_drawer =
            !in_search && self.active_tab == TabId::AppsRules && self.add_app_picker_open;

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
            self.has_available_update(),
            self.config.always_on_top,
            self.config.minimize_to_tray,
            self.config.close_to_quit,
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
            |_win, cx| {
                Self::with_shell(cx, |this, cx| {
                    this.toggle_always_on_top(cx);
                });
            },
            |win, cx| {
                Self::with_shell(cx, |this, cx| {
                    this.handle_minimize_button(win, cx);
                });
            },
            |win, cx| {
                Self::with_shell(cx, |this, cx| {
                    this.handle_close_button(win, cx);
                });
            },
            |win, cx| {
                Self::with_shell(cx, |this, cx| {
                    this.settings_menu_open = false;
                    this.rule_menu_app = None;
                    this.focus_input(ActiveInput::GlobalSearch, win, cx);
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

        let rule_picker_overlay = self
            .rule_menu_app
            .clone()
            .map(|app| self.render_rule_picker_overlay(&app, &palette, cx));

        let modal_overlay = self.active_modal.map(|kind| match kind {
            ModalKind::ResetDefaults => render_confirm_modal(
                "Reset application settings?",
                "Resets timers, toggles, and exemption settings to defaults. Your Apps & Rules, category tags, filters, and presets stay completely untouched. Reversible with Ctrl+Z.",
                "Reset settings",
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
                        this.perform_reset_settings(cx);
                    });
                },
                Self::on_component_hover,
            ),
            ModalKind::Uninstall => render_confirm_modal(
                "Uninstall OLEDProtect?",
                "Stops the background tray daemon, removes OLEDProtect_AutoStart, restores your original Windows taskbar auto-hide setting, removes shortcuts, and deletes installed files.",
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
            ModalKind::TagEditor => self.render_tag_editor_modal(&palette, cx),
            ModalKind::SavePreset => self.render_save_preset_modal(&palette, cx),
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
                    // Right Pure #000000 OLED Stage (uniform max-w-4xl rhythm, zero bottom bar!)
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
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .id("stage-scroll-content")
                                            .flex_1()
                                            .min_h_0()
                                            .w_full()
                                            .overflow_y_scroll()
                                            .px(px(28.0))
                                            .pt(px(22.0))
                                            .pb(tokens::FLOATING_DOCK_CLEARANCE)
                                            .child(
                                                div()
                                                    .w_full()
                                                    .max_w(tokens::STAGE_MAX_W)
                                                    .mx_auto()
                                                    .child(body_content),
                                            ),
                                    )
                                    .child(self.render_floating_dock(&palette, cx)),
                            )
                            .when(show_add_drawer, |d| {
                                d.child(pages::apps_rules::render_add_app_drawer(
                                    self, &palette, cx,
                                ))
                            }),
                    ),
            )
            .when_some(settings_overlay, |d, menu| d.child(menu))
            .when_some(rule_picker_overlay, |d, picker| d.child(picker))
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

fn parse_exempt_reason_from_status(status_text: &str) -> Vec<String> {
    if let Some(inner) = status_text
        .strip_prefix("Exempt (")
        .and_then(|s| s.strip_suffix(')'))
        && !inner.trim().is_empty()
    {
        return vec![inner.trim().to_string()];
    }
    vec!["Active session".to_string()]
}

fn collect_telemetry_snapshot(
    profile: &RuntimeProfile,
    cfg: &AppConfig,
    detailed_scan: bool,
    allow_local_audio: bool,
    prev_installed: bool,
) -> TelemetrySnapshot {
    let daemon_state = ipc::read_runtime_state(profile);
    let poll_u64 = u64::from(cfg.poll_interval_seconds);
    let daemon_connected = daemon_state
        .as_ref()
        .map(|s| ipc::is_daemon_alive(profile, s, poll_u64))
        .unwrap_or(false);
    let daemon_fresh = daemon_state
        .as_ref()
        .map(|s| ipc::is_daemon_state_fresh_for(s, poll_u64))
        .unwrap_or(false);

    if !daemon_connected && !platform::is_raw_input_tracker_active() {
        platform::start_real_input_tracker(profile.raw_input_wnd_class());
    }

    let (report, taskbar_auto_hide) = if daemon_connected && let Some(ref st) = daemon_state {
        let rep = if detailed_scan {
            evaluate_activity_from_daemon(cfg, st)
        } else {
            ActivityReport {
                exempt: st.is_exempt_active,
                reasons: if st.is_exempt_active {
                    parse_exempt_reason_from_status(&st.status_text)
                } else {
                    Vec::new()
                },
                audio_degraded: st.audio_degraded,
                ..ActivityReport::default()
            }
        };
        (rep, st.taskbar_auto_hide)
    } else if detailed_scan && allow_local_audio {
        (
            evaluate_activity_with_config(cfg),
            platform::get_taskbar_auto_hide(),
        )
    } else if detailed_scan {
        (
            evaluate_activity_without_audio(cfg),
            platform::get_taskbar_auto_hide(),
        )
    } else {
        (ActivityReport::default(), platform::get_taskbar_auto_hide())
    };

    let is_installed = if detailed_scan && profile.allow_os_integration() {
        installer::is_installed()
    } else {
        prev_installed
    };
    let (debug_log_exists, debug_log_bytes) = inspect_debug_log(&profile.debug_log_path);
    let data_dir_exists = profile.data_dir.exists();
    let running_tasks = if detailed_scan {
        platform::enumerate_running_tasks(&report.active_audio_sessions)
    } else {
        Vec::new()
    };

    // Sample local idle counters last (after Win32/COM probes) so local fallback has zero lag.
    // When the daemon is quietly asleep in Standby/Idle Protected, read OS GetLastInputInfo
    // directly so local activity keeps the UI calm without waking the daemon.
    let (idle_secs, os_idle_secs, filtered_phantom_count) = if daemon_connected
        && daemon_fresh
        && let Some(ref st) = daemon_state
    {
        (st.idle_secs, st.os_idle_secs, st.filtered_phantom_count)
    } else if daemon_connected && let Some(ref st) = daemon_state {
        let os_idle = platform::get_os_last_input_seconds();
        (os_idle, os_idle, st.filtered_phantom_count)
    } else {
        (
            platform::get_input_idle_seconds(),
            platform::get_os_last_input_seconds(),
            platform::get_filtered_phantom_input_count(),
        )
    };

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

/// Renders the Android Live Activities status dot with a smooth 2-second outward pulsing halo ring
/// when actively Guarding (zero pulse when Paused or Exempt).
pub fn render_live_dot(color: Rgba, core_px: f32, pulsing: bool, phase: f32) -> AnyElement {
    let box_px = (core_px * 2.15).ceil();
    let mut wrap = div()
        .relative()
        .w(px(box_px))
        .h(px(box_px))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0();

    if pulsing {
        let active_window = 0.78_f32;
        if phase < active_window {
            let t = (phase / active_window).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t).powi(3);
            let halo_px = core_px + (box_px - core_px) * ease;
            let halo_alpha = (0.72 * (1.0 - ease)).clamp(0.0, 1.0);
            let offset = (box_px - halo_px) * 0.5;
            let halo_color = Rgba {
                r: color.r,
                g: color.g,
                b: color.b,
                a: (color.a * halo_alpha).clamp(0.0, 1.0),
            };
            wrap = wrap.child(
                div()
                    .absolute()
                    .left(px(offset))
                    .top(px(offset))
                    .w(px(halo_px))
                    .h(px(halo_px))
                    .rounded_full()
                    .bg(halo_color),
            );
        }
    }

    wrap.child(div().w(px(core_px)).h(px(core_px)).rounded_full().bg(color))
        .into_any_element()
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

/// Returns `true` only when window geometry changed beyond 2 px DWM/DPI rounding jitter or
/// maximized state changed, avoiding unnecessary disk writes on open-and-close.
fn bounds_differ_meaningfully(prev: SavedWindowBounds, next: SavedWindowBounds) -> bool {
    prev.maximized != next.maximized
        || prev.x.abs_diff(next.x) > 2
        || prev.y.abs_diff(next.y) > 2
        || prev.width.abs_diff(next.width) > 2
        || prev.height.abs_diff(next.height) > 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_diff_ignores_sub_2px_dpi_rounding_but_detects_real_moves() {
        let base = SavedWindowBounds {
            x: 240,
            y: 160,
            width: 1040,
            height: 720,
            maximized: false,
        };
        let jitter = SavedWindowBounds {
            x: 241,
            y: 159,
            width: 1042,
            height: 719,
            maximized: false,
        };
        assert!(!bounds_differ_meaningfully(base, jitter));

        let moved = SavedWindowBounds { x: 260, ..base };
        assert!(bounds_differ_meaningfully(base, moved));

        let resized = SavedWindowBounds {
            width: 1120,
            ..base
        };
        assert!(bounds_differ_meaningfully(base, resized));

        let max_toggled = SavedWindowBounds {
            maximized: true,
            ..base
        };
        assert!(bounds_differ_meaningfully(base, max_toggled));
    }

    #[test]
    fn utf8_cursor_navigation_and_word_delete_never_panic() {
        let mut s = "Cider 🎵 App".to_string();
        let mut cur = s.len();
        cur = prev_char_boundary(&s, cur);
        assert!(s.is_char_boundary(cur));
        cur = next_char_boundary(&s, cur);
        assert_eq!(cur, s.len());
        delete_word_before_cursor(&mut s, &mut cur);
        assert_eq!(s, "Cider 🎵 ");
        assert_eq!(format_with_caret("abc", 1), "a|bc");
    }

    #[test]
    fn idle_clock_ignores_stale_daemon_snapshots_without_sawtooth_reset() {
        let t0 = Instant::now();
        let mut clock = IdleClock::new(t0);
        let base_unix_ms = 1_700_000_000_000u64;

        // Initial daemon ping at t=0 reports idle=10.0s.
        clock.sync_daemon(10.0, base_unix_ms, base_unix_ms, 5, false, 300.0, t0);
        assert!((clock.current_secs(300.0, t0) - 10.0).abs() < 1e-6);

        // UI polls SHM every 1s for 4 seconds while daemon still holds stale updated_unix_ms.
        let mut prev = 10.0;
        for sec in 1..=4u64 {
            let now = t0 + Duration::from_secs(sec);
            let now_unix = base_unix_ms + sec * 1000;
            clock.sync_daemon(10.0, base_unix_ms, now_unix, 5, false, 300.0, now);
            let val = clock.current_secs(300.0, now);
            assert!(
                val > prev,
                "stale SHM snapshot at +{sec}s snapped backwards ({val} <= {prev})"
            );
            assert!(
                (val - (10.0 + sec as f64)).abs() < 1e-6,
                "expected smooth {}, got {val}",
                10.0 + sec as f64
            );
            prev = val;
        }

        // Daemon publishes fresh 5s ping at t=5s with idle=15.0s -> zero discontinuity.
        let t5 = t0 + Duration::from_secs(5);
        clock.sync_daemon(
            15.0,
            base_unix_ms + 5_000,
            base_unix_ms + 5_000,
            5,
            false,
            300.0,
            t5,
        );
        assert!((clock.current_secs(300.0, t5) - 15.0).abs() < 1e-6);
    }

    #[test]
    fn idle_clock_compensates_daemon_snapshot_age_on_mid_interval_open() {
        let t0 = Instant::now();
        let mut clock = IdleClock::new(t0);
        let daemon_ts = 1_700_000_000_000u64;

        // Settings opens 3.4s after daemon published idle=20.0s.
        clock.sync_daemon(20.0, daemon_ts, daemon_ts + 3_400, 5, false, 300.0, t0);
        assert!((clock.current_secs(300.0, t0) - 23.4).abs() < 1e-6);

        // 1.6s later daemon publishes idle=25.0s -> seamless continuity.
        let t1 = t0 + Duration::from_millis(1_600);
        clock.sync_daemon(
            25.0,
            daemon_ts + 5_000,
            daemon_ts + 5_000,
            5,
            false,
            300.0,
            t1,
        );
        assert!((clock.current_secs(300.0, t1) - 25.0).abs() < 1e-6);
    }

    #[test]
    fn idle_clock_snaps_immediately_on_genuine_user_input_reset() {
        let t0 = Instant::now();
        let mut clock = IdleClock::new(t0);
        let base_ms = 1_700_000_000_000u64;

        clock.sync_daemon(40.0, base_ms, base_ms, 5, false, 300.0, t0);
        let t5 = t0 + Duration::from_secs(5);
        // New daemon tick reports idle reset to 0.3s after user moved mouse.
        clock.sync_daemon(0.3, base_ms + 5_000, base_ms + 5_000, 5, false, 300.0, t5);
        assert!((clock.current_secs(300.0, t5) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn idle_clock_freezes_and_resumes_cleanly_across_pause() {
        let t0 = Instant::now();
        let mut clock = IdleClock::new(t0);
        let base_ms = 1_700_000_000_000u64;

        clock.sync_daemon(20.0, base_ms, base_ms, 5, false, 300.0, t0);
        let t2 = t0 + Duration::from_secs(2);
        clock.set_frozen(true, 300.0, t2);
        assert!((clock.current_secs(300.0, t2) - 22.0).abs() < 1e-6);

        // Even 15 seconds later while frozen, idle stays at 22.0s.
        let t17 = t0 + Duration::from_secs(17);
        assert!((clock.current_secs(300.0, t17) - 22.0).abs() < 1e-6);

        // Resuming at t17 does NOT jump +15s forward.
        clock.set_frozen(false, 300.0, t17);
        assert!((clock.current_secs(300.0, t17) - 22.0).abs() < 1e-6);
        let t18 = t17 + Duration::from_secs(1);
        assert!((clock.current_secs(300.0, t18) - 23.0).abs() < 1e-6);
    }

    #[test]
    fn idle_clock_local_mode_never_ticks_backwards_on_minor_jitter() {
        let t0 = Instant::now();
        let mut clock = IdleClock::new(t0);
        clock.sync_local(10.0, false, 300.0, t0);

        let t1 = t0 + Duration::from_secs(1);
        // Simulate minor 250ms scheduling jitter where local probe reads 10.75 instead of 11.0.
        clock.sync_local(10.75, false, 300.0, t1);
        assert!(
            clock.current_secs(300.0, t1) >= 11.0 - 1e-6,
            "minor jitter must never pull idle timer backwards"
        );
    }

    #[test]
    fn collapsing_parent_music_tabs_automatically_collapses_dependent_browsers() {
        let mut expanded = [false; 5];
        // Expand parent and then dependent child
        toggle_filter_expand_state(&mut expanded, FilterField::MusicTabs);
        toggle_filter_expand_state(&mut expanded, FilterField::Browsers);
        toggle_filter_expand_state(&mut expanded, FilterField::ScreenShare);
        assert!(expanded[filter_idx(FilterField::MusicTabs)]);
        assert!(expanded[filter_idx(FilterField::Browsers)]);
        assert!(expanded[filter_idx(FilterField::ScreenShare)]);

        // Collapsing parent collapses dependent child while leaving unrelated filters untouched
        toggle_filter_expand_state(&mut expanded, FilterField::MusicTabs);
        assert!(!expanded[filter_idx(FilterField::MusicTabs)]);
        assert!(!expanded[filter_idx(FilterField::Browsers)]);
        assert!(expanded[filter_idx(FilterField::ScreenShare)]);
    }

    #[test]
    fn navigating_to_dependent_browsers_expands_parent_and_child() {
        let mut expanded = [false; 5];
        expand_filter_state_for_nav(&mut expanded, FilterField::Browsers);
        assert!(expanded[filter_idx(FilterField::MusicTabs)]);
        assert!(expanded[filter_idx(FilterField::Browsers)]);
        assert!(!expanded[filter_idx(FilterField::ScreenShare)]);
    }
}
