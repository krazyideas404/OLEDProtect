// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Core OLEDProtect v4.0 idle monitoring, single-pass exemption evaluation, 3-pass non-blocking
// window sweep engine, and daemon telemetry snapshot publisher.

use crate::config::{AppConfig, clean_process_name, name_in_list, title_matches_any};
use crate::ipc::{self, AUDIO_SUMMARY_CAP, RuntimeState};
use crate::logger;
use crate::platform::{
    self, ActiveAudioSessionInfo, ControllerTracker, ForegroundInfo, TaskbarProbe, WindowItemInfo,
};
use crate::profile::RuntimeProfile;
use std::collections::HashSet;
use std::fs;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone, Default)]
pub struct ActivityReport {
    pub exempt: bool,
    pub reasons: Vec<String>,
    pub visible_windows: Vec<WindowItemInfo>,
    pub active_audio_sessions: Vec<ActiveAudioSessionInfo>,
    pub audio_degraded: bool,
    pub foreground: Option<ForegroundInfo>,
    pub user_notification_state: i32,
    pub execution_state: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskbarWatchdogAction {
    None,
    SoftDismiss { focus_desktop: bool },
    HardRehideCycle { focus_desktop: bool },
}

/// Stateful, pure-logic retroactive taskbar watchdog that detects when Windows 11's auto-hidden
/// taskbar pops back up and stays stuck visible (e.g. from notifications, Explorer glitches, or
/// sleep/wake drift), while respecting active mouse hover, Start Menu/flyouts, and recent clicks.
#[derive(Debug)]
pub(crate) struct TaskbarWatchdog {
    stuck_since: Option<Instant>,
    last_soft_attempt: Option<Instant>,
    last_hard_attempt: Option<Instant>,
    hard_backoff_secs: u64,
}

impl Default for TaskbarWatchdog {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskbarWatchdog {
    const SOFT_COOLDOWN_SECS: f64 = 10.0;
    const IDLE_FLASH_SOFT_COOLDOWN_SECS: f64 = 2.0;
    const ACTIVE_SOFT_DELAY_SECS: f64 = 4.0;
    const IDLE_HARD_DELAY_SECS: f64 = 10.0;
    const ACTIVE_HARD_DELAY_SECS: f64 = 20.0;
    const IDLE_FLYOUT_GRACE_SECS: f64 = 15.0;
    const INITIAL_HARD_BACKOFF_SECS: u64 = 60;
    const MAX_HARD_BACKOFF_SECS: u64 = 300;

    pub(crate) fn new() -> Self {
        Self {
            stuck_since: None,
            last_soft_attempt: None,
            last_hard_attempt: None,
            hard_backoff_secs: Self::INITIAL_HARD_BACKOFF_SECS,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.stuck_since = None;
        self.last_soft_attempt = None;
        self.last_hard_attempt = None;
        self.hard_backoff_secs = Self::INITIAL_HARD_BACKOFF_SECS;
    }

    pub(crate) fn note_sweep_dismiss(&mut self, now: Instant, popped_up: bool) {
        if popped_up {
            self.stuck_since.get_or_insert(now);
            self.last_soft_attempt = Some(now);
        } else {
            self.reset();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn evaluate(
        &mut self,
        now: Instant,
        auto_hide_enabled: bool,
        probe: TaskbarProbe,
        input_idle_secs: f64,
        is_idle_protected: bool,
        is_d3d_fullscreen: bool,
        has_new_flash: bool,
    ) -> TaskbarWatchdogAction {
        if !auto_hide_enabled || !probe.any_popped_up {
            self.reset();
            return TaskbarWatchdogAction::None;
        }

        // Never yank the taskbar away while the pointer is hovering over it.
        if probe.cursor_over_taskbar {
            self.stuck_since = None;
            self.last_soft_attempt = None;
            return TaskbarWatchdogAction::None;
        }

        // Never dismiss an actively-used Start Menu / Search / Quick Settings / Tray flyout.
        if probe.shell_flyout_foreground && !is_idle_protected {
            self.stuck_since = None;
            self.last_soft_attempt = None;
            return TaskbarWatchdogAction::None;
        }

        // Respect recent explicit clicks on the taskbar while the user is active.
        if probe.taskbar_foreground && !is_idle_protected && input_idle_secs < 8.0 {
            self.stuck_since = None;
            self.last_soft_attempt = None;
            return TaskbarWatchdogAction::None;
        }

        let first_seen = *self.stuck_since.get_or_insert(now);
        let stuck_for = now.saturating_duration_since(first_seen).as_secs_f64();

        if probe.shell_flyout_foreground && stuck_for < Self::IDLE_FLYOUT_GRACE_SECS {
            return TaskbarWatchdogAction::None;
        }

        // Stage 2: Verified Explorer auto-hide cycle if Stage 1 already ran and taskbar is STILL stuck.
        let hard_delay = if is_idle_protected {
            Self::IDLE_HARD_DELAY_SECS
        } else {
            Self::ACTIVE_HARD_DELAY_SECS
        };
        if self.last_soft_attempt.is_some() && !is_d3d_fullscreen && stuck_for >= hard_delay {
            let hard_ready = self
                .last_hard_attempt
                .map(|t| {
                    now.saturating_duration_since(t).as_secs_f64() >= self.hard_backoff_secs as f64
                })
                .unwrap_or(true);
            if hard_ready {
                self.last_hard_attempt = Some(now);
                self.last_soft_attempt = Some(now);
                self.hard_backoff_secs = self
                    .hard_backoff_secs
                    .saturating_mul(2)
                    .min(Self::MAX_HARD_BACKOFF_SECS);
                return TaskbarWatchdogAction::HardRehideCycle {
                    focus_desktop: is_idle_protected,
                };
            }
        }

        // Stage 1: Zero-flicker flash clear + ITaskbarList reset + XAML/Explorer dismiss messages.
        let soft_delay = if is_idle_protected {
            0.0
        } else {
            Self::ACTIVE_SOFT_DELAY_SECS
        };
        let soft_cooldown = if is_idle_protected && has_new_flash {
            Self::IDLE_FLASH_SOFT_COOLDOWN_SECS
        } else {
            Self::SOFT_COOLDOWN_SECS
        };
        if stuck_for >= soft_delay {
            let soft_ready = self
                .last_soft_attempt
                .map(|t| now.saturating_duration_since(t).as_secs_f64() >= soft_cooldown)
                .unwrap_or(true);
            if soft_ready {
                self.last_soft_attempt = Some(now);
                return TaskbarWatchdogAction::SoftDismiss {
                    focus_desktop: is_idle_protected,
                };
            }
        }

        TaskbarWatchdogAction::None
    }
}

pub struct MonitorEngine {
    profile: RuntimeProfile,
    config_last_write: Option<SystemTime>,
    pub config: AppConfig,
    controllers: ControllerTracker,
    taskbar_watchdog: TaskbarWatchdog,

    pub last_media_or_gamepad_time: Option<Instant>,
    pub last_minimize_time: Option<Instant>,
    pub has_minimized_current_idle: bool,
    pub is_manual_paused: bool,
    pub paused_until: Option<Instant>,
    pub last_sweep_unix_secs: Option<u64>,
    pub last_sweep_count: usize,
    consecutive_audio_only_ticks: u32,
    action_epoch: u64,
    status_text: String,
    last_audio_summary: String,
    last_audio_degraded: bool,
    last_exempt_active: bool,
}

impl MonitorEngine {
    pub fn new(profile: RuntimeProfile) -> Self {
        let mut engine = Self {
            profile,
            config_last_write: None,
            config: AppConfig::default(),
            controllers: ControllerTracker::new(),
            taskbar_watchdog: TaskbarWatchdog::new(),
            last_media_or_gamepad_time: None,
            last_minimize_time: None,
            has_minimized_current_idle: false,
            is_manual_paused: false,
            paused_until: None,
            last_sweep_unix_secs: None,
            last_sweep_count: 0,
            consecutive_audio_only_ticks: 0,
            action_epoch: 0,
            status_text: "Starting".to_string(),
            last_audio_summary: String::new(),
            last_audio_degraded: false,
            last_exempt_active: false,
        };
        engine.load_config_if_changed();
        engine
    }

    pub fn profile(&self) -> &RuntimeProfile {
        &self.profile
    }

    pub fn status_text(&self) -> &str {
        &self.status_text
    }

    pub fn action_epoch(&self) -> u64 {
        self.action_epoch
    }

    pub fn log(&self, message: &str) {
        logger::log_debug(
            self.profile.debug_cli,
            self.config.log_enabled,
            &self.profile.debug_log_path,
            self.config.max_log_size_kb,
            message,
        );
    }

    pub fn load_config_if_changed(&mut self) -> bool {
        let Ok(meta) = fs::metadata(&self.profile.config_path) else {
            return false;
        };
        let Ok(mtime) = meta.modified() else {
            return false;
        };
        if self.config_last_write == Some(mtime) {
            return false;
        }
        match AppConfig::load_from_file(&self.profile.config_path) {
            Ok(parsed) => {
                self.config = parsed;
                self.config_last_write = Some(mtime);
                true
            }
            Err(err) => {
                self.log(&format!("WARN Failed to parse config: {err}"));
                false
            }
        }
    }

    /// Unconditionally reloads config from disk (used by `WM_OP_RELOAD_CONFIG` IPC so rapid
    /// back-to-back saves within the same filesystem timestamp granularity are never missed).
    pub fn reload_config_now(&mut self) -> bool {
        let mtime = fs::metadata(&self.profile.config_path)
            .ok()
            .and_then(|m| m.modified().ok());
        match AppConfig::load_from_file(&self.profile.config_path) {
            Ok(parsed) => {
                self.config = parsed;
                self.config_last_write = mtime;
                self.action_epoch = self.action_epoch.saturating_add(1);
                true
            }
            Err(err) => {
                self.log(&format!("WARN Failed to reload config: {err}"));
                false
            }
        }
    }

    pub fn pause_for_hours(&mut self, hours: u64) {
        let clamped = hours.clamp(1, 24);
        self.is_manual_paused = true;
        self.paused_until = Some(Instant::now() + Duration::from_secs(clamped * 3600));
        self.action_epoch = self.action_epoch.saturating_add(1);
        self.status_text = format!("Paused ({}m left)", clamped * 60);
        self.log(&format!(
            "INFO User paused protection for {clamped} hour(s)."
        ));
    }

    pub fn resume(&mut self) {
        self.is_manual_paused = false;
        self.paused_until = None;
        self.action_epoch = self.action_epoch.saturating_add(1);
        self.status_text = "Active".to_string();
        self.log("INFO User resumed protection.");
    }

    pub fn reset_controller_backoff(&mut self) {
        self.controllers.reset_backoff();
    }

    pub fn evaluate_activity(&self) -> ActivityReport {
        evaluate_activity_with_config(&self.config)
    }

    /// Executes a 3-pass non-blocking window sweep and records sweep telemetry.
    pub fn run_minimize_sweep(&mut self) -> usize {
        let minimized = minimize_all_apps_with_config(&self.config);
        self.last_sweep_unix_secs = Some(ipc::now_unix_secs());
        self.last_sweep_count = minimized;
        self.action_epoch = self.action_epoch.saturating_add(1);
        self.status_text = if minimized > 0 {
            "Protected (apps minimized)".to_string()
        } else {
            "Protected (desktop clear)".to_string()
        };
        minimized
    }

    /// Captures a lock-free daemon runtime snapshot for Named Shared Memory IPC.
    pub fn snapshot_runtime_state(&self) -> RuntimeState {
        let now_unix = ipc::now_unix_secs();
        let paused_until_unix_secs = if self.is_manual_paused {
            self.paused_until.map(|until| {
                let remaining = until.saturating_duration_since(Instant::now()).as_secs();
                now_unix.saturating_add(remaining)
            })
        } else {
            None
        };

        RuntimeState {
            daemon_pid: std::process::id(),
            is_manual_paused: self.is_manual_paused,
            audio_degraded: self.last_audio_degraded,
            is_exempt_active: self.last_exempt_active,
            taskbar_auto_hide: platform::get_taskbar_auto_hide(),
            paused_until_unix_secs,
            idle_secs: platform::get_input_idle_seconds(),
            os_idle_secs: platform::get_os_last_input_seconds(),
            filtered_phantom_count: platform::get_filtered_phantom_input_count(),
            last_sweep_unix_secs: self.last_sweep_unix_secs,
            last_sweep_count: self.last_sweep_count,
            updated_unix_ms: ipc::now_unix_ms(),
            action_epoch: self.action_epoch,
            status_text: self.status_text.clone(),
            active_audio_summary: self.last_audio_summary.clone(),
        }
    }

    pub fn tick(&mut self) -> String {
        if self.load_config_if_changed() {
            self.action_epoch = self.action_epoch.saturating_add(1);
            self.log(&format!(
                "INFO Reloaded config (idleTimeout={}s, poll={}s)",
                self.config.idle_timeout_seconds, self.config.poll_interval_seconds
            ));
        }

        let now = Instant::now();

        if self.is_manual_paused {
            if let Some(until) = self.paused_until {
                if now >= until {
                    self.is_manual_paused = false;
                    self.paused_until = None;
                    self.action_epoch = self.action_epoch.saturating_add(1);
                    self.log("INFO Pause timer expired; protection resumed.");
                } else {
                    self.taskbar_watchdog.reset();
                    let mins_left = (until - now).as_secs().div_ceil(60);
                    let status = format!("Paused ({mins_left}m left)");
                    self.status_text = status.clone();
                    return status;
                }
            } else {
                self.taskbar_watchdog.reset();
                let status = "Paused".to_string();
                self.status_text = status.clone();
                return status;
            }
        }

        let input_idle = platform::get_input_idle_seconds();

        if self.controllers.has_controller_activity(
            self.config.check_gamepad_input,
            self.config.check_direct_input_controllers,
        ) {
            self.last_media_or_gamepad_time = Some(now);
        }

        if input_idle < f64::from(self.config.poll_interval_seconds.max(3))
            && self.has_minimized_current_idle
        {
            self.has_minimized_current_idle = false;
            self.log("INFO User activity detected; reset idle state.");
        }

        let activity = self.evaluate_activity();
        let is_d3d_fullscreen = activity.user_notification_state == 3;
        self.last_exempt_active = activity.exempt;
        self.last_audio_degraded = activity.audio_degraded;
        self.last_audio_summary = encode_audio_summary(&activity.active_audio_sessions);

        if activity.exempt {
            if should_reset_idle_for_exemption(
                &activity.reasons,
                &mut self.consecutive_audio_only_ticks,
            ) {
                self.last_media_or_gamepad_time = Some(now);
                self.has_minimized_current_idle = false;
            }
            self.enforce_taskbar_autohide(now, input_idle, false, is_d3d_fullscreen);
            let summary = activity
                .reasons
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let status = format!("Exempt ({summary})");
            self.status_text = status.clone();
            return status;
        }
        self.consecutive_audio_only_ticks = 0;

        let media_idle = self
            .last_media_or_gamepad_time
            .map(|t| now.saturating_duration_since(t).as_secs_f64())
            .unwrap_or(f64::MAX);

        let effective_idle = input_idle.min(media_idle);
        let timeout_f = f64::from(self.config.idle_timeout_seconds);

        if effective_idle >= timeout_f {
            let since_min = self
                .last_minimize_time
                .map(|t| now.saturating_duration_since(t).as_secs_f64())
                .unwrap_or(f64::MAX);

            if !self.has_minimized_current_idle
                || since_min >= f64::from(self.config.recheck_minimize_cooldown_seconds)
            {
                let minimized = self.run_minimize_sweep();
                self.last_minimize_time = Some(now);
                self.has_minimized_current_idle = true;
                let auto_hide = platform::get_taskbar_auto_hide();
                self.taskbar_watchdog
                    .note_sweep_dismiss(now, auto_hide && platform::is_taskbar_popped_up());
                if minimized > 0 {
                    self.log(&format!(
                        "INFO Idle for {effective_idle:.0}s -> minimized {minimized} window(s) and cleared taskbar alerts."
                    ));
                    self.status_text = "Protected (apps minimized)".to_string();
                    return self.status_text.clone();
                }
                self.status_text = "Protected (desktop clear)".to_string();
                return self.status_text.clone();
            }
            self.enforce_taskbar_autohide(now, input_idle, true, is_d3d_fullscreen);
            self.status_text = "Protected (apps minimized)".to_string();
            return self.status_text.clone();
        }

        self.enforce_taskbar_autohide(now, input_idle, false, is_d3d_fullscreen);
        let status = format!(
            "Active (idle {effective_idle:.0}s / {}s)",
            self.config.idle_timeout_seconds
        );
        self.status_text = status.clone();
        status
    }

    /// Proactively clears a flashing orange taskbar button (e.g. Steam/Discord message) that
    /// popped up the auto-hidden taskbar while OLEDProtect is already in Guarding (idle-protected)
    /// state, without waiting for the next poll tick or window re-minimize cooldown.
    pub fn handle_shell_flash_check(&mut self) {
        if self.is_manual_paused || !self.has_minimized_current_idle || self.last_exempt_active {
            return;
        }
        let input_idle = platform::get_input_idle_seconds();
        if input_idle < f64::from(self.config.poll_interval_seconds.max(3)) {
            return;
        }
        let is_d3d_fullscreen =
            self.config.check_d3d_fullscreen && platform::get_user_notification_state() == 3;
        self.enforce_taskbar_autohide(Instant::now(), input_idle, true, is_d3d_fullscreen);
    }

    fn enforce_taskbar_autohide(
        &mut self,
        now: Instant,
        input_idle_secs: f64,
        is_idle_protected: bool,
        is_d3d_fullscreen: bool,
    ) {
        let auto_hide_enabled = platform::get_taskbar_auto_hide();
        if !auto_hide_enabled {
            self.taskbar_watchdog.reset();
            return;
        }
        let probe = platform::probe_taskbar();
        let has_new_flash = platform::has_tracked_flashing_hwnds();
        match self.taskbar_watchdog.evaluate(
            now,
            auto_hide_enabled,
            probe,
            input_idle_secs,
            is_idle_protected,
            is_d3d_fullscreen,
            has_new_flash,
        ) {
            TaskbarWatchdogAction::None => {}
            TaskbarWatchdogAction::SoftDismiss { focus_desktop } => {
                platform::dismiss_popped_up_taskbar(focus_desktop);
                self.log(if is_idle_protected {
                    "INFO Taskbar popped up while idle; cleared orange attention badges and dismissed taskbar."
                } else {
                    "INFO Taskbar stayed popped up without hover; cleared flashes and dismissed taskbar."
                });
            }
            TaskbarWatchdogAction::HardRehideCycle { focus_desktop } => {
                platform::force_rehide_stuck_taskbar(focus_desktop);
                self.log(
                    "INFO Taskbar remained stuck popped up after soft dismiss; reset taskbar tabs and cycled Explorer auto-hide state.",
                );
            }
        }
    }

    pub fn print_dry_diagnostics(&mut self) {
        let input_idle = platform::get_input_idle_seconds();
        let controller = self.controllers.has_controller_activity(
            self.config.check_gamepad_input,
            self.config.check_direct_input_controllers,
        );
        let report = self.evaluate_activity();
        let taskbar_auto_hide = platform::get_taskbar_auto_hide();
        let taskbar_probe = platform::probe_taskbar();

        println!(
            "=== {} v{} Diagnostics (Dry Run) ===",
            self.profile.window_title(),
            crate::profile::APP_VERSION
        );
        println!(
            "Mode               : {}",
            if self.profile.is_portable() {
                "Portable (Zero OS Footprint)"
            } else {
                "Installed"
            }
        );
        println!(
            "Config File        : {}",
            self.profile.config_path.display()
        );
        println!(
            "Idle Timeout       : {}s ({:.1} min)",
            self.config.idle_timeout_seconds,
            f64::from(self.config.idle_timeout_seconds) / 60.0
        );
        if self.profile.allow_os_integration() {
            let startup_enabled = crate::installer::is_startup_enabled();
            println!(
                "Start with Windows : {}",
                if startup_enabled {
                    "Enabled (ON)"
                } else {
                    "Disabled (OFF)"
                }
            );
        }
        println!(
            "Taskbar Auto-Hide  : {}",
            if taskbar_auto_hide {
                "Enabled (ON)"
            } else {
                "Disabled (OFF)"
            }
        );
        println!(
            "Taskbar Popped Up  : {} (cursor_over={}, flyout={}, taskbar_fg={})",
            taskbar_probe.any_popped_up,
            taskbar_probe.cursor_over_taskbar,
            taskbar_probe.shell_flyout_foreground,
            taskbar_probe.taskbar_foreground
        );
        println!("Current Input Idle : {input_idle:.1}s");
        println!(
            "Idle Tracker Mode  : {}",
            if platform::is_raw_input_tracker_active() {
                "Win32 Raw Input (phantom/jitter filtered)"
            } else {
                "OS GetLastInputInfo (one-shot dry-run; daemon uses filtered Raw Input)"
            }
        );
        println!("Controller Active  : {controller}");
        println!("Audio Degraded     : {}", report.audio_degraded);
        println!(
            "Active Audio Apps  : {}",
            report
                .active_audio_sessions
                .iter()
                .filter(|s| !s.is_system_sounds && s.peak > 0.0)
                .count()
        );
        println!("Exempt Active      : {}", report.exempt);
        if !report.reasons.is_empty() {
            println!("  Reasons          : {}", report.reasons.join(", "));
        }
        println!(
            "Notification State : {} (3=D3D Fullscreen)",
            report.user_notification_state
        );
        if let Some(ref fg) = report.foreground {
            println!(
                "Foreground Window  : {} | Fullscreen={} | Title='{}'",
                fg.process_name, fg.is_fullscreen, fg.title
            );
        }
        println!("Visible App Windows: {}", report.visible_windows.len());
        for w in report.visible_windows.iter().take(10) {
            println!("  - [{}] {}", w.process_name, w.title);
        }
        if report.visible_windows.len() > 10 {
            println!("  ... and {} more", report.visible_windows.len() - 10);
        }

        let would_minimize = input_idle >= f64::from(self.config.idle_timeout_seconds)
            && !report.exempt
            && !report.visible_windows.is_empty();
        println!("Would Minimize Now : {would_minimize}");
    }
}

fn encode_audio_summary(sessions: &[ActiveAudioSessionInfo]) -> String {
    let mut out = String::new();
    for s in sessions {
        if s.is_system_sounds || s.peak <= 0.0 {
            continue;
        }
        let clean_name: String = s
            .process_name
            .chars()
            .filter(|c| *c != '\t' && *c != '\n' && *c != '\r')
            .collect();
        if clean_name.is_empty() {
            continue;
        }
        let line = format!("{clean_name}\t{:.4}", s.peak);
        let needed = if out.is_empty() {
            line.len()
        } else {
            line.len() + 1
        };
        if out.len() + needed > AUDIO_SUMMARY_CAP {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&line);
    }
    out
}

fn parse_audio_summary(summary: &str) -> Vec<ActiveAudioSessionInfo> {
    let mut sessions = Vec::new();
    for line in summary.lines() {
        let Some((name, peak_str)) = line.split_once('\t') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let peak = peak_str.trim().parse::<f32>().unwrap_or(0.0);
        if peak.is_finite() && peak > 0.0 {
            sessions.push(ActiveAudioSessionInfo {
                process_id: 0,
                process_name: name.to_string(),
                peak,
                is_system_sounds: false,
            });
        }
    }
    sessions
}

fn evaluate_activity_inner(
    cfg: &AppConfig,
    active_audio_sessions: Vec<ActiveAudioSessionInfo>,
    audio_degraded: bool,
) -> ActivityReport {
    let visible_windows = platform::get_visible_app_windows();
    let never_block = &cfg.never_block_processes;
    let mut reasons = Vec::new();
    let mut running_procs: Option<HashSet<String>> = None;

    // 1. Audible playback from visible non-music, non-blocked apps
    if cfg.check_audio_playback {
        for s in &active_audio_sessions {
            if s.is_system_sounds {
                continue;
            }
            if f64::from(s.peak) < cfg.audio_peak_threshold {
                continue;
            }
            if name_in_list(&s.process_name, never_block) {
                continue;
            }
            if name_in_list(&s.process_name, &cfg.ignore_audio_from_processes) {
                continue;
            }

            let proc_windows: Vec<&WindowItemInfo> = visible_windows
                .iter()
                .filter(|w| w.process_name.eq_ignore_ascii_case(&s.process_name))
                .collect();

            if cfg.require_visible_window_for_audio && proc_windows.is_empty() {
                continue;
            }

            if name_in_list(&s.process_name, &cfg.browser_processes) && !proc_windows.is_empty() {
                let has_non_music = proc_windows.iter().any(|w| {
                    !title_matches_any(&w.title, &cfg.ignore_music_browser_title_patterns)
                });
                if !has_non_music {
                    continue;
                }
            }

            reasons.push(format!("Audio({}:{:.3})", s.process_name, s.peak));
        }
    }

    // 2. Fullscreen Direct3D (games) / optional Presentation Mode
    let user_notification_state = platform::get_user_notification_state();
    if cfg.check_d3d_fullscreen && user_notification_state == 3 {
        reasons.push("D3DFullscreen".to_string());
    }
    if cfg.check_presentation_mode && user_notification_state == 4 {
        reasons.push("PresentationMode".to_string());
    }

    // 3. Active Webcam & Microphone (calls / meetings; ignores never-block & mic utilities)
    if cfg.check_webcam_active {
        for c in platform::get_active_consent_store_apps("webcam", never_block, &mut running_procs)
        {
            reasons.push(format!("Webcam({c})"));
        }
    }
    if cfg.check_microphone_active {
        let mut mic_ignore = cfg.ignore_microphone_from_processes.clone();
        mic_ignore.extend(never_block.iter().cloned());
        for m in
            platform::get_active_consent_store_apps("microphone", &mic_ignore, &mut running_procs)
        {
            reasons.push(format!("Mic({m})"));
        }
    }

    // 4. Screen Recording / Window Sharing
    if cfg.check_screen_recording_and_sharing {
        if !cfg.capture_recording_processes.is_empty() {
            if running_procs.is_none() {
                running_procs = Some(platform::get_running_process_names());
            }
            if let Some(ref set) = running_procs {
                for proc_name in &cfg.capture_recording_processes {
                    let clean = clean_process_name(proc_name);
                    if clean.is_empty() || name_in_list(&clean, never_block) {
                        continue;
                    }
                    if set.contains(&clean.to_lowercase()) {
                        reasons.push(format!("Recording({clean})"));
                    }
                }
            }
        }
        if platform::find_visible_window_title_matching(&cfg.screen_share_window_title_patterns)
            .is_some()
        {
            reasons.push("ScreenShare".to_string());
        }
    }

    // 5. Optional explicit foreground exemptions
    let foreground = platform::get_foreground_window_info();
    if let Some(ref fg) = foreground
        && !name_in_list(&fg.process_name, never_block)
    {
        if name_in_list(&fg.process_name, &cfg.exempt_foreground_processes) {
            reasons.push(format!("ExemptFg({})", fg.process_name));
        } else if cfg.exempt_fullscreen_video_players_when_silent
            && fg.is_fullscreen
            && name_in_list(&fg.process_name, &cfg.video_player_processes)
        {
            reasons.push(format!("FullscreenVideo({})", fg.process_name));
        }
    }

    // 6. Optional ES_DISPLAY_REQUIRED check (off by default)
    let execution_state = platform::get_system_execution_state();
    if cfg.check_display_required && (execution_state & 0x2) != 0 {
        reasons.push("DisplayRequired".to_string());
    }

    ActivityReport {
        exempt: !reasons.is_empty(),
        reasons,
        visible_windows,
        active_audio_sessions,
        audio_degraded,
        foreground,
        user_notification_state,
        execution_state,
    }
}

/// Evaluates all OLED protection exemptions with a single WASAPI query pass.
pub fn evaluate_activity_with_config(cfg: &AppConfig) -> ActivityReport {
    let active_audio_sessions = platform::get_active_audio_sessions();
    let audio_degraded = platform::is_audio_degraded();
    evaluate_activity_inner(cfg, active_audio_sessions, audio_degraded)
}

/// Evaluates activity reusing the daemon's shared-memory audio summary so the Settings UI
/// does not duplicate WASAPI polling while connected to the running daemon.
pub fn evaluate_activity_from_daemon(
    cfg: &AppConfig,
    daemon_state: &RuntimeState,
) -> ActivityReport {
    let active_audio_sessions = parse_audio_summary(&daemon_state.active_audio_summary);
    evaluate_activity_inner(cfg, active_audio_sessions, daemon_state.audio_degraded)
}

/// Returns `true` if active exemptions should reset `last_media_or_gamepad_time`.
/// Brief single-poll notification chimes defer minimization for one poll without wiping out
/// a multi-minute idle countdown; sustained audio (2+ consecutive polls) or any non-audio
/// exemption resets immediately.
fn should_reset_idle_for_exemption(
    reasons: &[String],
    consecutive_audio_only_ticks: &mut u32,
) -> bool {
    if reasons.is_empty() {
        *consecutive_audio_only_ticks = 0;
        return false;
    }
    let audio_only = reasons.iter().all(|r| r.starts_with("Audio("));
    if audio_only {
        *consecutive_audio_only_ticks = consecutive_audio_only_ticks.saturating_add(1);
        *consecutive_audio_only_ticks >= 2
    } else {
        *consecutive_audio_only_ticks = 0;
        true
    }
}

/// Non-blocking 3-pass window sweep:
/// - Pass 1: `Win+M` (when no `never_minimize_processes`) or per-window `SW_MINIMIZE`
/// - Wait 150ms -> Pass 2: `SW_SHOWMINNOACTIVE` for surviving targets (with PID verification)
/// - Wait 120ms -> Pass 3: `SW_FORCEMINIMIZE` only for still-visible survivors
/// - Always clears taskbar attention flashes and dismisses taskbar focus cleanly.
pub fn minimize_all_apps_with_config(cfg: &AppConfig) -> usize {
    let visible = platform::get_visible_app_windows();
    let targets: Vec<WindowItemInfo> = visible
        .into_iter()
        .filter(|w| !name_in_list(&w.process_name, &cfg.never_minimize_processes))
        .collect();

    let mut count = 0usize;
    if !targets.is_empty() {
        // Pass 1: standard minimize
        if cfg.never_minimize_processes.is_empty() {
            if platform::send_win_m() {
                count = targets.len();
            }
        } else {
            for w in &targets {
                if platform::minimize_window(w.handle, w.process_id) {
                    count += 1;
                }
            }
        }

        thread::sleep(Duration::from_millis(150));

        // Pass 2: SW_SHOWMINNOACTIVE for surviving frameless/custom-chrome windows
        let pass2_survivors: Vec<WindowItemInfo> = platform::get_visible_app_windows()
            .into_iter()
            .filter(|w| !name_in_list(&w.process_name, &cfg.never_minimize_processes))
            .collect();
        for w in &pass2_survivors {
            if platform::is_window_still_matching(w.handle, w.process_id) {
                let _ = platform::minimize_window_no_activate(w.handle, w.process_id);
                if count == 0 {
                    count += 1;
                }
            }
        }

        // Pass 3: SW_FORCEMINIMIZE strictly for windows still visible after Pass 2
        if !pass2_survivors.is_empty() {
            thread::sleep(Duration::from_millis(120));
            let pass3_survivors: Vec<WindowItemInfo> = platform::get_visible_app_windows()
                .into_iter()
                .filter(|w| !name_in_list(&w.process_name, &cfg.never_minimize_processes))
                .collect();
            for w in &pass3_survivors {
                if platform::is_window_still_matching(w.handle, w.process_id) {
                    let _ = platform::force_minimize_window(w.handle, w.process_id);
                }
            }
        }
    }

    platform::clear_taskbar_flashes_and_dismiss();
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{AppMode, RuntimeProfile};

    #[test]
    fn brief_notification_chime_does_not_reset_idle_timer() {
        let mut streak = 0u32;
        let chime = vec!["Audio(steamwebhelper:0.080)".to_string()];
        assert!(!should_reset_idle_for_exemption(&chime, &mut streak));
        assert_eq!(streak, 1);

        assert!(!should_reset_idle_for_exemption(&[], &mut streak));
        assert_eq!(streak, 0);

        let video = vec!["Audio(chrome:0.150)".to_string()];
        assert!(!should_reset_idle_for_exemption(&video, &mut streak));
        assert!(should_reset_idle_for_exemption(&video, &mut streak));
        assert_eq!(streak, 2);
    }

    #[test]
    fn non_audio_exemptions_reset_idle_immediately() {
        let mut streak = 0u32;
        let game = vec!["D3DFullscreen".to_string()];
        assert!(should_reset_idle_for_exemption(&game, &mut streak));
        assert_eq!(streak, 0);

        let mixed = vec![
            "Audio(obs64:0.050)".to_string(),
            "Recording(obs64)".to_string(),
        ];
        assert!(should_reset_idle_for_exemption(&mixed, &mut streak));
        assert_eq!(streak, 0);
    }

    #[test]
    fn daemon_audio_summary_roundtrips_and_evaluates_without_wasapi() {
        let sessions = vec![
            ActiveAudioSessionInfo {
                process_id: 100,
                process_name: "vlc".to_string(),
                peak: 0.42,
                is_system_sounds: false,
            },
            ActiveAudioSessionInfo {
                process_id: 200,
                process_name: "System".to_string(),
                peak: 0.1,
                is_system_sounds: true,
            },
        ];
        let encoded = encode_audio_summary(&sessions);
        assert_eq!(encoded, "vlc\t0.4200");

        let cfg = AppConfig {
            require_visible_window_for_audio: false,
            ..AppConfig::default()
        };
        let state = RuntimeState {
            active_audio_summary: encoded,
            audio_degraded: true,
            ..RuntimeState::default()
        };
        let report = evaluate_activity_from_daemon(&cfg, &state);
        assert!(report.audio_degraded);
        assert_eq!(report.active_audio_sessions.len(), 1);
        assert_eq!(report.active_audio_sessions[0].process_name, "vlc");
        assert!(report.exempt);
        assert!(report.reasons.iter().any(|r| r.starts_with("Audio(vlc:")));
    }

    #[test]
    fn snapshot_runtime_state_tracks_action_epoch_and_zero_log_default() {
        let dir = std::env::temp_dir().join(format!(
            "oledprotect_eng_test_{}_{}",
            std::process::id(),
            ipc::now_unix_ms()
        ));
        let mut profile =
            RuntimeProfile::resolve(AppMode::Portable, Some(dir.join("config.json")), false);
        profile.debug_log_path = dir.join("oledprotect-debug.log");

        let mut engine = MonitorEngine::new(profile.clone());
        let initial = engine.snapshot_runtime_state();
        assert_eq!(initial.daemon_pid, std::process::id());
        assert!(!initial.is_manual_paused);
        assert_eq!(initial.action_epoch, 0);

        engine.pause_for_hours(1);
        let paused = engine.snapshot_runtime_state();
        assert!(paused.is_manual_paused);
        assert!(paused.paused_until_unix_secs.is_some());
        assert_eq!(paused.action_epoch, 1);

        engine.resume();
        let resumed = engine.snapshot_runtime_state();
        assert!(!resumed.is_manual_paused);
        assert_eq!(resumed.action_epoch, 2);

        // Zero-log-by-default: pausing/resuming must never create debug log or dir.
        assert!(!profile.debug_log_path.exists());
        assert!(!dir.exists());
    }

    #[test]
    fn taskbar_watchdog_active_waits_soft_then_escalates_and_resets_when_hidden() {
        let mut wd = TaskbarWatchdog::new();
        let t0 = Instant::now();
        let stuck = TaskbarProbe {
            any_popped_up: true,
            cursor_over_taskbar: false,
            shell_flyout_foreground: false,
            taskbar_foreground: false,
        };
        let hidden = TaskbarProbe::default();

        // First sighting while active waits for Windows' own hide animation (4s grace).
        assert_eq!(
            wd.evaluate(t0, true, stuck, 10.0, false, false, false),
            TaskbarWatchdogAction::None
        );
        // After 5s continuously stuck with cursor away -> Stage 1 SoftDismiss (no focus steal).
        assert_eq!(
            wd.evaluate(
                t0 + Duration::from_secs(5),
                true,
                stuck,
                15.0,
                false,
                false,
                false
            ),
            TaskbarWatchdogAction::SoftDismiss {
                focus_desktop: false
            }
        );
        // Within 10s cooldown -> None.
        assert_eq!(
            wd.evaluate(
                t0 + Duration::from_secs(10),
                true,
                stuck,
                20.0,
                false,
                false,
                false
            ),
            TaskbarWatchdogAction::None
        );
        // Still stuck at 21s -> Stage 2 HardRehideCycle (Explorer state-machine reset).
        assert_eq!(
            wd.evaluate(
                t0 + Duration::from_secs(21),
                true,
                stuck,
                31.0,
                false,
                false,
                false
            ),
            TaskbarWatchdogAction::HardRehideCycle {
                focus_desktop: false
            }
        );
        // Backoff prevents rapid re-cycling; next tick at 35s falls back to SoftDismiss only.
        assert_eq!(
            wd.evaluate(
                t0 + Duration::from_secs(35),
                true,
                stuck,
                45.0,
                false,
                false,
                false
            ),
            TaskbarWatchdogAction::SoftDismiss {
                focus_desktop: false
            }
        );
        // Once taskbar hides, watchdog resets backoff completely.
        assert_eq!(
            wd.evaluate(
                t0 + Duration::from_secs(40),
                true,
                hidden,
                50.0,
                false,
                false,
                false
            ),
            TaskbarWatchdogAction::None
        );
        assert_eq!(
            wd.hard_backoff_secs,
            TaskbarWatchdog::INITIAL_HARD_BACKOFF_SECS
        );
    }

    #[test]
    fn taskbar_watchdog_idle_dismisses_immediately_and_escalates_after_10s() {
        let mut wd = TaskbarWatchdog::new();
        let t0 = Instant::now();
        let stuck = TaskbarProbe {
            any_popped_up: true,
            cursor_over_taskbar: false,
            shell_flyout_foreground: false,
            taskbar_foreground: false,
        };

        // Idle-protected triggers Stage 1 immediately with desktop focus.
        assert_eq!(
            wd.evaluate(t0, true, stuck, 300.0, true, false, false),
            TaskbarWatchdogAction::SoftDismiss {
                focus_desktop: true
            }
        );
        // New HSHELL_FLASH arriving 3s later while idle-protected fast-tracks SoftDismiss
        // instead of waiting for the full 10s cooldown.
        assert_eq!(
            wd.evaluate(
                t0 + Duration::from_secs(3),
                true,
                stuck,
                303.0,
                true,
                false,
                true
            ),
            TaskbarWatchdogAction::SoftDismiss {
                focus_desktop: true
            }
        );
        // If Explorer stayed stuck 11s after first detection -> Stage 2 HardRehideCycle.
        assert_eq!(
            wd.evaluate(
                t0 + Duration::from_secs(11),
                true,
                stuck,
                311.0,
                true,
                false,
                false
            ),
            TaskbarWatchdogAction::HardRehideCycle {
                focus_desktop: true
            }
        );
    }

    #[test]
    fn taskbar_watchdog_respects_hover_flyout_recent_click_and_d3d_fullscreen() {
        let mut wd = TaskbarWatchdog::new();
        let t0 = Instant::now();

        let hovered = TaskbarProbe {
            any_popped_up: true,
            cursor_over_taskbar: true,
            shell_flyout_foreground: false,
            taskbar_foreground: false,
        };
        assert_eq!(
            wd.evaluate(t0, true, hovered, 300.0, true, false, true),
            TaskbarWatchdogAction::None
        );

        let start_open = TaskbarProbe {
            any_popped_up: true,
            cursor_over_taskbar: false,
            shell_flyout_foreground: true,
            taskbar_foreground: false,
        };
        assert_eq!(
            wd.evaluate(t0, true, start_open, 10.0, false, false, false),
            TaskbarWatchdogAction::None
        );

        let clicked_tb = TaskbarProbe {
            any_popped_up: true,
            cursor_over_taskbar: false,
            shell_flyout_foreground: false,
            taskbar_foreground: true,
        };
        assert_eq!(
            wd.evaluate(t0, true, clicked_tb, 3.0, false, false, false),
            TaskbarWatchdogAction::None
        );

        // D3D fullscreen game: allows non-disruptive SoftDismiss, never runs HardRehideCycle.
        let stuck = TaskbarProbe {
            any_popped_up: true,
            cursor_over_taskbar: false,
            shell_flyout_foreground: false,
            taskbar_foreground: false,
        };
        assert_eq!(
            wd.evaluate(t0, true, stuck, 10.0, false, true, false),
            TaskbarWatchdogAction::None
        );
        assert_eq!(
            wd.evaluate(
                t0 + Duration::from_secs(5),
                true,
                stuck,
                15.0,
                false,
                true,
                false
            ),
            TaskbarWatchdogAction::SoftDismiss {
                focus_desktop: false
            }
        );
        assert_eq!(
            wd.evaluate(
                t0 + Duration::from_secs(25),
                true,
                stuck,
                35.0,
                false,
                true,
                false
            ),
            TaskbarWatchdogAction::SoftDismiss {
                focus_desktop: false
            }
        );
    }
}
