// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect v4.0 configuration model, lazy atomic persistence (unique temp + MoveFileExW),
// and off-thread coalescing ConfigWriter (zero UI-thread disk blocking).

use crate::ipc::{self, WM_OP_RELOAD_CONFIG};
use crate::profile::RuntimeProfile;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub idle_timeout_seconds: u32,
    pub poll_interval_seconds: u32,
    pub recheck_minimize_cooldown_seconds: u32,
    pub audio_peak_threshold: f64,
    pub show_tray_icon: bool,
    pub log_enabled: bool,
    #[serde(rename = "maxLogSizeKB")]
    pub max_log_size_kb: u32,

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
}

fn svec(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            idle_timeout_seconds: 300,
            poll_interval_seconds: 5,
            recheck_minimize_cooldown_seconds: 60,
            audio_peak_threshold: 0.001,
            show_tray_icon: true,
            log_enabled: false,
            max_log_size_kb: 512,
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
            never_block_processes: svec(&["Discord", "DiscordPTB", "DiscordCanary"]),
            ignore_audio_from_processes: svec(&[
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
            ]),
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
            capture_recording_processes: svec(&[
                "obs64",
                "obs32",
                "Streamlabs OBS",
                "Streamlabs Desktop",
                "XSplit.Core",
                "bdcam",
                "CamRecorder",
                "Loom",
            ]),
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
        }
    }
}

impl AppConfig {
    pub fn normalize(&mut self) {
        self.idle_timeout_seconds = self.idle_timeout_seconds.clamp(10, 86_400);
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
    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        let mut normalized = self.clone();
        normalized.normalize();
        let json = serde_json::to_string_pretty(&normalized).map_err(|e| e.to_string())?;
        atomic_write_bytes(path, format!("{json}\n").as_bytes())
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

struct WriterShared {
    pending: Mutex<Option<PendingWrite>>,
    shutdown: Mutex<bool>,
    last_error: Mutex<Option<String>>,
    completed_writes: AtomicU64,
    cv: Condvar,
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
            pending: Mutex::new(None),
            shutdown: Mutex::new(false),
            last_error: Mutex::new(None),
            completed_writes: AtomicU64::new(0),
            cv: Condvar::new(),
        });
        let worker_shared = Arc::clone(&shared);
        let _ = std::thread::Builder::new()
            .name("oledprotect-cfg-writer".to_string())
            .spawn(move || {
                loop {
                    let next = {
                        let mut guard = worker_shared
                            .pending
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        while guard.is_none() {
                            if *worker_shared
                                .shutdown
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                            {
                                return;
                            }
                            guard = worker_shared
                                .cv
                                .wait(guard)
                                .unwrap_or_else(|e| e.into_inner());
                        }
                        guard.take()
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
                }
            });
        Self { shared }
    }

    pub fn enqueue(&self, config: AppConfig, path: PathBuf, notify_profile: Option<RuntimeProfile>) {
        if let Ok(mut guard) = self.shared.pending.lock() {
            *guard = Some(PendingWrite {
                config,
                path,
                notify_profile,
            });
            self.shared.cv.notify_one();
        }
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
        if let Ok(mut s) = self.shared.shutdown.lock() {
            *s = true;
        }
        self.shared.cv.notify_all();
    }
}

pub fn clean_process_name(name: &str) -> String {
    let trimmed = name.trim();
    let base = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .trim();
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
        assert!(leftover_tmps.is_empty(), "atomic save left .tmp files behind");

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
}
