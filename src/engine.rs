// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Core StillGuard idle monitoring, smart exemption evaluation, and window sweep engine.

use crate::config::{AppConfig, append_log, clean_process_name, name_in_list, title_matches_any};
use crate::platform::{
    self, ControllerTracker, ForegroundInfo, WindowItemInfo,
};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone)]
pub struct ActivityReport {
    pub is_exempt_active: bool,
    pub reasons: Vec<String>,
    pub notification_state: i32,
    pub execution_state: u32,
    pub foreground: Option<ForegroundInfo>,
    pub visible_windows: Vec<WindowItemInfo>,
}

pub struct MonitorEngine {
    app_dir: PathBuf,
    config_path: PathBuf,
    log_path: PathBuf,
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
    consecutive_audio_only_ticks: u32,
}

impl MonitorEngine {
    pub fn new(app_dir: PathBuf, config_path: PathBuf) -> Self {
        let log_path = app_dir.join("oled_protect.log");
        let mut engine = Self {
            app_dir,
            config_path,
            log_path,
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
            consecutive_audio_only_ticks: 0,
        };
        engine.load_config_if_changed();
        engine
    }

    pub fn app_dir(&self) -> &Path {
        &self.app_dir
    }

    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    pub fn log_path(&self) -> &Path {
        &self.log_path
    }

    pub fn log(&self, level: &str, message: &str) {
        append_log(&self.log_path, &self.config, level, message);
    }

    pub fn load_config_if_changed(&mut self) -> bool {
        let Ok(meta) = fs::metadata(&self.config_path) else {
            return false;
        };
        let Ok(mtime) = meta.modified() else {
            return false;
        };
        if self.config_last_write == Some(mtime) {
            return false;
        }
        match AppConfig::load_from_file(&self.config_path) {
            Ok(parsed) => {
                self.config = parsed;
                self.config_last_write = Some(mtime);
                true
            }
            Err(err) => {
                self.log("WARN", &format!("Failed to parse config.json: {err}"));
                false
            }
        }
    }

    /// Unconditionally reloads `config.json` from disk (used by `WM_SG_RELOAD_CONFIG` IPC
    /// so back-to-back saves within the same filesystem timestamp granularity are never missed).
    pub fn reload_config_now(&mut self) -> bool {
        let mtime = fs::metadata(&self.config_path)
            .ok()
            .and_then(|m| m.modified().ok());
        match AppConfig::load_from_file(&self.config_path) {
            Ok(parsed) => {
                self.config = parsed;
                self.config_last_write = mtime;
                true
            }
            Err(err) => {
                self.log("WARN", &format!("Failed to reload config.json: {err}"));
                false
            }
        }
    }

    pub fn save_config(&mut self, mut updated: AppConfig) -> Result<(), String> {
        updated.normalize();
        updated.save_to_file(&self.config_path)?;
        self.config = updated;
        self.config_last_write = fs::metadata(&self.config_path)
            .ok()
            .and_then(|m| m.modified().ok());
        self.log("INFO", "Saved updated config.json from Settings UI.");
        Ok(())
    }

    pub fn pause_for_hours(&mut self, hours: u64) {
        self.is_manual_paused = true;
        self.paused_until = Some(Instant::now() + Duration::from_secs(hours * 3600));
        self.log(
            "INFO",
            &format!("User paused protection for {hours} hour(s)."),
        );
    }

    pub fn resume(&mut self) {
        self.is_manual_paused = false;
        self.paused_until = None;
        self.log("INFO", "User resumed protection.");
    }

    pub fn evaluate_activity(&self) -> ActivityReport {
        evaluate_activity_with_config(&self.config)
    }

    pub fn minimize_all_apps(&self) -> usize {
        minimize_all_apps_with_config(&self.config)
    }

    /// Executes a window sweep and records the timestamp and minimized window count
    /// for `runtime_state.json` telemetry.
    pub fn run_minimize_sweep(&mut self) -> usize {
        let minimized = minimize_all_apps_with_config(&self.config);
        self.last_sweep_unix_secs = Some(crate::ipc::now_unix_secs());
        self.last_sweep_count = minimized;
        minimized
    }

    /// Captures an atomic daemon runtime snapshot for `runtime_state.json` IPC.
    pub fn snapshot_runtime_state(&self, status_text: String) -> crate::ipc::RuntimeState {
        let now_unix = crate::ipc::now_unix_secs();
        let paused_until_unix_secs = if self.is_manual_paused {
            self.paused_until.map(|until| {
                let remaining = until.saturating_duration_since(Instant::now()).as_secs();
                now_unix.saturating_add(remaining)
            })
        } else {
            None
        };

        crate::ipc::RuntimeState {
            daemon_pid: std::process::id(),
            is_manual_paused: self.is_manual_paused,
            paused_until_unix_secs,
            status_text,
            idle_secs: platform::get_input_idle_seconds(),
            os_idle_secs: platform::get_os_last_input_seconds(),
            filtered_phantom_count: platform::get_filtered_phantom_input_count(),
            last_sweep_unix_secs: self.last_sweep_unix_secs,
            last_sweep_count: self.last_sweep_count,
            updated_unix_ms: crate::ipc::now_unix_ms(),
        }
    }

    pub fn tick(&mut self) -> String {
        if self.load_config_if_changed() {
            self.log(
                "INFO",
                &format!(
                    "Reloaded config.json (idleTimeout={}s, poll={}s)",
                    self.config.idle_timeout_seconds, self.config.poll_interval_seconds
                ),
            );
        }

        let now = Instant::now();

        if self.is_manual_paused {
            if let Some(until) = self.paused_until {
                if now >= until {
                    self.is_manual_paused = false;
                    self.paused_until = None;
                    self.log("INFO", "Pause timer expired; protection resumed.");
                } else {
                    let mins_left = (until - now).as_secs().div_ceil(60);
                    return format!("Paused ({mins_left}m left)");
                }
            } else {
                return "Paused".to_string();
            }
        }

        let input_idle = platform::get_input_idle_seconds();

        if self.controllers.has_any_activity(
            self.config.check_gamepad_input,
            self.config.check_direct_input_controllers,
        ) {
            self.last_media_or_gamepad_time = Some(now);
        }

        if input_idle < f64::from(self.config.poll_interval_seconds.max(3))
            && self.has_minimized_current_idle
        {
            self.has_minimized_current_idle = false;
            self.log("INFO", "User activity detected; reset idle state.");
        }

        let activity = self.evaluate_activity();
        if activity.is_exempt_active {
            if should_reset_idle_for_exemption(
                &activity.reasons,
                &mut self.consecutive_audio_only_ticks,
            ) {
                self.last_media_or_gamepad_time = Some(now);
                self.has_minimized_current_idle = false;
            }
            let summary = activity
                .reasons
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            return format!("Exempt ({summary})");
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
                if minimized > 0 {
                    self.log(
                        "INFO",
                        &format!(
                            "Idle for {effective_idle:.0}s -> minimized {minimized} window(s) and cleared taskbar alerts."
                        ),
                    );
                    return "Protected (apps minimized)".to_string();
                }
                return "Protected (desktop clear)".to_string();
            }
            return "Protected (apps minimized)".to_string();
        }

        format!(
            "Active (idle {effective_idle:.0}s / {}s)",
            self.config.idle_timeout_seconds
        )
    }

    pub fn print_dry_diagnostics(&mut self) {
        let input_idle = platform::get_input_idle_seconds();
        let controller = self.controllers.has_any_activity(
            self.config.check_gamepad_input,
            self.config.check_direct_input_controllers,
        );
        let report = self.evaluate_activity();
        let taskbar_auto_hide = platform::get_taskbar_auto_hide();
        let startup_enabled = crate::installer::is_startup_enabled();

        println!("=== StillGuard Diagnostics (Dry Run) ===");
        println!("Config File        : {}", self.config_path.display());
        println!(
            "Idle Timeout       : {}s ({:.1} min)",
            self.config.idle_timeout_seconds,
            f64::from(self.config.idle_timeout_seconds) / 60.0
        );
        println!(
            "Start with Windows : {}",
            if startup_enabled {
                "Enabled (ON)"
            } else {
                "Disabled (OFF)"
            }
        );
        println!(
            "Taskbar Auto-Hide  : {}",
            if taskbar_auto_hide {
                "Enabled (ON)"
            } else {
                "Disabled (OFF)"
            }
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
        println!("Exempt Active      : {}", report.is_exempt_active);
        if !report.reasons.is_empty() {
            println!("  Reasons          : {}", report.reasons.join(", "));
        }
        println!(
            "Notification State : {} (3=D3D Fullscreen)",
            report.notification_state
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
            && !report.is_exempt_active
            && !report.visible_windows.is_empty();
        println!("Would Minimize Now : {would_minimize}");
    }
}

pub fn evaluate_activity_with_config(cfg: &AppConfig) -> ActivityReport {
    let visible_windows = platform::get_visible_app_windows();
    let never_block = &cfg.never_block_processes;
    let mut reasons = Vec::new();
    let mut running_procs: Option<HashSet<String>> = None;

    // 1. Audible playback from visible non-music, non-blocked apps
    if cfg.check_audio_playback {
        for s in platform::get_active_audio_sessions() {
            if s.is_system_sounds {
                continue;
            }
            if f64::from(s.peak_level) < cfg.audio_peak_threshold {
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
                let has_non_music = proc_windows
                    .iter()
                    .any(|w| !title_matches_any(&w.title, &cfg.ignore_music_browser_title_patterns));
                if !has_non_music {
                    continue;
                }
            }

            reasons.push(format!("Audio({}:{:.3})", s.process_name, s.peak_level));
        }
    }

    // 2. Fullscreen Direct3D (games) / optional Presentation Mode
    let notification_state = platform::get_user_notification_state();
    if cfg.check_d3d_fullscreen && notification_state == 3 {
        reasons.push("D3DFullscreen".to_string());
    }
    if cfg.check_presentation_mode && notification_state == 4 {
        reasons.push("PresentationMode".to_string());
    }

    // 3. Active Webcam & Microphone (calls / meetings; ignores Discord & mic utilities)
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
        is_exempt_active: !reasons.is_empty(),
        reasons,
        notification_state,
        execution_state,
        foreground,
        visible_windows,
    }
}

/// Returns `true` if active exemptions should reset `last_media_or_gamepad_time`.
/// Brief single-poll notification sounds (e.g. a 0.5-second Steam/chat ping) defer
/// minimization for one poll without wiping out a multi-minute idle countdown; sustained
/// video/media audio (2+ consecutive polls) or any non-audio exemption resets immediately.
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

pub fn minimize_all_apps_with_config(cfg: &AppConfig) -> usize {
    let visible = platform::get_visible_app_windows();
    let targets: Vec<WindowItemInfo> = visible
        .into_iter()
        .filter(|w| !name_in_list(&w.process_name, &cfg.never_minimize_processes))
        .collect();

    let mut count = 0usize;
    if !targets.is_empty() {
        if cfg.never_minimize_processes.is_empty() {
            if platform::try_shell_minimize_all() {
                count = targets.len();
            }
            thread::sleep(Duration::from_millis(150));
            // Sweep any remaining visible windows — including frameless/custom-chrome apps
            // (Steam Chat, Discord, Spotify, GPUI) that omit WS_MINIMIZEBOX.
            let remaining: Vec<WindowItemInfo> = platform::get_visible_app_windows();
            for w in &remaining {
                platform::minimize_window(w.handle);
                if count == 0 {
                    count += 1;
                }
            }
            if !remaining.is_empty() {
                thread::sleep(Duration::from_millis(120));
                for w in platform::get_visible_app_windows() {
                    platform::force_minimize_window(w.handle);
                }
            }
        } else {
            for w in &targets {
                if platform::minimize_window(w.handle) {
                    count += 1;
                }
            }
            thread::sleep(Duration::from_millis(120));
            for w in platform::get_visible_app_windows() {
                if !name_in_list(&w.process_name, &cfg.never_minimize_processes) {
                    platform::force_minimize_window(w.handle);
                }
            }
        }
    }

    // Always clear pending/flashing orange taskbar attention icons (e.g. Steam chat messages)
    // and dismiss taskbar focus to the desktop so Windows auto-hide slides the taskbar down cleanly.
    let should_dismiss_taskbar = platform::get_taskbar_auto_hide();
    platform::clear_taskbar_flashes_and_dismiss(should_dismiss_taskbar);

    count
}

#[cfg(test)]
mod tests {
    use super::should_reset_idle_for_exemption;

    #[test]
    fn brief_notification_chime_does_not_reset_idle_timer() {
        let mut streak = 0u32;
        let chime = vec!["Audio(steamwebhelper:0.080)".to_string()];
        // First single-poll audio hit defers this tick without wiping idle timer
        assert!(!should_reset_idle_for_exemption(&chime, &mut streak));
        assert_eq!(streak, 1);

        // Next poll is silent -> streak clears
        assert!(!should_reset_idle_for_exemption(&[], &mut streak));
        assert_eq!(streak, 0);

        // Sustained video playback across 2 consecutive polls DOES reset idle timer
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
    fn snapshot_runtime_state_reflects_pause_and_sweep_fields() {
        let dir = std::env::temp_dir().join(format!("stillguard_eng_test_{}", std::process::id()));
        let cfg_path = dir.join("config.json");
        let mut engine = super::MonitorEngine::new(dir, cfg_path);
        engine.config.log_enabled = false;

        let active_snap = engine.snapshot_runtime_state("Active (idle 0s / 300s)".to_string());
        assert_eq!(active_snap.daemon_pid, std::process::id());
        assert!(!active_snap.is_manual_paused);
        assert!(active_snap.paused_until_unix_secs.is_none());
        assert_eq!(active_snap.status_text, "Active (idle 0s / 300s)");
        assert!(active_snap.last_sweep_unix_secs.is_none());
        assert_eq!(active_snap.last_sweep_count, 0);
        assert!(active_snap.updated_unix_ms > 0);

        engine.pause_for_hours(1);
        engine.last_sweep_unix_secs = Some(1_700_000_000);
        engine.last_sweep_count = 3;
        let paused_snap = engine.snapshot_runtime_state("Paused (60m left)".to_string());
        assert!(paused_snap.is_manual_paused);
        assert!(paused_snap.paused_until_unix_secs.is_some());
        assert_eq!(paused_snap.last_sweep_unix_secs, Some(1_700_000_000));
        assert_eq!(paused_snap.last_sweep_count, 3);
    }
}
