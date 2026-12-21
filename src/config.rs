// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// StillGuard configuration persistence, schema normalization, and rotating activity log.

use serde::{Deserialize, Deserializer, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Surface backdrop material for the GPUI Settings window (Pure OLED Black core + Win11 DWM translucency).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum UiMaterial {
    /// Pure #000000 OLED core with smoked Windows 11 MicaAltBackdrop translucency (default).
    #[default]
    Mica,
    /// Apple Liquid Glass frosted smoked obsidian over Windows 11 Blurred acrylic.
    Glass,
    /// True 0-nit #000000 Opaque OLED Black.
    Oled,
}

impl UiMaterial {
    pub fn next(self) -> Self {
        match self {
            UiMaterial::Mica => UiMaterial::Glass,
            UiMaterial::Glass => UiMaterial::Oled,
            UiMaterial::Oled => UiMaterial::Mica,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            UiMaterial::Mica => "Mica",
            UiMaterial::Glass => "Glass",
            UiMaterial::Oled => "#000",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            UiMaterial::Mica => "OLED Mica-Glass",
            UiMaterial::Glass => "Liquid Acrylic",
            UiMaterial::Oled => "Pure #000000 OLED",
        }
    }
}

fn deserialize_ui_material_lenient<'de, D>(deserializer: D) -> Result<UiMaterial, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<String>::deserialize(deserializer)?;
    Ok(match raw.as_deref().map(str::trim) {
        Some(s) if s.eq_ignore_ascii_case("glass") => UiMaterial::Glass,
        Some(s) if s.eq_ignore_ascii_case("oled") => UiMaterial::Oled,
        _ => UiMaterial::Mica,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub idle_timeout_seconds: u32,
    pub poll_interval_seconds: u32,
    pub recheck_minimize_cooldown_seconds: u32,
    pub audio_peak_threshold: f64,
    pub show_tray_icon: bool,
    #[serde(default, deserialize_with = "deserialize_ui_material_lenient")]
    pub ui_material: UiMaterial,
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
            ui_material: UiMaterial::Mica,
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

    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut parsed: AppConfig = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        parsed.normalize();
        Ok(parsed)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        let mut normalized = self.clone();
        normalized.normalize();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }
        let pretty = serde_json::to_string_pretty(&normalized).map_err(|e| e.to_string())?;
        let mut tmp_os = path.as_os_str().to_os_string();
        tmp_os.push(".tmp");
        let tmp_path = PathBuf::from(tmp_os);
        fs::write(&tmp_path, format!("{pretty}\n")).map_err(|e| e.to_string())?;
        if fs::rename(&tmp_path, path).is_err() {
            let _ = fs::remove_file(path);
            fs::rename(&tmp_path, path).map_err(|e| {
                let _ = fs::remove_file(&tmp_path);
                e.to_string()
            })?;
        }
        Ok(())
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
    if let Ok(meta) = fs::metadata(log_path)
        && meta.len() > max_bytes
    {
        let old_path = log_path.with_extension("log.old");
        let _ = fs::remove_file(&old_path);
        let _ = fs::rename(log_path, &old_path);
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
        let mut cfg = AppConfig {
            idle_timeout_seconds: 1,
            poll_interval_seconds: 0,
            recheck_minimize_cooldown_seconds: 1,
            audio_peak_threshold: -1.0,
            max_log_size_kb: 4,
            ..AppConfig::default()
        };
        cfg.normalize();
        assert_eq!(cfg.idle_timeout_seconds, 10);
        assert_eq!(cfg.poll_interval_seconds, 1);
        assert_eq!(cfg.recheck_minimize_cooldown_seconds, 5);
        assert!((cfg.audio_peak_threshold - 0.001).abs() < 1e-9);
        assert_eq!(cfg.max_log_size_kb, 32);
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

    #[test]
    fn legacy_28_key_config_deserializes_with_default_material() {
        let raw = include_str!("../config.json");
        let mut obj: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(raw).expect("parse config.json as map");
        assert!(obj.remove("uiMaterial").is_some());
        assert_eq!(obj.len(), 28, "legacy v2 schema must have exactly 28 keys");

        let legacy_json = serde_json::to_string(&obj).expect("serialize 28-key v2 config");
        let parsed: AppConfig =
            serde_json::from_str(&legacy_json).expect("deserialize legacy 28-key config");
        assert_eq!(parsed.ui_material, UiMaterial::Mica);
        assert_eq!(parsed, AppConfig::default());
    }

    #[test]
    fn normalize_sanitizes_nan_infinity_and_out_of_range() {
        for bad_threshold in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.25, 1.5] {
            let mut cfg = AppConfig {
                audio_peak_threshold: bad_threshold,
                ..AppConfig::default()
            };
            cfg.normalize();
            assert!(cfg.audio_peak_threshold.is_finite());
            assert!((cfg.audio_peak_threshold - 0.001).abs() < 1e-9);
        }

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
    fn deserialize_ui_material_lenient_handles_null_case_and_unknown() {
        let cases = [
            (r#"{"uiMaterial": null}"#, UiMaterial::Mica),
            (r#"{"uiMaterial": "GLASS"}"#, UiMaterial::Glass),
            (r#"{"uiMaterial": "  oled  "}"#, UiMaterial::Oled),
            (r#"{"uiMaterial": "mica"}"#, UiMaterial::Mica),
            (r#"{"uiMaterial": "unexpected_value"}"#, UiMaterial::Mica),
        ];
        for (raw, expected) in cases {
            let parsed: AppConfig = serde_json::from_str(raw).expect("lenient deserialize");
            assert_eq!(parsed.ui_material, expected, "input: {raw}");
        }
    }

    #[test]
    fn save_to_file_atomic_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "stillguard_cfg_test_{}_{}",
            std::process::id(),
            crate::ipc::now_unix_ms()
        ));
        let path = dir.join("config.json");
        let cfg = AppConfig {
            idle_timeout_seconds: 1, // out of bounds -> should normalize to 10 on save
            ui_material: UiMaterial::Oled,
            audio_peak_threshold: f64::NAN, // should normalize to 0.001 on save
            ..AppConfig::default()
        };
        cfg.save_to_file(&path).expect("atomic save_to_file");
        assert!(!path.with_extension("json.tmp").exists());

        let loaded = AppConfig::load_from_file(&path).expect("load_from_file");
        assert_eq!(loaded.idle_timeout_seconds, 10);
        assert_eq!(loaded.ui_material, UiMaterial::Oled);
        assert!((loaded.audio_peak_threshold - 0.001).abs() < 1e-9);
        let _ = fs::remove_dir_all(&dir);
    }
}
