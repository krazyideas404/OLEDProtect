// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Shared UI state contracts for StillGuard v3.0 (4 consolidated tabs, 10 unified Apps & Media categories,
// off-thread TelemetrySnapshot, 20-step Undo ring buffer, and confirmation modals).

use crate::config::AppConfig;
use crate::engine::ActivityReport;
use crate::ipc::RuntimeState;
use gpui::SharedString;
use std::collections::BTreeMap;

/// 4 consolidated top-level Cider Mini-Rail destinations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TabId {
    Protection,
    Exemptions,
    AppsMedia,
    SystemLive,
}

impl TabId {
    pub const ALL: [TabId; 4] = [
        TabId::Protection,
        TabId::Exemptions,
        TabId::AppsMedia,
        TabId::SystemLive,
    ];

    pub fn index(self) -> usize {
        match self {
            TabId::Protection => 0,
            TabId::Exemptions => 1,
            TabId::AppsMedia => 2,
            TabId::SystemLive => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TabId::Protection => "Protection",
            TabId::Exemptions => "Exemptions",
            TabId::AppsMedia => "Apps & Media",
            TabId::SystemLive => "System & Live",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            TabId::Protection => "Guard",
            TabId::Exemptions => "Smart",
            TabId::AppsMedia => "Rules",
            TabId::SystemLive => "System",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            TabId::Protection => "Protection",
            TabId::Exemptions => "Smart Exemptions",
            TabId::AppsMedia => "Apps & Media",
            TabId::SystemLive => "System & Live Monitor",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            TabId::Protection => {
                "Idle timeout, Windows taskbar auto-hide, and background sweep cadence."
            }
            TabId::Exemptions => {
                "Choose which live activities keep your OLED display awake automatically."
            }
            TabId::AppsMedia => {
                "Unified visual picker for App Rules, Music Tabs, Browsers, Video Players & Screen Share."
            }
            TabId::SystemLive => {
                "Real-time Raw Input diagnostics, OLED Mica-Glass material, boot startup & clean install."
            }
        }
    }
}

/// All 10 visual rule lists unified under the single `Apps & Media` Master-Detail tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleCategory {
    NeverBlock,
    MusicApps,
    Recording,
    NeverMinimize,
    MicUtilities,
    FocusedExempt,
    MusicTabs,
    Browsers,
    VideoPlayers,
    ScreenShare,
}

impl RuleCategory {
    pub const APP_GROUP: [RuleCategory; 6] = [
        RuleCategory::NeverBlock,
        RuleCategory::MusicApps,
        RuleCategory::Recording,
        RuleCategory::NeverMinimize,
        RuleCategory::MicUtilities,
        RuleCategory::FocusedExempt,
    ];

    pub const MEDIA_GROUP: [RuleCategory; 4] = [
        RuleCategory::MusicTabs,
        RuleCategory::Browsers,
        RuleCategory::VideoPlayers,
        RuleCategory::ScreenShare,
    ];

    pub fn id(self) -> &'static str {
        match self {
            RuleCategory::NeverBlock => "never-block",
            RuleCategory::MusicApps => "music-apps",
            RuleCategory::Recording => "recording",
            RuleCategory::NeverMinimize => "never-minimize",
            RuleCategory::MicUtilities => "mic-utilities",
            RuleCategory::FocusedExempt => "focused-exempt",
            RuleCategory::MusicTabs => "music-tabs",
            RuleCategory::Browsers => "browsers",
            RuleCategory::VideoPlayers => "video-players",
            RuleCategory::ScreenShare => "screen-share",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RuleCategory::NeverBlock => "Never Block",
            RuleCategory::MusicApps => "Music Apps",
            RuleCategory::Recording => "Recording",
            RuleCategory::NeverMinimize => "Never Minimize",
            RuleCategory::MicUtilities => "Mic Utilities",
            RuleCategory::FocusedExempt => "Focused Exempt",
            RuleCategory::MusicTabs => "Music Tabs",
            RuleCategory::Browsers => "Browsers",
            RuleCategory::VideoPlayers => "Video Players",
            RuleCategory::ScreenShare => "Screen Share",
        }
    }

    pub fn is_process_list(self) -> bool {
        !matches!(self, RuleCategory::MusicTabs | RuleCategory::ScreenShare)
    }

    pub fn explanation(self) -> &'static str {
        match self {
            RuleCategory::NeverBlock => {
                "Checked apps (like Discord) NEVER block minimization across audio, mic, webcam, or focus checks."
            }
            RuleCategory::MusicApps => {
                "Checked music players minimize when idle while your music keeps playing seamlessly in the background."
            }
            RuleCategory::Recording => {
                "Running capture studios (OBS, Streamlabs, Loom) keep your OLED screen awake while recording."
            }
            RuleCategory::NeverMinimize => {
                "Checked apps are skipped during idle sweeps — useful for a reference window on a secondary screen."
            }
            RuleCategory::MicUtilities => {
                "Always-on audio routers (NVIDIA Broadcast, Krisp, Voicemeeter, WaveLink) will not falsely trigger call protection."
            }
            RuleCategory::FocusedExempt => {
                "Explicit apps kept open whenever they are your active foreground window."
            }
            RuleCategory::MusicTabs => {
                "Browser tabs whose title contains a checked keyword (Spotify, YouTube Music, Discord, SoundCloud) still minimize on idle."
            }
            RuleCategory::Browsers => {
                "Recognized web browsers inspected for video playback vs. music-only tabs."
            }
            RuleCategory::VideoPlayers => {
                "Dedicated video players (VLC, mpv, Plex, Stremio) eligible for silent fullscreen exemption."
            }
            RuleCategory::ScreenShare => {
                "Visible window title phrases indicating an active Zoom or browser screen-sharing session."
            }
        }
    }

    pub fn list(self, cfg: &AppConfig) -> &Vec<String> {
        match self {
            RuleCategory::NeverBlock => &cfg.never_block_processes,
            RuleCategory::MusicApps => &cfg.ignore_audio_from_processes,
            RuleCategory::Recording => &cfg.capture_recording_processes,
            RuleCategory::NeverMinimize => &cfg.never_minimize_processes,
            RuleCategory::MicUtilities => &cfg.ignore_microphone_from_processes,
            RuleCategory::FocusedExempt => &cfg.exempt_foreground_processes,
            RuleCategory::MusicTabs => &cfg.ignore_music_browser_title_patterns,
            RuleCategory::Browsers => &cfg.browser_processes,
            RuleCategory::VideoPlayers => &cfg.video_player_processes,
            RuleCategory::ScreenShare => &cfg.screen_share_window_title_patterns,
        }
    }

    pub fn list_mut(self, cfg: &mut AppConfig) -> &mut Vec<String> {
        match self {
            RuleCategory::NeverBlock => &mut cfg.never_block_processes,
            RuleCategory::MusicApps => &mut cfg.ignore_audio_from_processes,
            RuleCategory::Recording => &mut cfg.capture_recording_processes,
            RuleCategory::NeverMinimize => &mut cfg.never_minimize_processes,
            RuleCategory::MicUtilities => &mut cfg.ignore_microphone_from_processes,
            RuleCategory::FocusedExempt => &mut cfg.exempt_foreground_processes,
            RuleCategory::MusicTabs => &mut cfg.ignore_music_browser_title_patterns,
            RuleCategory::Browsers => &mut cfg.browser_processes,
            RuleCategory::VideoPlayers => &mut cfg.video_player_processes,
            RuleCategory::ScreenShare => &mut cfg.screen_share_window_title_patterns,
        }
    }

    pub fn total_rule_count(cfg: &AppConfig) -> usize {
        Self::APP_GROUP
            .iter()
            .chain(Self::MEDIA_GROUP.iter())
            .map(|c| c.list(cfg).len())
            .sum()
    }
}

/// Snapshot computed off the GPUI UI thread (background executor) every 1 second.
#[derive(Debug, Clone)]
pub struct TelemetrySnapshot {
    pub idle_secs: f64,
    pub os_idle_secs: f64,
    pub filtered_phantom_count: u64,
    pub report: ActivityReport,
    pub taskbar_auto_hide: bool,
    pub is_installed: bool,
    pub daemon_state: Option<RuntimeState>,
    pub daemon_connected: bool,
    pub running_apps: BTreeMap<String, String>,
}

/// Snapshot pushed onto the 20-step Instant Auto-Apply undo stack.
#[derive(Debug, Clone)]
pub struct UndoEntry {
    pub label: String,
    pub prev_config: AppConfig,
    pub prev_taskbar: bool,
    pub prev_startup: bool,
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
            title: "HOVER ANY SETTING".into(),
            body: "Move your cursor over any toggle, slider, preset, rule, or button for an instant plain-English OLED explanation.".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveInput {
    None,
    GlobalSearch,
    RuleFilter,
    RuleAdd,
}
