// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect v4.0 configuration model, lazy atomic persistence (unique temp + MoveFileExW),
// and off-thread coalescing ConfigWriter (zero UI-thread disk blocking).

use crate::ipc::{self, WM_OP_RELOAD_CONFIG};
use crate::profile::RuntimeProfile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Release update channel subscribed to by the hardened in-app updater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
}

impl UpdateChannel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::Beta => "Beta",
        }
    }
}

/// Persisted Settings window geometry (physical screen coordinates) restored safely across
/// monitor topology changes.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SavedWindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
}

/// Named snapshot of per-app rules and category tags stored in the Presets tab.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RulePreset {
    pub id: String,
    pub name: String,
    pub never_block_processes: Vec<String>,
    pub ignore_audio_from_processes: Vec<String>,
    pub capture_recording_processes: Vec<String>,
    pub exempt_foreground_processes: Vec<String>,
    pub never_minimize_processes: Vec<String>,
    pub app_tags: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub idle_timeout_seconds: u32,
    /// Quiet buffer after genuine user input before the idle guarding countdown begins
    /// (default: 600 s = 10 min). Prevents continuous audio/sensor checks during active usage.
    pub activity_buffer_seconds: u32,
    /// Interval between lightweight orange-badge / taskbar re-hide checks while already in the
    /// idle Guarding state (default: 900 s = 15 min).
    pub idle_taskbar_check_seconds: u32,
    pub poll_interval_seconds: u32,
    pub recheck_minimize_cooldown_seconds: u32,
    pub audio_peak_threshold: f64,
    pub show_tray_icon: bool,
    /// When true, clicking Close (X) on the Settings window quits OLEDProtect completely
    /// (stopping the tray daemon too) instead of hiding to the tray at 0 MB GPU VRAM.
    pub close_to_quit: bool,
    /// When true, clicking Minimize (_) hides the Settings window to the system tray
    /// (0 MB GPU VRAM, no taskbar button) instead of minimizing to the Windows taskbar.
    pub minimize_to_tray: bool,
    /// When true, even manual interactive launches start silently in the system tray without
    /// opening the Settings window (Windows logon auto-start already uses --background).
    pub start_minimized_to_tray: bool,
    /// When true, pins the Settings window above other windows via Win32 HWND_TOPMOST.
    pub always_on_top: bool,
    /// When true, remembers the Settings window's size and position across sessions.
    pub remember_window_bounds: bool,
    /// Last saved Settings window bounds (omitted from JSON until user moves or resizes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_bounds: Option<SavedWindowBounds>,
    pub log_enabled: bool,
    #[serde(rename = "maxLogSizeKB")]
    pub max_log_size_kb: u32,
    /// Release update channel (`stable` default or `beta`).
    pub update_channel: UpdateChannel,
    /// Quietly check for signed updates in memory at most once per 24 hours (never auto-restarts).
    pub auto_check_updates: bool,

    pub check_audio_playback: bool,
    pub require_visible_window_for_audio: bool,
    pub check_gamepad_input: bool,
    pub check_direct_input_controllers: bool,
    #[serde(rename = "checkD3DFullscreen")]
    pub check_d3d_fullscreen: bool,
    pub check_webcam_active: bool,
    pub check_microphone_active: bool,
    pub check_screen_recording_and_sharing: bool,
    pub check_presentation_mode: bool,
    pub check_display_required: bool,
    pub exempt_fullscreen_video_players_when_silent: bool,

    pub never_block_processes: Vec<String>,
    pub ignore_audio_from_processes: Vec<String>,
    pub ignore_microphone_from_processes: Vec<String>,
    pub capture_recording_processes: Vec<String>,
    pub screen_share_window_title_patterns: Vec<String>,
    pub browser_processes: Vec<String>,
    pub ignore_music_browser_title_patterns: Vec<String>,
    pub video_player_processes: Vec<String>,
    pub exempt_foreground_processes: Vec<String>,
    pub never_minimize_processes: Vec<String>,

    /// User-defined category tags mapped by normalized process name (e.g. "Spotify" -> ["Music"]).
    pub app_tags: BTreeMap<String, Vec<String>>,
    /// Saved rule presets (ships with a single deletable "Default" preset).
    pub presets: Vec<RulePreset>,
    /// Currently active preset identifier, if any.
    pub active_preset_id: Option<String>,
    /// Tracks whether initial preset seeding has occurred so deleting "Default" persists permanently.
    pub presets_initialized: bool,
}

fn svec(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

pub fn default_app_tags() -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    for app in ["Discord", "DiscordPTB", "DiscordCanary"] {
        map.insert(app.to_string(), vec!["Chat".to_string()]);
    }
    for app in [
        "Spotify",
        "Cider",
        "MusicBee",
        "foobar2000",
        "iTunes",
        "AppleMusic",
        "TIDAL",
        "AIMP",
        "Winamp",
        "Amazon Music",
        "Qobuz",
        "Deezer",
        "YouTube Music",
        "YouTube Music Desktop App",
        "ytmdesktop",
        "SoundCloud",
        "MediaMonkey",
        "Clementine",
        "Strawberry",
        "Music.UI",
    ] {
        map.insert(app.to_string(), vec!["Music".to_string()]);
    }
    for app in [
        "obs64",
        "obs32",
        "Streamlabs OBS",
        "Streamlabs Desktop",
        "XSplit.Core",
        "bdcam",
        "CamRecorder",
        "Loom",
    ] {
        map.insert(app.to_string(), vec!["Streaming".to_string()]);
    }
    map
}

impl Default for AppConfig {
    fn default() -> Self {
        let never_block_processes = svec(&["Discord", "DiscordPTB", "DiscordCanary"]);
        let ignore_audio_from_processes = svec(&[
            "Spotify",
            "Cider",
            "MusicBee",
            "foobar2000",
            "iTunes",
            "AppleMusic",
            "TIDAL",
            "AIMP",
            "Winamp",
            "Amazon Music",
            "Qobuz",
            "Deezer",
            "YouTube Music",
            "YouTube Music Desktop App",
            "ytmdesktop",
            "SoundCloud",
            "MediaMonkey",
            "Clementine",
            "Strawberry",
            "Music.UI",
        ]);
        let capture_recording_processes = svec(&[
            "obs64",
            "obs32",
            "Streamlabs OBS",
            "Streamlabs Desktop",
            "XSplit.Core",
            "bdcam",
            "CamRecorder",
            "Loom",
        ]);
        let app_tags = default_app_tags();
        let default_preset = RulePreset {
            id: "default".to_string(),
            name: "Default".to_string(),
            never_block_processes: never_block_processes.clone(),
            ignore_audio_from_processes: ignore_audio_from_processes.clone(),
            capture_recording_processes: capture_recording_processes.clone(),
            exempt_foreground_processes: Vec::new(),
            never_minimize_processes: Vec::new(),
            app_tags: app_tags.clone(),
        };

        Self {
            idle_timeout_seconds: 300,
            activity_buffer_seconds: 600,
            idle_taskbar_check_seconds: 900,
            poll_interval_seconds: 5,
            recheck_minimize_cooldown_seconds: 60,
            audio_peak_threshold: 0.001,
            show_tray_icon: true,
            close_to_quit: false,
            minimize_to_tray: false,
            start_minimized_to_tray: false,
            always_on_top: false,
            remember_window_bounds: true,
            window_bounds: None,
            log_enabled: false,
            max_log_size_kb: 512,
            update_channel: UpdateChannel::Stable,
            auto_check_updates: true,
            check_audio_playback: true,
            require_visible_window_for_audio: true,
            check_gamepad_input: true,
            check_direct_input_controllers: true,
            check_d3d_fullscreen: true,
            check_webcam_active: true,
            check_microphone_active: true,
            check_screen_recording_and_sharing: true,
            check_presentation_mode: false,
            check_display_required: false,
            exempt_fullscreen_video_players_when_silent: false,
            never_block_processes,
            ignore_audio_from_processes,
            ignore_microphone_from_processes: svec(&[
                "NVIDIA Broadcast",
                "NVBroadcast",
                "Krisp",
                "voicemeeter",
                "voicemeeterpro",
                "voicemeeter8",
                "voicemeeter8x64",
                "SteelSeriesSonar",
                "SteelSeriesGG",
                "ElgatoAudioControlServer",
                "WaveLink",
            ]),
            capture_recording_processes,
            screen_share_window_title_patterns: svec(&[
                "is sharing your screen",
                "is sharing a window",
                "is sharing your window",
                "You are screen sharing",
                "Zoom Share Statusbar",
            ]),
            browser_processes: svec(&[
                "chrome",
                "msedge",
                "firefox",
                "brave",
                "opera",
                "opera_gx",
                "vivaldi",
                "arc",
                "waterfox",
                "librewolf",
                "zen",
            ]),
            ignore_music_browser_title_patterns: svec(&[
                "Discord",
                "Spotify",
                "YouTube Music",
                "SoundCloud",
                "Apple Music",
                "TIDAL",
                "Deezer",
                "Pandora",
                "Amazon Music",
                "Bandcamp",
                "Mixcloud",
                "Qobuz",
            ]),
            video_player_processes: svec(&[
                "vlc",
                "mpv",
                "mpc-hc64",
                "mpc-hc",
                "mpc-be64",
                "mpc-be",
                "PotPlayerMini64",
                "PotPlayerMini",
                "kodi",
                "stremio",
                "Plex",
                "PlexMediaPlayer",
                "JellyfinMediaPlayer",
                "wmplayer",
                "Video.UI",
                "Microsoft.Media.Player",
                "Netflix",
            ]),
            exempt_foreground_processes: Vec::new(),
            never_minimize_processes: Vec::new(),
            app_tags,
            presets: vec![default_preset],
            active_preset_id: Some("default".to_string()),
            presets_initialized: true,
        }
    }
}

impl AppConfig {
    pub fn normalize(&mut self) {
        self.idle_timeout_seconds = self.idle_timeout_seconds.clamp(10, 86_400);
        self.activity_buffer_seconds = self.activity_buffer_seconds.clamp(0, 1_800);
        self.idle_taskbar_check_seconds = self.idle_taskbar_check_seconds.clamp(60, 3_600);
        self.poll_interval_seconds = self.poll_interval_seconds.clamp(1, 300);
        self.recheck_minimize_cooldown_seconds =
            self.recheck_minimize_cooldown_seconds.clamp(5, 3_600);
        if !self.audio_peak_threshold.is_finite()
            || self.audio_peak_threshold <= 0.0
            || self.audio_peak_threshold > 1.0
        {
            self.audio_peak_threshold = 0.001;
        }
        self.max_log_size_kb = self.max_log_size_kb.clamp(32, 16_384);
        if let Some(bounds) = self.window_bounds
            && (bounds.width < 200
                || bounds.height < 200
                || bounds.width > 16_384
                || bounds.height > 16_384)
        {
            self.window_bounds = None;
        }
        self.presets_initialized = true;
    }

    /// Resets ONLY application settings (timers, exemption toggles, audio sensitivity, tray icon,
    /// window behavior, and debug logging) to defaults. Preserves all app rules, category tags,
    /// filters, and presets, and never resurrects deleted presets.
    pub fn reset_settings_only(&mut self) {
        let def = Self::default();
        self.idle_timeout_seconds = def.idle_timeout_seconds;
        self.activity_buffer_seconds = def.activity_buffer_seconds;
        self.idle_taskbar_check_seconds = def.idle_taskbar_check_seconds;
        self.poll_interval_seconds = def.poll_interval_seconds;
        self.recheck_minimize_cooldown_seconds = def.recheck_minimize_cooldown_seconds;
        self.audio_peak_threshold = def.audio_peak_threshold;
        self.show_tray_icon = def.show_tray_icon;
        self.close_to_quit = def.close_to_quit;
        self.minimize_to_tray = def.minimize_to_tray;
        self.start_minimized_to_tray = def.start_minimized_to_tray;
        self.always_on_top = def.always_on_top;
        self.remember_window_bounds = def.remember_window_bounds;
        self.window_bounds = def.window_bounds;
        self.log_enabled = def.log_enabled;
        self.max_log_size_kb = def.max_log_size_kb;
        self.update_channel = def.update_channel;
        self.auto_check_updates = def.auto_check_updates;

        self.check_audio_playback = def.check_audio_playback;
        self.require_visible_window_for_audio = def.require_visible_window_for_audio;
        self.check_gamepad_input = def.check_gamepad_input;
        self.check_direct_input_controllers = def.check_direct_input_controllers;
        self.check_d3d_fullscreen = def.check_d3d_fullscreen;
        self.check_webcam_active = def.check_webcam_active;
        self.check_microphone_active = def.check_microphone_active;
        self.check_screen_recording_and_sharing = def.check_screen_recording_and_sharing;
        self.check_presentation_mode = def.check_presentation_mode;
        self.check_display_required = def.check_display_required;
        self.exempt_fullscreen_video_players_when_silent =
            def.exempt_fullscreen_video_players_when_silent;
    }

    /// Snapshots current Apps & Rules and category tags into a new named preset.
    pub fn save_current_as_preset(&mut self, name: &str) -> Option<String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let base_slug: String = trimmed
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        let base_slug = base_slug.trim_matches('-').to_string();
        let base_id = if base_slug.is_empty() {
            "preset".to_string()
        } else {
            base_slug
        };
        let mut id = base_id.clone();
        let mut n = 2usize;
        while self.presets.iter().any(|p| p.id == id) {
            id = format!("{base_id}-{n}");
            n += 1;
        }
        self.presets.push(RulePreset {
            id: id.clone(),
            name: trimmed.to_string(),
            never_block_processes: self.never_block_processes.clone(),
            ignore_audio_from_processes: self.ignore_audio_from_processes.clone(),
            capture_recording_processes: self.capture_recording_processes.clone(),
            exempt_foreground_processes: self.exempt_foreground_processes.clone(),
            never_minimize_processes: self.never_minimize_processes.clone(),
            app_tags: self.app_tags.clone(),
        });
        self.active_preset_id = Some(id.clone());
        self.presets_initialized = true;
        Some(id)
    }

    /// Applies an existing preset's app rules and tags to the active configuration.
    pub fn apply_preset(&mut self, preset_id: &str) -> bool {
        let Some(preset) = self.presets.iter().find(|p| p.id == preset_id).cloned() else {
            return false;
        };
        self.never_block_processes = preset.never_block_processes;
        self.ignore_audio_from_processes = preset.ignore_audio_from_processes;
        self.capture_recording_processes = preset.capture_recording_processes;
        self.exempt_foreground_processes = preset.exempt_foreground_processes;
        self.never_minimize_processes = preset.never_minimize_processes;
        self.app_tags = preset.app_tags;
        self.active_preset_id = Some(preset.id);
        true
    }

    /// Permanently deletes a preset (including the shipped "Default" preset) without resurrecting it.
    pub fn delete_preset(&mut self, preset_id: &str) -> bool {
        let before = self.presets.len();
        self.presets.retain(|p| p.id != preset_id);
        if self.presets.len() == before {
            return false;
        }
        if self.active_preset_id.as_deref() == Some(preset_id) {
            self.active_preset_id = None;
        }
        self.presets_initialized = true;
        true
    }

    /// Loads config if the file exists; otherwise returns embedded defaults in RAM with zero writes.
    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let trimmed = raw.trim_start_matches('\u{feff}');
        let mut cfg: Self = serde_json::from_str(trimmed).map_err(|e| e.to_string())?;
        cfg.normalize();
        Ok(cfg)
    }

    /// Atomically persists JSON via a unique `<name>.<pid>.<seq>.tmp` file and `MoveFileExW`
    /// (`MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`) with bounded retries on sharing locks.
    /// Skips writing to disk completely when the existing file already matches byte-for-byte.
    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        let mut normalized = self.clone();
        normalized.normalize();
        let json = serde_json::to_string_pretty(&normalized).map_err(|e| e.to_string())?;
        let payload = format!("{json}\n");
        if let Ok(existing) = fs::read(path)
            && existing == payload.as_bytes()
        {
            return Ok(());
        }
        atomic_write_bytes(path, payload.as_bytes())
    }
}

/// Writes `bytes` atomically to `dest` via a unique sibling temp file and atomic replacement.
pub fn atomic_write_bytes(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let file_name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "state".to_string());
    let tmp = dest.with_file_name(format!("{file_name}.{pid}.{seq}.tmp"));

    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;

    if let Err(err) = replace_file_atomic(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn replace_file_atomic(tmp: &Path, dest: &Path) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, GetLastError};
    use windows::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    use windows::core::PCWSTR;

    let tmp_w: Vec<u16> = OsStr::new(tmp).encode_wide().chain(Some(0)).collect();
    let dst_w: Vec<u16> = OsStr::new(dest).encode_wide().chain(Some(0)).collect();
    let flags = MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH;

    for attempt in 0..5 {
        // SAFETY: Both `tmp_w` and `dst_w` are valid NUL-terminated UTF-16 paths.
        let res = unsafe { MoveFileExW(PCWSTR(tmp_w.as_ptr()), PCWSTR(dst_w.as_ptr()), flags) };
        if res.is_ok() {
            return Ok(());
        }
        // SAFETY: Reads thread-local Win32 error code immediately after failed MoveFileExW.
        let err = unsafe { GetLastError() };
        if (err == ERROR_SHARING_VIOLATION || err == ERROR_ACCESS_DENIED) && attempt < 4 {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        return Err(format!("MoveFileExW failed ({err:?})"));
    }
    Err("MoveFileExW retries exhausted".to_string())
}

#[cfg(not(target_os = "windows"))]
fn replace_file_atomic(tmp: &Path, dest: &Path) -> Result<(), String> {
    fs::rename(tmp, dest).map_err(|e| e.to_string())
}

// =============================================================================
// Serialized Off-Thread Coalescing ConfigWriter (Zero UI-Thread Disk Blocking)
// =============================================================================

struct PendingWrite {
    config: AppConfig,
    path: PathBuf,
    notify_profile: Option<RuntimeProfile>,
}

struct WriterState {
    pending: Option<PendingWrite>,
    in_flight: bool,
    shutdown: bool,
}

struct WriterShared {
    state: Mutex<WriterState>,
    last_error: Mutex<Option<String>>,
    completed_writes: AtomicU64,
    cv: Condvar,
    done_cv: Condvar,
}

/// Single serialized background persistence worker with latest-revision coalescing.
/// Enqueuing rapid bursts (e.g., slider commits or rapid toggles) collapses intermediate
/// snapshots and never blocks the calling GPUI thread.
#[derive(Clone)]
pub struct ConfigWriter {
    shared: Arc<WriterShared>,
}

impl ConfigWriter {
    pub fn spawn() -> Self {
        let shared = Arc::new(WriterShared {
            state: Mutex::new(WriterState {
                pending: None,
                in_flight: false,
                shutdown: false,
            }),
            last_error: Mutex::new(None),
            completed_writes: AtomicU64::new(0),
            cv: Condvar::new(),
            done_cv: Condvar::new(),
        });
        let worker_shared = Arc::clone(&shared);
        let _ = std::thread::Builder::new()
            .name("oledprotect-cfg-writer".to_string())
            .spawn(move || {
                loop {
                    let next = {
                        let mut guard = worker_shared
                            .state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        while guard.pending.is_none() {
                            if guard.shutdown {
                                worker_shared.done_cv.notify_all();
                                return;
                            }
                            guard = worker_shared
                                .cv
                                .wait(guard)
                                .unwrap_or_else(|e| e.into_inner());
                        }
                        guard.in_flight = true;
                        guard.pending.take()
                    };

                    if let Some(job) = next {
                        let res = job.config.save_to_file(&job.path);
                        match res {
                            Ok(()) => {
                                if let Ok(mut e) = worker_shared.last_error.lock() {
                                    *e = None;
                                }
                                worker_shared
                                    .completed_writes
                                    .fetch_add(1, Ordering::Release);
                                if let Some(ref prof) = job.notify_profile {
                                    let _ = ipc::send_daemon_command(prof, WM_OP_RELOAD_CONFIG, 0);
                                }
                            }
                            Err(err) => {
                                if let Ok(mut e) = worker_shared.last_error.lock() {
                                    *e = Some(err);
                                }
                            }
                        }
                    }

                    let mut guard = worker_shared
                        .state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    guard.in_flight = false;
                    if guard.pending.is_none() {
                        worker_shared.done_cv.notify_all();
                    }
                }
            });
        Self { shared }
    }

    pub fn enqueue(
        &self,
        config: AppConfig,
        path: PathBuf,
        notify_profile: Option<RuntimeProfile>,
    ) {
        let mut guard = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.pending = Some(PendingWrite {
            config,
            path,
            notify_profile,
        });
        self.shared.cv.notify_one();
    }

    pub fn take_last_error(&self) -> Option<String> {
        self.shared
            .last_error
            .lock()
            .ok()
            .and_then(|mut g| g.take())
    }

    pub fn completed_writes(&self) -> u64 {
        self.shared.completed_writes.load(Ordering::Acquire)
    }

    pub fn shutdown(&self) {
        let mut guard = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.shutdown = true;
        self.shared.cv.notify_all();
    }

    /// Signals shutdown and waits up to `timeout` for any queued or in-flight config write to
    /// finish so closing the Settings window immediately after a change never drops persistence.
    pub fn flush_and_shutdown(&self, timeout: Duration) {
        let deadline = std::time::Instant::now() + timeout;
        let mut guard = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.shutdown = true;
        self.shared.cv.notify_all();
        while guard.pending.is_some() || guard.in_flight {
            let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) else {
                break;
            };
            if remaining.is_zero() {
                break;
            }
            let (next_guard, wait_res) = self
                .shared
                .done_cv
                .wait_timeout(guard, remaining)
                .unwrap_or_else(|e| e.into_inner());
            guard = next_guard;
            if wait_res.timed_out() {
                break;
            }
        }
    }
}

pub fn clean_process_name(name: &str) -> String {
    let trimmed = name.trim();
    let base = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed).trim();
    if base.len() >= 4 && base[base.len() - 4..].eq_ignore_ascii_case(".exe") {
        base[..base.len() - 4].to_string()
    } else {
        base.to_string()
    }
}

pub fn name_in_list(name: &str, list: &[String]) -> bool {
    let needle = clean_process_name(name);
    if needle.is_empty() {
        return false;
    }
    list.iter()
        .any(|entry| clean_process_name(entry).eq_ignore_ascii_case(&needle))
}

pub fn title_matches_any(title: &str, patterns: &[String]) -> bool {
    if title.trim().is_empty() || patterns.is_empty() {
        return false;
    }
    let hay = title.to_lowercase();
    patterns.iter().any(|p| {
        let trimmed = p.trim();
        !trimmed.is_empty() && hay.contains(&trimmed.to_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_disables_logging_and_roundtrips() {
        let cfg = AppConfig::default();
        assert!(
            !cfg.log_enabled,
            "zero-log-by-default invariant: log_enabled must default to false"
        );
        let json = serde_json::to_string_pretty(&cfg).expect("serialize");
        let parsed: AppConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn partial_or_unknown_json_tolerates_cleanly_and_defaults_log_off() {
        let raw = r#"{
            "idleTimeoutSeconds": 180,
            "uiMaterial": "mica",
            "legacyRemovedKey": true
        }"#;
        let mut parsed: AppConfig = serde_json::from_str(raw).expect("lenient deserialize");
        parsed.normalize();
        assert_eq!(parsed.idle_timeout_seconds, 180);
        assert!(!parsed.log_enabled);
        assert!(parsed.check_audio_playback);
    }

    #[test]
    fn name_matching_strips_path_and_exe_and_ignores_case() {
        let list = svec(&["Discord", "Spotify.exe"]);
        assert!(name_in_list("discord.exe", &list));
        assert!(name_in_list(r"Apps\SPOTIFY.EXE", &list));
        assert!(!name_in_list("vlc", &list));
    }

    #[test]
    fn normalize_sanitizes_nan_infinity_and_bounds() {
        for bad_threshold in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.25, 1.5] {
            let mut cfg = AppConfig {
                audio_peak_threshold: bad_threshold,
                ..AppConfig::default()
            };
            cfg.normalize();
            assert!(cfg.audio_peak_threshold.is_finite());
            assert!((cfg.audio_peak_threshold - 0.001).abs() < 1e-9);
        }

        let mut low = AppConfig {
            idle_timeout_seconds: 1,
            poll_interval_seconds: 0,
            recheck_minimize_cooldown_seconds: 1,
            max_log_size_kb: 4,
            ..AppConfig::default()
        };
        low.normalize();
        assert_eq!(low.idle_timeout_seconds, 10);
        assert_eq!(low.poll_interval_seconds, 1);
        assert_eq!(low.recheck_minimize_cooldown_seconds, 5);
        assert_eq!(low.max_log_size_kb, 32);

        let mut high = AppConfig {
            idle_timeout_seconds: 999_999,
            poll_interval_seconds: 9_999,
            recheck_minimize_cooldown_seconds: 99_999,
            audio_peak_threshold: 0.25,
            max_log_size_kb: 999_999,
            ..AppConfig::default()
        };
        high.normalize();
        assert_eq!(high.idle_timeout_seconds, 86_400);
        assert_eq!(high.poll_interval_seconds, 300);
        assert_eq!(high.recheck_minimize_cooldown_seconds, 3_600);
        assert!((high.audio_peak_threshold - 0.25).abs() < 1e-9);
        assert_eq!(high.max_log_size_kb, 16_384);
    }

    #[test]
    fn save_to_file_atomic_leaves_no_tmp_and_load_nonexistent_writes_nothing() {
        let dir = std::env::temp_dir().join(format!(
            "oledprotect_cfg_test_{}_{}",
            std::process::id(),
            ipc::now_unix_ms()
        ));
        let path = dir.join("config.json");

        // Loading a nonexistent path must NOT create directories or files.
        let default_loaded = AppConfig::load_from_file(&path).expect("load default");
        assert!(!dir.exists());
        assert!(!default_loaded.log_enabled);

        let cfg = AppConfig {
            idle_timeout_seconds: 1,
            audio_peak_threshold: f64::NAN,
            ..AppConfig::default()
        };
        cfg.save_to_file(&path).expect("atomic save");
        let leftover_tmps: Vec<_> = fs::read_dir(&dir)
            .expect("read dir")
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(
            leftover_tmps.is_empty(),
            "atomic save left .tmp files behind"
        );

        let loaded = AppConfig::load_from_file(&path).expect("reload");
        assert_eq!(loaded.idle_timeout_seconds, 10);
        assert!((loaded.audio_peak_threshold - 0.001).abs() < 1e-9);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn coalescing_config_writer_persists_final_revision() {
        let dir = std::env::temp_dir().join(format!(
            "oledprotect_writer_test_{}_{}",
            std::process::id(),
            ipc::now_unix_ms()
        ));
        let path = dir.join("config.json");
        let writer = ConfigWriter::spawn();

        for timeout in [120u32, 180, 240, 420] {
            let cfg = AppConfig {
                idle_timeout_seconds: timeout,
                ..AppConfig::default()
            };
            writer.enqueue(cfg, path.clone(), None);
        }

        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            if let Ok(loaded) = AppConfig::load_from_file(&path)
                && loaded.idle_timeout_seconds == 420
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        let final_cfg = AppConfig::load_from_file(&path).expect("load final coalesced config");
        assert_eq!(final_cfg.idle_timeout_seconds, 420);
        assert!(writer.take_last_error().is_none());
        assert!(writer.completed_writes() >= 1);
        writer.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_to_file_skips_identical_content_writes() {
        let dir = std::env::temp_dir().join(format!(
            "oledprotect_nowrite_test_{}_{}",
            std::process::id(),
            ipc::now_unix_ms()
        ));
        let path = dir.join("config.json");
        let cfg = AppConfig::default();
        cfg.save_to_file(&path).expect("initial save");
        let mtime1 = fs::metadata(&path).expect("meta 1").modified().expect("m1");

        std::thread::sleep(Duration::from_millis(30));
        cfg.save_to_file(&path).expect("identical save should skip");
        let mtime2 = fs::metadata(&path).expect("meta 2").modified().expect("m2");
        assert_eq!(
            mtime1, mtime2,
            "identical config save must not rewrite file on disk"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_settings_only_preserves_rules_tags_filters_and_deleted_presets() {
        let mut cfg = AppConfig::default();
        // Ships with exactly one preset named Default
        assert_eq!(cfg.presets.len(), 1);
        assert_eq!(cfg.presets[0].name, "Default");

        // User modifies settings, adds custom rule/tag/filter, and deletes the Default preset
        cfg.idle_timeout_seconds = 900;
        cfg.poll_interval_seconds = 15;
        cfg.check_d3d_fullscreen = false;
        cfg.log_enabled = true;
        cfg.never_minimize_processes.push("HWInfo64".to_string());
        cfg.app_tags
            .insert("HWInfo64".to_string(), vec!["Utilities".to_string()]);
        cfg.ignore_music_browser_title_patterns
            .push("CustomRadio".to_string());
        assert!(cfg.delete_preset("default"));
        assert!(cfg.presets.is_empty());

        // Reset settings only
        cfg.reset_settings_only();

        // Application settings restored
        assert_eq!(cfg.idle_timeout_seconds, 300);
        assert_eq!(cfg.poll_interval_seconds, 5);
        assert!(cfg.check_d3d_fullscreen);
        assert!(!cfg.log_enabled);

        // User rules, tags, filters, and deleted preset state preserved!
        assert!(
            cfg.never_minimize_processes
                .contains(&"HWInfo64".to_string())
        );
        assert_eq!(
            cfg.app_tags.get("HWInfo64"),
            Some(&vec!["Utilities".to_string()])
        );
        assert!(
            cfg.ignore_music_browser_title_patterns
                .contains(&"CustomRadio".to_string())
        );
        assert!(
            cfg.presets.is_empty(),
            "reset_settings_only must not resurrect deleted Default preset"
        );

        // Verify JSON round-trip also keeps deleted Default preset absent
        let json = serde_json::to_string_pretty(&cfg).expect("serialize");
        let reloaded: AppConfig = serde_json::from_str(&json).expect("reload");
        assert!(reloaded.presets.is_empty());
    }

    #[test]
    fn preset_save_apply_and_delete_roundtrip() {
        let mut cfg = AppConfig::default();
        cfg.never_minimize_processes.push("Taskmgr".to_string());
        let id = cfg
            .save_current_as_preset("Work Mode")
            .expect("save preset");
        assert_eq!(cfg.presets.len(), 2);

        cfg.never_minimize_processes.clear();
        assert!(cfg.apply_preset(&id));
        assert!(
            cfg.never_minimize_processes
                .contains(&"Taskmgr".to_string())
        );
        assert_eq!(cfg.active_preset_id.as_deref(), Some(id.as_str()));

        assert!(cfg.delete_preset(&id));
        assert_eq!(cfg.presets.len(), 1);
        assert!(cfg.active_preset_id.is_none());
    }

    #[test]
    fn window_and_tray_defaults_roundtrip_normalize_and_reset() {
        let mut cfg = AppConfig::default();
        assert!(!cfg.close_to_quit);
        assert!(!cfg.minimize_to_tray);
        assert!(!cfg.start_minimized_to_tray);
        assert!(!cfg.always_on_top);
        assert!(cfg.remember_window_bounds);
        assert!(cfg.window_bounds.is_none());

        // None window_bounds is omitted cleanly from serialized JSON.
        let default_json = serde_json::to_string_pretty(&cfg).expect("serialize default");
        assert!(!default_json.contains("windowBounds"));

        // Degenerate bounds are cleared by normalize().
        cfg.window_bounds = Some(SavedWindowBounds {
            x: 100,
            y: 100,
            width: 50,
            height: 50,
            maximized: false,
        });
        cfg.normalize();
        assert!(cfg.window_bounds.is_none());

        // Valid bounds round-trip cleanly and reset_settings_only restores defaults.
        cfg.close_to_quit = true;
        cfg.minimize_to_tray = true;
        cfg.start_minimized_to_tray = true;
        cfg.always_on_top = true;
        cfg.remember_window_bounds = false;
        cfg.window_bounds = Some(SavedWindowBounds {
            x: -1400,
            y: 120,
            width: 1120,
            height: 760,
            maximized: true,
        });

        let json = serde_json::to_string_pretty(&cfg).expect("serialize custom");
        let reloaded: AppConfig = serde_json::from_str(&json).expect("deserialize custom");
        assert_eq!(reloaded, cfg);

        cfg.reset_settings_only();
        assert!(!cfg.close_to_quit);
        assert!(!cfg.minimize_to_tray);
        assert!(!cfg.start_minimized_to_tray);
        assert!(!cfg.always_on_top);
        assert!(cfg.remember_window_bounds);
        assert!(cfg.window_bounds.is_none());
    }

    #[test]
    fn flush_and_shutdown_completes_queued_write_before_returning() {
        let dir = std::env::temp_dir().join(format!(
            "oledprotect_flush_test_{}_{}",
            std::process::id(),
            ipc::now_unix_ms()
        ));
        let path = dir.join("config.json");
        let writer = ConfigWriter::spawn();

        let cfg = AppConfig {
            always_on_top: true,
            window_bounds: Some(SavedWindowBounds {
                x: 240,
                y: 160,
                width: 1080,
                height: 740,
                maximized: false,
            }),
            ..AppConfig::default()
        };
        writer.enqueue(cfg.clone(), path.clone(), None);
        writer.flush_and_shutdown(Duration::from_secs(2));

        let loaded = AppConfig::load_from_file(&path).expect("flushed config must exist");
        assert!(loaded.always_on_top);
        assert_eq!(loaded.window_bounds, cfg.window_bounds);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn quiet_buffer_and_idle_taskbar_check_config_defaults_clamp_and_reset() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.activity_buffer_seconds, 600);
        assert_eq!(cfg.idle_taskbar_check_seconds, 900);

        // Old JSON without the new fields deserializes cleanly with defaults.
        let legacy_json = r#"{"idleTimeoutSeconds": 180}"#;
        let parsed: AppConfig = serde_json::from_str(legacy_json).expect("deserialize");
        assert_eq!(parsed.idle_timeout_seconds, 180);
        assert_eq!(parsed.activity_buffer_seconds, 600);
        assert_eq!(parsed.idle_taskbar_check_seconds, 900);

        // Out-of-range values clamp cleanly.
        cfg.activity_buffer_seconds = 9_999;
        cfg.idle_taskbar_check_seconds = 10;
        cfg.normalize();
        assert_eq!(cfg.activity_buffer_seconds, 1_800);
        assert_eq!(cfg.idle_taskbar_check_seconds, 60);

        // Zero activity buffer is allowed (immediate countdown).
        cfg.activity_buffer_seconds = 0;
        cfg.idle_taskbar_check_seconds = 9_999;
        cfg.normalize();
        assert_eq!(cfg.activity_buffer_seconds, 0);
        assert_eq!(cfg.idle_taskbar_check_seconds, 3_600);

        // reset_settings_only restores defaults.
        cfg.reset_settings_only();
        assert_eq!(cfg.activity_buffer_seconds, 600);
        assert_eq!(cfg.idle_taskbar_check_seconds, 900);
    }
}
