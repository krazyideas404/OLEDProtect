// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Core OLEDProtect v4.0 idle monitoring, single-pass exemption evaluation, 3-pass non-blocking
// window sweep engine, and daemon telemetry snapshot publisher.

use crate::config::{AppConfig, clean_process_name, name_in_list, title_matches_any};
use crate::ipc::{self, AUDIO_SUMMARY_CAP, RuntimeState};
use crate::logger;
use crate::platform::{
    self, ActiveAudioSessionInfo, ControllerTracker, ForegroundInfo, WindowItemInfo,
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
pub(crate) enum QuietGuardPhase {
    /// User was recently active within `activity_buffer_seconds`; zero audio or exemption checks.
    ActiveBuffer,
    /// Confirmed sustained exemption (video/game/call); stay quiet until the re-buffer expires.
    ExemptionQuiet,
    /// Past the activity buffer; counting down toward `idle_timeout_seconds` with zero audio checks.
    Countdown { elapsed_secs: u32 },
    /// Countdown reached `idle_timeout_seconds`; run one exemption check and either arm quiet
    /// exemption re-buffer or minimize windows and enter idle guarding.
    EvaluateThreshold,
    /// Already in idle-protected Guarding state; stay silent with zero audio checks.
    IdleProtectedSilent,
    /// Already in idle-protected Guarding state and `idle_taskbar_check_seconds` elapsed; check
    /// for orange flashing taskbar alerts or popped-up windows without probing audio.
    IdleProtectedTaskbarCheck,
}

/// Pure phase classifier for the quiet 3-phase OLED protection lifecycle.
#[allow(clippy::too_many_arguments)]
pub(crate) fn classify_quiet_guard_phase(
    now: Instant,
    effective_idle_secs: f64,
    buffer_secs: u32,
    timeout_secs: u32,
    idle_taskbar_check_secs: u32,
    has_minimized_current_idle: bool,
    last_idle_taskbar_check: Option<Instant>,
    exemption_quiet_until: Option<Instant>,
) -> QuietGuardPhase {
    if has_minimized_current_idle {
        let check_due = last_idle_taskbar_check
            .map(|t| {
                now.saturating_duration_since(t).as_secs_f64()
                    >= f64::from(idle_taskbar_check_secs.max(60))
            })
            .unwrap_or(true);
        return if check_due {
            QuietGuardPhase::IdleProtectedTaskbarCheck
        } else {
            QuietGuardPhase::IdleProtectedSilent
        };
    }

    if let Some(until) = exemption_quiet_until
        && now < until
    {
        return QuietGuardPhase::ExemptionQuiet;
    }

    let buffer_f = f64::from(buffer_secs);
    if buffer_secs > 0 && effective_idle_secs < buffer_f {
        return QuietGuardPhase::ActiveBuffer;
    }

    let countdown_secs = (effective_idle_secs - buffer_f).max(0.0);
    if countdown_secs >= f64::from(timeout_secs.max(10)) {
        QuietGuardPhase::EvaluateThreshold
    } else {
        QuietGuardPhase::Countdown {
            elapsed_secs: countdown_secs.floor() as u32,
        }
    }
}

/// Returns `true` if genuine mouse/keyboard input occurred at any point while the daemon was
/// sleeping in idle-protected state (even if the user returned briefly and walked away again
/// before the 15-minute wakeup).
pub(crate) fn did_user_return_while_protected(
    now: Instant,
    input_idle_secs: f64,
    reset_threshold_secs: f64,
    protected_since: Option<Instant>,
) -> bool {
    if input_idle_secs < reset_threshold_secs {
        return true;
    }
    if let Some(since) = protected_since {
        let elapsed_since_protected = now.saturating_duration_since(since).as_secs_f64();
        return input_idle_secs + 2.0 < elapsed_since_protected;
    }
    false
}

/// Computes how long the daemon worker thread should sleep before its next tick so the daemon
/// genuinely sleeps through Activity Buffer, Exemption Quiet, and Idle Protected intervals
/// instead of waking every `poll_interval_seconds`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_quiet_sleep_duration(
    now: Instant,
    is_manual_paused: bool,
    paused_until: Option<Instant>,
    phase: QuietGuardPhase,
    effective_idle_secs: f64,
    buffer_secs: u32,
    poll_interval_secs: u32,
    idle_taskbar_check_secs: u32,
    last_idle_taskbar_check: Option<Instant>,
    exemption_quiet_until: Option<Instant>,
) -> Duration {
    let poll = Duration::from_secs(u64::from(poll_interval_secs.max(1)));

    if is_manual_paused {
        return paused_until
            .map(|until| {
                until
                    .saturating_duration_since(now)
                    .clamp(Duration::from_secs(1), Duration::from_secs(60))
            })
            .unwrap_or(Duration::from_secs(60));
    }

    match phase {
        QuietGuardPhase::ActiveBuffer => {
            let remaining = (f64::from(buffer_secs) - effective_idle_secs)
                .ceil()
                .max(1.0) as u64;
            Duration::from_secs(remaining)
        }
        QuietGuardPhase::ExemptionQuiet => exemption_quiet_until
            .map(|until| {
                until
                    .saturating_duration_since(now)
                    .max(Duration::from_secs(1))
            })
            .unwrap_or(poll),
        QuietGuardPhase::IdleProtectedSilent | QuietGuardPhase::IdleProtectedTaskbarCheck => {
            let interval = f64::from(idle_taskbar_check_secs.max(60));
            let elapsed = last_idle_taskbar_check
                .map(|t| now.saturating_duration_since(t).as_secs_f64())
                .unwrap_or(0.0);
            let remaining = (interval - elapsed).ceil().max(1.0) as u64;
            Duration::from_secs(remaining)
        }
        QuietGuardPhase::Countdown { .. } | QuietGuardPhase::EvaluateThreshold => poll,
    }
}

pub struct MonitorEngine {
    profile: RuntimeProfile,
    config_last_write: Option<SystemTime>,
    pub config: AppConfig,
    controllers: ControllerTracker,

    pub last_media_or_gamepad_time: Option<Instant>,
    pub last_minimize_time: Option<Instant>,
    pub has_minimized_current_idle: bool,
    pub is_manual_paused: bool,
    pub paused_until: Option<Instant>,
    pub last_sweep_unix_secs: Option<u64>,
    pub last_sweep_count: usize,
    protected_since: Option<Instant>,
    last_idle_taskbar_check: Option<Instant>,
    exemption_quiet_until: Option<Instant>,
    last_phase: QuietGuardPhase,
    last_effective_idle: f64,
    consecutive_audio_only_ticks: u32,
    action_epoch: u64,
    status_text: String,
    last_exempt_summary: String,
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
            last_media_or_gamepad_time: None,
            last_minimize_time: None,
            has_minimized_current_idle: false,
            is_manual_paused: false,
            paused_until: None,
            last_sweep_unix_secs: None,
            last_sweep_count: 0,
            protected_since: None,
            last_idle_taskbar_check: None,
            exemption_quiet_until: None,
            last_phase: QuietGuardPhase::ActiveBuffer,
            last_effective_idle: 0.0,
            consecutive_audio_only_ticks: 0,
            action_epoch: 0,
            status_text: "Starting".to_string(),
            last_exempt_summary: String::new(),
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

    /// Dynamic sleep duration for `engine_worker_loop`: sleeps straight through quiet Activity
    /// Buffer, Exemption Quiet, and Idle Protected windows instead of waking every 5 seconds.
    pub fn next_sleep_duration(&self) -> Duration {
        compute_quiet_sleep_duration(
            Instant::now(),
            self.is_manual_paused,
            self.paused_until,
            self.last_phase,
            self.last_effective_idle,
            self.config.activity_buffer_seconds,
            self.config.poll_interval_seconds,
            self.config.idle_taskbar_check_seconds,
            self.last_idle_taskbar_check,
            self.exemption_quiet_until,
        )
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
                self.exemption_quiet_until = None;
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
                self.exemption_quiet_until = None;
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
        self.exemption_quiet_until = None;
        self.last_exempt_active = false;
        self.action_epoch = self.action_epoch.saturating_add(1);
        self.status_text = format!("Paused ({}m left)", clamped * 60);
        self.log(&format!(
            "INFO User paused protection for {clamped} hour(s)."
        ));
    }

    pub fn resume(&mut self) {
        self.is_manual_paused = false;
        self.paused_until = None;
        self.exemption_quiet_until = None;
        self.last_exempt_active = false;
        if !self.has_minimized_current_idle {
            self.protected_since = None;
            self.last_idle_taskbar_check = None;
        }
        self.action_epoch = self.action_epoch.saturating_add(1);
        self.status_text = "Standby (quiet buffer)".to_string();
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

    fn reset_active_usage_state(&mut self) {
        self.exemption_quiet_until = None;
        self.last_exempt_active = false;
        self.last_exempt_summary.clear();
        self.last_audio_summary.clear();
        self.last_audio_degraded = false;
        self.consecutive_audio_only_ticks = 0;
        if self.has_minimized_current_idle {
            self.has_minimized_current_idle = false;
            self.protected_since = None;
            self.last_idle_taskbar_check = None;
            self.log("INFO User activity detected; reset idle state.");
        }
    }

    pub fn tick(&mut self) -> String {
        if self.load_config_if_changed() {
            self.action_epoch = self.action_epoch.saturating_add(1);
            self.log(&format!(
                "INFO Reloaded config (buffer={}s, idleTimeout={}s, idleCheck={}s, poll={}s)",
                self.config.activity_buffer_seconds,
                self.config.idle_timeout_seconds,
                self.config.idle_taskbar_check_seconds,
                self.config.poll_interval_seconds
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
                    let mins_left = (until - now).as_secs().div_ceil(60);
                    let status = format!("Paused ({mins_left}m left)");
                    self.status_text = status.clone();
                    return status;
                }
            } else {
                let status = "Paused".to_string();
                self.status_text = status.clone();
                return status;
            }
        }

        let input_idle = platform::get_input_idle_seconds();
        let reset_threshold = f64::from(self.config.poll_interval_seconds.max(3));

        // Detect genuine mouse/keyboard activity either right now OR at any point since we
        // entered idle-protected sleep (so returning briefly during a 15-min sleep always resets
        // idle state cleanly before any periodic taskbar sweep runs).
        let user_returned = if self.has_minimized_current_idle {
            did_user_return_while_protected(now, input_idle, reset_threshold, self.protected_since)
        } else {
            input_idle < reset_threshold
        };
        if user_returned {
            self.reset_active_usage_state();
        }

        let buffer_f = f64::from(self.config.activity_buffer_seconds);
        let in_exemption_quiet = self
            .exemption_quiet_until
            .map(|until| now < until)
            .unwrap_or(false);

        // Only poll controllers once mouse/keyboard idle passes the activity buffer (never touches
        // WASAPI or audio endpoints).
        if input_idle >= buffer_f
            && !in_exemption_quiet
            && self.controllers.has_controller_activity(
                self.config.check_gamepad_input,
                self.config.check_direct_input_controllers,
            )
        {
            self.last_media_or_gamepad_time = Some(now);
            self.reset_active_usage_state();
        }

        let media_idle = self
            .last_media_or_gamepad_time
            .map(|t| now.saturating_duration_since(t).as_secs_f64())
            .unwrap_or(f64::MAX);
        let effective_idle = input_idle.min(media_idle);
        self.last_effective_idle = effective_idle;

        let phase = classify_quiet_guard_phase(
            now,
            effective_idle,
            self.config.activity_buffer_seconds,
            self.config.idle_timeout_seconds,
            self.config.idle_taskbar_check_seconds,
            self.has_minimized_current_idle,
            self.last_idle_taskbar_check,
            self.exemption_quiet_until,
        );
        self.last_phase = phase;

        match phase {
            QuietGuardPhase::ActiveBuffer => {
                // Static calm status — daemon sleeps for the full remaining buffer duration with
                // zero 5-second wakeups or tray tooltip churn.
                let status = "Standby (quiet buffer)".to_string();
                self.status_text = status.clone();
                status
            }
            QuietGuardPhase::ExemptionQuiet => {
                self.last_exempt_active = true;
                let summary = if self.last_exempt_summary.is_empty() {
                    "Active session"
                } else {
                    self.last_exempt_summary.as_str()
                };
                let status = format!("Exempt ({summary})");
                self.status_text = status.clone();
                status
            }
            QuietGuardPhase::Countdown { elapsed_secs } => {
                // Zero WASAPI or exemption polling during countdown — audio interfaces stay
                // completely untouched until the countdown finishes.
                self.last_exempt_active = false;
                let status = format!(
                    "Guarding ({elapsed_secs}s / {}s)",
                    self.config.idle_timeout_seconds
                );
                self.status_text = status.clone();
                status
            }
            QuietGuardPhase::EvaluateThreshold => {
                // Single lazy exemption check right as the guarding countdown completes.
                let activity = self.evaluate_activity();
                self.last_exempt_active = activity.exempt;
                self.last_audio_degraded = activity.audio_degraded;
                self.last_audio_summary = encode_audio_summary(&activity.active_audio_sessions);

                if activity.exempt {
                    let summary = activity
                        .reasons
                        .iter()
                        .take(2)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.last_exempt_summary = summary.clone();
                    if should_reset_idle_for_exemption(
                        &activity.reasons,
                        &mut self.consecutive_audio_only_ticks,
                    ) {
                        let rebuffer_secs = u64::from(
                            self.config
                                .activity_buffer_seconds
                                .max(self.config.idle_timeout_seconds),
                        )
                        .max(60);
                        self.exemption_quiet_until = Some(now + Duration::from_secs(rebuffer_secs));
                        self.last_phase = QuietGuardPhase::ExemptionQuiet;
                    }
                    let status = format!("Exempt ({summary})");
                    self.status_text = status.clone();
                    return status;
                }

                self.consecutive_audio_only_ticks = 0;
                self.exemption_quiet_until = None;
                self.last_exempt_summary.clear();

                let minimized = self.run_minimize_sweep();
                self.last_minimize_time = Some(now);
                self.protected_since = Some(now);
                self.last_idle_taskbar_check = Some(now);
                self.has_minimized_current_idle = true;
                self.last_phase = QuietGuardPhase::IdleProtectedSilent;

                if minimized > 0 {
                    self.log(&format!(
                        "INFO Idle for {effective_idle:.0}s -> minimized {minimized} window(s) and cleared taskbar alerts."
                    ));
                    self.status_text = "Protected (apps minimized)".to_string();
                } else {
                    self.status_text = "Protected (desktop clear)".to_string();
                }
                self.status_text.clone()
            }
            QuietGuardPhase::IdleProtectedSilent => {
                if !self.status_text.starts_with("Protected") {
                    self.status_text = "Protected (apps minimized)".to_string();
                }
                self.status_text.clone()
            }
            QuietGuardPhase::IdleProtectedTaskbarCheck => {
                self.last_idle_taskbar_check = Some(now);
                self.last_phase = QuietGuardPhase::IdleProtectedSilent;
                self.run_periodic_idle_cleanup(now);
                if !self.status_text.starts_with("Protected") {
                    self.status_text = "Protected (apps minimized)".to_string();
                }
                self.status_text.clone()
            }
        }
    }

    /// Periodic quiet cleanup while already in idle-protected Guarding state (default every 15 min).
    /// Clears any orange flashing taskbar badges (Steam/Discord/notifications) that popped the
    /// taskbar back up and re-minimizes any newly popped-up eligible windows without touching WASAPI.
    fn run_periodic_idle_cleanup(&mut self, now: Instant) {
        let since_min = self
            .last_minimize_time
            .map(|t| now.saturating_duration_since(t).as_secs_f64())
            .unwrap_or(f64::MAX);

        if since_min >= f64::from(self.config.recheck_minimize_cooldown_seconds) {
            let has_eligible_window = platform::get_visible_app_windows()
                .iter()
                .any(|w| !name_in_list(&w.process_name, &self.config.never_minimize_processes));
            if has_eligible_window {
                let minimized = self.run_minimize_sweep();
                self.last_minimize_time = Some(now);
                if minimized > 0 {
                    self.log(&format!(
                        "INFO Periodic idle check: re-minimized {minimized} popped-up window(s) and cleared taskbar alerts."
                    ));
                }
            }
        }

        if !platform::get_taskbar_auto_hide() {
            return;
        }
        let probe = platform::probe_taskbar();
        let has_flash = platform::has_tracked_flashing_hwnds();
        if probe.cursor_over_taskbar || (!probe.any_popped_up && !has_flash) {
            return;
        }

        platform::dismiss_popped_up_taskbar(true);
        thread::sleep(Duration::from_millis(150));
        let after = platform::probe_taskbar();
        if after.any_popped_up && !after.cursor_over_taskbar {
            platform::force_rehide_stuck_taskbar(true);
            self.log(
                "INFO Periodic idle check: taskbar remained stuck on orange attention badge; reset taskbar tabs and cycled auto-hide.",
            );
        } else {
            self.log(
                "INFO Periodic idle check: cleared orange taskbar attention badges and dismissed taskbar.",
            );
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
            "Activity Buffer    : {}s ({:.1} min)",
            self.config.activity_buffer_seconds,
            f64::from(self.config.activity_buffer_seconds) / 60.0
        );
        println!(
            "Idle Timeout       : {}s ({:.1} min)",
            self.config.idle_timeout_seconds,
            f64::from(self.config.idle_timeout_seconds) / 60.0
        );
        println!(
            "Idle Taskbar Check : {}s ({:.1} min)",
            self.config.idle_taskbar_check_seconds,
            f64::from(self.config.idle_taskbar_check_seconds) / 60.0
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

        let total_idle_needed = self
            .config
            .activity_buffer_seconds
            .saturating_add(self.config.idle_timeout_seconds);
        let would_minimize = input_idle >= f64::from(total_idle_needed)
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

/// Evaluates non-audio exemptions without probing WASAPI (used by the Settings UI when the
/// daemon is offline on non-Live-Activity tabs so audio interfaces stay untouched).
pub fn evaluate_activity_without_audio(cfg: &AppConfig) -> ActivityReport {
    evaluate_activity_inner(cfg, Vec::new(), false)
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
    fn quiet_guard_phase_buffers_active_use_then_counts_down_before_probing() {
        let t0 = Instant::now();
        // Default 10m buffer (600s), 5m idle timeout (300s), 15m idle taskbar check (900s).
        assert_eq!(
            classify_quiet_guard_phase(t0, 0.0, 600, 300, 900, false, None, None),
            QuietGuardPhase::ActiveBuffer
        );
        assert_eq!(
            classify_quiet_guard_phase(t0, 599.0, 600, 300, 900, false, None, None),
            QuietGuardPhase::ActiveBuffer
        );
        // Past 10m buffer -> enters Countdown without probing WASAPI yet.
        assert_eq!(
            classify_quiet_guard_phase(t0, 600.0, 600, 300, 900, false, None, None),
            QuietGuardPhase::Countdown { elapsed_secs: 0 }
        );
        assert_eq!(
            classify_quiet_guard_phase(t0, 725.5, 600, 300, 900, false, None, None),
            QuietGuardPhase::Countdown { elapsed_secs: 125 }
        );
        assert_eq!(
            classify_quiet_guard_phase(t0, 899.0, 600, 300, 900, false, None, None),
            QuietGuardPhase::Countdown { elapsed_secs: 299 }
        );
        // Only once buffer + timeout elapses does EvaluateThreshold run.
        assert_eq!(
            classify_quiet_guard_phase(t0, 900.0, 600, 300, 900, false, None, None),
            QuietGuardPhase::EvaluateThreshold
        );
    }

    #[test]
    fn quiet_guard_phase_zero_buffer_still_skips_probes_during_countdown() {
        let t0 = Instant::now();
        assert_eq!(
            classify_quiet_guard_phase(t0, 0.0, 0, 300, 900, false, None, None),
            QuietGuardPhase::Countdown { elapsed_secs: 0 }
        );
        assert_eq!(
            classify_quiet_guard_phase(t0, 299.0, 0, 300, 900, false, None, None),
            QuietGuardPhase::Countdown { elapsed_secs: 299 }
        );
        assert_eq!(
            classify_quiet_guard_phase(t0, 300.0, 0, 300, 900, false, None, None),
            QuietGuardPhase::EvaluateThreshold
        );
    }

    #[test]
    fn quiet_guard_phase_honors_exemption_quiet_rebuffer_until_expiry() {
        let t0 = Instant::now();
        let until = t0 + Duration::from_secs(600);
        // Even with idle > 15m, stay completely silent while inside the exemption quiet window.
        assert_eq!(
            classify_quiet_guard_phase(
                t0 + Duration::from_secs(300),
                1200.0,
                600,
                300,
                900,
                false,
                None,
                Some(until),
            ),
            QuietGuardPhase::ExemptionQuiet
        );
        // Once the quiet exemption window expires, re-evaluate once at threshold.
        assert_eq!(
            classify_quiet_guard_phase(until, 1500.0, 600, 300, 900, false, None, Some(until)),
            QuietGuardPhase::EvaluateThreshold
        );
    }

    #[test]
    fn quiet_guard_phase_idle_protected_checks_taskbar_only_at_configured_interval() {
        let t0 = Instant::now();
        // Right after minimizing, stay silent until idle_taskbar_check_seconds (900s) elapses.
        assert_eq!(
            classify_quiet_guard_phase(
                t0 + Duration::from_secs(60),
                960.0,
                600,
                300,
                900,
                true,
                Some(t0),
                None,
            ),
            QuietGuardPhase::IdleProtectedSilent
        );
        assert_eq!(
            classify_quiet_guard_phase(
                t0 + Duration::from_secs(899),
                1799.0,
                600,
                300,
                900,
                true,
                Some(t0),
                None,
            ),
            QuietGuardPhase::IdleProtectedSilent
        );
        // At 15 minutes (900s), run the periodic taskbar orange-alert cleanup.
        assert_eq!(
            classify_quiet_guard_phase(
                t0 + Duration::from_secs(900),
                1800.0,
                600,
                300,
                900,
                true,
                Some(t0),
                None,
            ),
            QuietGuardPhase::IdleProtectedTaskbarCheck
        );
        // Respects custom configured interval (e.g. 5 min = 300s).
        assert_eq!(
            classify_quiet_guard_phase(
                t0 + Duration::from_secs(300),
                1200.0,
                600,
                300,
                300,
                true,
                Some(t0),
                None,
            ),
            QuietGuardPhase::IdleProtectedTaskbarCheck
        );
    }

    #[test]
    fn compute_quiet_sleep_duration_truly_sleeps_through_buffer_exemption_and_idle_windows() {
        let t0 = Instant::now();

        // Active buffer (10m = 600s, idle = 2s): sleeps 598s instead of waking every 5s.
        assert_eq!(
            compute_quiet_sleep_duration(
                t0,
                false,
                None,
                QuietGuardPhase::ActiveBuffer,
                2.0,
                600,
                5,
                900,
                None,
                None,
            ),
            Duration::from_secs(598)
        );

        // Countdown phase: uses configured 5s poll interval.
        assert_eq!(
            compute_quiet_sleep_duration(
                t0,
                false,
                None,
                QuietGuardPhase::Countdown { elapsed_secs: 45 },
                645.0,
                600,
                5,
                900,
                None,
                None,
            ),
            Duration::from_secs(5)
        );

        // Exemption quiet re-buffer: sleeps until quiet window expires (600s).
        assert_eq!(
            compute_quiet_sleep_duration(
                t0,
                false,
                None,
                QuietGuardPhase::ExemptionQuiet,
                900.0,
                600,
                5,
                900,
                None,
                Some(t0 + Duration::from_secs(600)),
            ),
            Duration::from_secs(600)
        );

        // Idle protected: sleeps full 15m (900s) until next periodic taskbar badge check.
        assert_eq!(
            compute_quiet_sleep_duration(
                t0,
                false,
                None,
                QuietGuardPhase::IdleProtectedSilent,
                900.0,
                600,
                5,
                900,
                Some(t0),
                None,
            ),
            Duration::from_secs(900)
        );
    }

    #[test]
    fn did_user_return_while_protected_detects_return_during_long_sleep() {
        let protected_at = Instant::now();
        let wake_15m_later = protected_at + Duration::from_secs(900);

        // Nobody touched PC for the full 15m sleep (input_idle = 1800s > 900s): still protected.
        assert!(!did_user_return_while_protected(
            wake_15m_later,
            1800.0,
            5.0,
            Some(protected_at)
        ));

        // User came back at +3m, used PC for 2m, walked away at +5m -> at +15m input_idle = 600s (< 900s):
        // must detect the return and reset idle-protected state!
        assert!(did_user_return_while_protected(
            wake_15m_later,
            600.0,
            5.0,
            Some(protected_at)
        ));

        // User is actively using PC right now (input_idle = 1s): detects immediately.
        assert!(did_user_return_while_protected(
            wake_15m_later,
            1.0,
            5.0,
            Some(protected_at)
        ));
    }
}
