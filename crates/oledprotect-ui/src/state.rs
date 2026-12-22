// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Shared UI state contracts for OLEDProtect v4.0 Settings (4-tab IA + Live Task Picker)
// and the NVIDIA-inspired Setup / Uninstall GPUI wizard.

use gpui::SharedString;
use oledprotect_core::config::{AppConfig, clean_process_name};
use oledprotect_core::engine::ActivityReport;
use oledprotect_core::ipc::RuntimeState;
use oledprotect_core::platform::RunningTaskInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabId {
    Protection,
    Exemptions,
    AppsRules,
    Diagnostics,
}

impl TabId {
    pub const ALL: [TabId; 4] = [
        TabId::Protection,
        TabId::Exemptions,
        TabId::AppsRules,
        TabId::Diagnostics,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Protection => "Protection",
            Self::Exemptions => "Exemptions",
            Self::AppsRules => "Apps & Rules",
            Self::Diagnostics => "Diagnostics",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Protection => "Protect",
            Self::Exemptions => "Exempt",
            Self::AppsRules => "Rules",
            Self::Diagnostics => "Live",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Protection => "Minimize idle windows and hide static UI before burn-in occurs.",
            Self::Exemptions => {
                "Pause auto-minimize automatically while gaming, watching, or in a call."
            }
            Self::AppsRules => "Pick running apps or customize all 10 app and media rule lists.",
            Self::Diagnostics => "Live activity monitor, Windows startup, and opt-in Debug mode.",
        }
    }

    pub fn hover_help(self) -> &'static str {
        match self {
            Self::Protection => {
                "Configure idle timer, quick presets (2m / 5m / 10m), taskbar auto-hide, and timing."
            }
            Self::Exemptions => {
                "Control automatic exemptions for gaming, visible video & audio, calls, and screen recording."
            }
            Self::AppsRules => {
                "Open the live Task Picker, browse any .exe, or manage all 10 app, browser, and media categories."
            }
            Self::Diagnostics => {
                "Inspect live idle/audio/window telemetry, manage startup/uninstall (or Portable status), and toggle Debug mode."
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleCategory {
    NeverBlock,
    MusicApps,
    RecordingApps,
    NeverMinimize,
    IgnoreMicApps,
    ExemptForeground,
    Browsers,
    MusicBrowserTitles,
    VideoPlayers,
    ScreenShareTitles,
}

impl RuleCategory {
    pub const APP_GROUP: [RuleCategory; 6] = [
        RuleCategory::NeverBlock,
        RuleCategory::MusicApps,
        RuleCategory::RecordingApps,
        RuleCategory::NeverMinimize,
        RuleCategory::IgnoreMicApps,
        RuleCategory::ExemptForeground,
    ];

    pub const MEDIA_GROUP: [RuleCategory; 4] = [
        RuleCategory::Browsers,
        RuleCategory::MusicBrowserTitles,
        RuleCategory::VideoPlayers,
        RuleCategory::ScreenShareTitles,
    ];

    pub const ALL: [RuleCategory; 10] = [
        RuleCategory::NeverBlock,
        RuleCategory::MusicApps,
        RuleCategory::RecordingApps,
        RuleCategory::NeverMinimize,
        RuleCategory::IgnoreMicApps,
        RuleCategory::ExemptForeground,
        RuleCategory::Browsers,
        RuleCategory::MusicBrowserTitles,
        RuleCategory::VideoPlayers,
        RuleCategory::ScreenShareTitles,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::NeverBlock => "Never Block",
            Self::MusicApps => "Music Apps",
            Self::RecordingApps => "Recording Apps",
            Self::NeverMinimize => "Never Minimize",
            Self::IgnoreMicApps => "Ignore Mic Apps",
            Self::ExemptForeground => "Always Exempt",
            Self::Browsers => "Web Browsers",
            Self::MusicBrowserTitles => "Music Tab Titles",
            Self::VideoPlayers => "Video Players",
            Self::ScreenShareTitles => "Screen Share Titles",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::NeverBlock => "Never blocks OLED protection when idle (e.g. Discord).",
            Self::MusicApps => "Music keeps playing while windows still minimize.",
            Self::RecordingApps => "Keeps the screen awake while recording or streaming.",
            Self::NeverMinimize => "Keeps these windows visible during an OLED sweep.",
            Self::IgnoreMicApps => "Audio mixers/filters that should not look like an active call.",
            Self::ExemptForeground => "Always pauses protection while focused in the foreground.",
            Self::Browsers => "Browsers checked for active video or music tabs.",
            Self::MusicBrowserTitles => "Browser tab keywords treated as background music.",
            Self::VideoPlayers => "Dedicated video players exempt during playback.",
            Self::ScreenShareTitles => "Window title keywords indicating active screen sharing.",
        }
    }

    pub fn is_process_list(self) -> bool {
        !matches!(self, Self::MusicBrowserTitles | Self::ScreenShareTitles)
    }

    pub fn list(self, cfg: &AppConfig) -> &Vec<String> {
        match self {
            Self::NeverBlock => &cfg.never_block_processes,
            Self::MusicApps => &cfg.ignore_audio_from_processes,
            Self::RecordingApps => &cfg.capture_recording_processes,
            Self::NeverMinimize => &cfg.never_minimize_processes,
            Self::IgnoreMicApps => &cfg.ignore_microphone_from_processes,
            Self::ExemptForeground => &cfg.exempt_foreground_processes,
            Self::Browsers => &cfg.browser_processes,
            Self::MusicBrowserTitles => &cfg.ignore_music_browser_title_patterns,
            Self::VideoPlayers => &cfg.video_player_processes,
            Self::ScreenShareTitles => &cfg.screen_share_window_title_patterns,
        }
    }

    pub fn list_mut(self, cfg: &mut AppConfig) -> &mut Vec<String> {
        match self {
            Self::NeverBlock => &mut cfg.never_block_processes,
            Self::MusicApps => &mut cfg.ignore_audio_from_processes,
            Self::RecordingApps => &mut cfg.capture_recording_processes,
            Self::NeverMinimize => &mut cfg.never_minimize_processes,
            Self::IgnoreMicApps => &mut cfg.ignore_microphone_from_processes,
            Self::ExemptForeground => &mut cfg.exempt_foreground_processes,
            Self::Browsers => &mut cfg.browser_processes,
            Self::MusicBrowserTitles => &mut cfg.ignore_music_browser_title_patterns,
            Self::VideoPlayers => &mut cfg.video_player_processes,
            Self::ScreenShareTitles => &mut cfg.screen_share_window_title_patterns,
        }
    }

    /// Categories that semantically conflict with `self` for the same `.exe`, so picking an app
    /// cleanly moves it instead of leaving contradictory rules behind.
    pub fn conflicting_categories(self) -> &'static [RuleCategory] {
        match self {
            Self::NeverBlock => &[
                Self::ExemptForeground,
                Self::RecordingApps,
                Self::VideoPlayers,
            ],
            Self::MusicApps => &[Self::VideoPlayers, Self::ExemptForeground],
            Self::RecordingApps => &[Self::NeverBlock],
            Self::NeverMinimize => &[Self::NeverBlock],
            Self::ExemptForeground => &[Self::NeverBlock, Self::MusicApps],
            Self::VideoPlayers => &[Self::NeverBlock, Self::MusicApps],
            _ => &[],
        }
    }

    /// Returns all process categories that currently contain `exe_name`.
    pub fn categories_containing(cfg: &AppConfig, exe_name: &str) -> Vec<RuleCategory> {
        let needle = clean_process_name(exe_name);
        if needle.is_empty() {
            return Vec::new();
        }
        Self::ALL
            .iter()
            .copied()
            .filter(|cat| {
                cat.is_process_list()
                    && cat
                        .list(cfg)
                        .iter()
                        .any(|v| clean_process_name(v).eq_ignore_ascii_case(&needle))
            })
            .collect()
    }

    /// Cleanly assigns an `.exe` (from the Task Picker or Browse `.exe…`) into `self`, removing
    /// conflicting entries from mutually exclusive categories and returning moved-from labels.
    pub fn assign_exe_clean(
        self,
        cfg: &mut AppConfig,
        raw_exe: &str,
    ) -> Option<(String, Vec<&'static str>)> {
        let cleaned = clean_process_name(raw_exe);
        if cleaned.is_empty() {
            return None;
        }
        let mut moved_from = Vec::new();
        for other in self.conflicting_categories() {
            let list = other.list_mut(cfg);
            let before = list.len();
            list.retain(|v| !clean_process_name(v).eq_ignore_ascii_case(&cleaned));
            if list.len() != before {
                moved_from.push(other.label());
            }
        }
        let target = self.list_mut(cfg);
        if !target
            .iter()
            .any(|v| clean_process_name(v).eq_ignore_ascii_case(&cleaned))
        {
            target.push(cleaned.clone());
        }
        Some((cleaned, moved_from))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveInput {
    None,
    GlobalSearch,
    RuleFilter,
    RuleAdd,
    TaskPickerFilter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalKind {
    ResetDefaults,
    Uninstall,
}

#[derive(Debug, Clone)]
pub struct HoverInfo {
    pub title: SharedString,
    pub body: SharedString,
}

impl Default for HoverInfo {
    fn default() -> Self {
        Self {
            title: "OLEDPROTECT".into(),
            body: "Hover any control to see what it does. Every change saves automatically with Ctrl+Z undo.".into(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TelemetrySnapshot {
    pub idle_secs: f64,
    pub os_idle_secs: f64,
    pub filtered_phantom_count: u64,
    pub report: ActivityReport,
    pub taskbar_auto_hide: bool,
    pub is_installed: bool,
    pub debug_log_exists: bool,
    pub debug_log_bytes: u64,
    pub daemon_state: Option<RuntimeState>,
    pub daemon_connected: bool,
    pub running_tasks: Vec<RunningTaskInfo>,
}

#[derive(Debug, Clone)]
pub struct UndoEntry {
    pub label: String,
    pub prev_config: AppConfig,
    pub prev_taskbar: bool,
    pub prev_startup: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assign_exe_clean_resolves_conflicts_and_normalizes_path() {
        let mut cfg = AppConfig::default();
        // Spotify starts in MusicApps by default.
        assert!(
            RuleCategory::categories_containing(&cfg, "Spotify.exe")
                .contains(&RuleCategory::MusicApps)
        );

        // Assigning Spotify.exe to VideoPlayers cleanly moves it out of MusicApps.
        let (name, moved) = RuleCategory::VideoPlayers
            .assign_exe_clean(&mut cfg, r"Apps\Spotify.exe")
            .expect("assign");
        assert_eq!(name, "Spotify");
        assert_eq!(moved, vec!["Music Apps"]);
        assert!(
            !RuleCategory::categories_containing(&cfg, "Spotify")
                .contains(&RuleCategory::MusicApps)
        );
        assert!(
            RuleCategory::categories_containing(&cfg, "Spotify")
                .contains(&RuleCategory::VideoPlayers)
        );
    }
}
