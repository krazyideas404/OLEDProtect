// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// StillGuard configuration persistence, schema normalization, and rotating activity log.

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub idle_timeout_seconds: u32,
    pub poll_interval_seconds: u32,
    pub recheck_minimize_cooldown_seconds: u32,
    pub audio_peak_threshold: f64,
    pub show_tray_icon: bool,
    pub log_enabled: bool,
    #[serde(rename = "maxLogSizeKB", alias = "maxLogSizeKb")]
    pub max_log_size_kb: u32,

    pub check_audio_playback: bool,
    pub require_visible_window_for_audio: bool,
    pub check_gamepad_input: bool,
    pub check_direct_input_controllers: bool,
    #[serde(rename = "checkD3DFullscreen", alias = "checkD3dFullscreen")]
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
            log_enabled: true,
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
        if self.idle_timeout_seconds < 10 {
            self.idle_timeout_seconds = 10;
        }
        if self.poll_interval_seconds < 1 {
            self.poll_interval_seconds = 1;
        }
        if self.recheck_minimize_cooldown_seconds < 5 {
            self.recheck_minimize_cooldown_seconds = 5;
        }
        if self.audio_peak_threshold <= 0.0 {
            self.audio_peak_threshold = 0.001;
        }
        if self.max_log_size_kb < 32 {
            self.max_log_size_kb = 512;
        }
    }

    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut parsed: AppConfig = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        parsed.normalize();
        Ok(parsed)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        let mut normalized = self.clone();
        normalized.normalize();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let pretty = serde_json::to_string_pretty(&normalized).map_err(|e| e.to_string())?;
        fs::write(path, format!("{pretty}\n")).map_err(|e| e.to_string())
    }
}

pub fn clean_process_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() > 4 && trimmed[trimmed.len() - 4..].eq_ignore_ascii_case(".exe") {
        trimmed[..trimmed.len() - 4].trim().to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn name_in_list(name: &str, list: &[String]) -> bool {
    let clean = clean_process_name(name);
    if clean.is_empty() {
        return false;
    }
    list.iter()
        .any(|item| clean_process_name(item).eq_ignore_ascii_case(&clean))
}

pub fn title_matches_any(title: &str, patterns: &[String]) -> bool {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower_title = trimmed.to_lowercase();
    patterns.iter().any(|p| {
        let p = p.trim();
        !p.is_empty() && lower_title.contains(&p.to_lowercase())
    })
}

/// Resolves the directory where StillGuard stores config.json, logs, and PID files.
/// Uses the directory containing the running executable (works identically in both
/// %LOCALAPPDATA%\Programs\StillGuard installed mode and portable mode).
pub fn resolve_app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub fn append_log(log_path: &Path, cfg: &AppConfig, level: &str, message: &str) {
    if !cfg.log_enabled {
        return;
    }
    let max_bytes = u64::from(cfg.max_log_size_kb.max(32)) * 1024;
    if let Ok(meta) = fs::metadata(log_path) {
        if meta.len() > max_bytes {
            let old_path = log_path.with_extension("log.old");
            let _ = fs::remove_file(&old_path);
            let _ = fs::rename(log_path, &old_path);
        }
    }
    let ts = unix_timestamp_label();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(file, "[{ts}] [{level}] {message}");
    }
}

fn unix_timestamp_label() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Civil date/time from Unix seconds (UTC) with zero external datetime crates
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{min:02}:{sec:02}Z")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrips_json() {
        let cfg = AppConfig::default();
        let json = serde_json::to_string_pretty(&cfg).expect("serialize");
        let parsed: AppConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn name_matching_strips_exe_and_ignores_case() {
        let list = svec(&["Discord", "Spotify.exe"]);
        assert!(name_in_list("discord.exe", &list));
        assert!(name_in_list("SPOTIFY", &list));
        assert!(!name_in_list("vlc", &list));
    }

    #[test]
    fn normalize_clamps_invalid_values() {
        let mut cfg = AppConfig::default();
        cfg.idle_timeout_seconds = 1;
        cfg.poll_interval_seconds = 0;
        cfg.recheck_minimize_cooldown_seconds = 1;
        cfg.audio_peak_threshold = -1.0;
        cfg.max_log_size_kb = 4;
        cfg.normalize();
        assert_eq!(cfg.idle_timeout_seconds, 10);
        assert_eq!(cfg.poll_interval_seconds, 1);
        assert_eq!(cfg.recheck_minimize_cooldown_seconds, 5);
        assert!((cfg.audio_peak_threshold - 0.001).abs() < 1e-9);
        assert_eq!(cfg.max_log_size_kb, 512);
    }

    #[test]
    fn repo_config_json_matches_schema_keys() {
        let raw = include_str!("../config.json");
        let parsed: AppConfig = serde_json::from_str(raw).expect("parse repo config.json");
        assert_eq!(parsed, AppConfig::default());

        let repo_val: serde_json::Value = serde_json::from_str(raw).expect("repo value");
        let ser_val: serde_json::Value =
            serde_json::to_value(&parsed).expect("serialized value");
        let repo_keys: std::collections::BTreeSet<_> =
            repo_val.as_object().unwrap().keys().cloned().collect();
        let ser_keys: std::collections::BTreeSet<_> =
            ser_val.as_object().unwrap().keys().cloned().collect();
        assert_eq!(repo_keys, ser_keys);
    }
}
