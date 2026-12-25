// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Shared UI state contracts for OLEDProtect v0.5.2 Settings (6-tab IA: Protection, Exemptions,
// Apps & Rules with 5 exact engine rules + category tags, Filters, Presets, and Live Activity).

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
    Filters,
    Presets,
    LiveActivity,
}

impl TabId {
    pub const ALL: [TabId; 6] = [
        TabId::Protection,
        TabId::Exemptions,
        TabId::AppsRules,
        TabId::Filters,
        TabId::Presets,
        TabId::LiveActivity,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Protection => "Protection",
            Self::Exemptions => "Exemptions",
            Self::AppsRules => "Apps & Rules",
            Self::Filters => "Filters",
            Self::Presets => "Presets",
            Self::LiveActivity => "Live Activity",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Protection => "Protect",
            Self::Exemptions => "Exempt",
            Self::AppsRules => "Rules",
            Self::Filters => "Filters",
            Self::Presets => "Presets",
            Self::LiveActivity => "Live",
        }
    }

    pub fn hover_help(self) -> &'static str {
        match self {
            Self::Protection => "Idle timer, auto-hide taskbar, and check timing.",
            Self::Exemptions => {
                "Automatic pauses while gaming, watching video with sound, or on calls."
            }
            Self::AppsRules => "Per-app rules, category tags, and running app picker.",
            Self::Filters => {
                "Browser music tab keywords, screen-share windows, virtual mic routers, and video players."
            }
            Self::Presets => "Switch between saved rule sets or save your current rules.",
            Self::LiveActivity => "Live idle countdown, active audio streams, and visible windows.",
        }
    }
}

/// Scope selector on the Apps & Rules page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppScope {
    MyRules,
    All,
}

/// Five exact 1-to-1 per-app rules matching `AppConfig` and the protection engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppRuleKind {
    IgnoreAudio,
    NeverBlock,
    AwakeRunning,
    AwakeFocused,
    NeverMinimize,
}

impl AppRuleKind {
    pub const ALL: [AppRuleKind; 5] = [
        AppRuleKind::IgnoreAudio,
        AppRuleKind::NeverBlock,
        AppRuleKind::AwakeRunning,
        AppRuleKind::AwakeFocused,
        AppRuleKind::NeverMinimize,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::IgnoreAudio => "Ignore audio",
            Self::NeverBlock => "Never block",
            Self::AwakeRunning => "Awake (running)",
            Self::AwakeFocused => "Awake (focused)",
            Self::NeverMinimize => "Never minimize",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::IgnoreAudio => "ignore-audio",
            Self::NeverBlock => "never-block",
            Self::AwakeRunning => "awake-running",
            Self::AwakeFocused => "awake-focused",
            Self::NeverMinimize => "never-minimize",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::IgnoreAudio => {
                "Everything still minimizes while music keeps playing in the background."
            }
            Self::NeverBlock => {
                "Audio, mic, and webcam never stop the timer — calls stay connected."
            }
            Self::AwakeRunning => {
                "Pauses protection for your entire PC while open, even in the background."
            }
            Self::AwakeFocused => {
                "Pauses protection for your entire PC only while this is your front window."
            }
            Self::NeverMinimize => {
                "All other windows still minimize and taskbar hides — only this app stays visible."
            }
        }
    }

    pub fn to_category(self) -> RuleCategory {
        match self {
            Self::IgnoreAudio => RuleCategory::MusicApps,
            Self::NeverBlock => RuleCategory::NeverBlock,
            Self::AwakeRunning => RuleCategory::RecordingApps,
            Self::AwakeFocused => RuleCategory::ExemptForeground,
            Self::NeverMinimize => RuleCategory::NeverMinimize,
        }
    }

    pub fn list(self, cfg: &AppConfig) -> &Vec<String> {
        self.to_category().list(cfg)
    }

    pub fn list_mut(self, cfg: &mut AppConfig) -> &mut Vec<String> {
        self.to_category().list_mut(cfg)
    }

    /// Returns the built-in default rule for `exe`, if `exe` is part of OLEDProtect's shipped defaults.
    pub fn default_rule_for(exe: &str) -> Option<AppRuleKind> {
        let needle = clean_process_name(exe);
        if needle.is_empty() {
            return None;
        }
        let def = AppConfig::default();
        for kind in Self::ALL {
            if kind
                .list(&def)
                .iter()
                .any(|v| clean_process_name(v).eq_ignore_ascii_case(&needle))
            {
                return Some(kind);
            }
        }
        None
    }

    /// Primary shipped apps surfaced in `My rules` by default; additional built-ins remain editable under `All`.
    pub fn is_curated_primary(exe: &str) -> bool {
        let needle = clean_process_name(exe);
        matches!(
            needle.to_lowercase().as_str(),
            "discord" | "spotify" | "applemusic" | "cider" | "obs64"
        )
    }

    /// Finds the active per-app rule currently assigned to `exe` in `cfg`, if any.
    pub fn current_rule_for(cfg: &AppConfig, exe: &str) -> Option<AppRuleKind> {
        let needle = clean_process_name(exe);
        if needle.is_empty() {
            return None;
        }
        for kind in Self::ALL {
            if kind
                .list(cfg)
                .iter()
                .any(|v| clean_process_name(v).eq_ignore_ascii_case(&needle))
            {
                return Some(kind);
            }
        }
        None
    }

    /// Cleanly assigns `raw_exe` to `self`, removing it from the other 4 per-app lists so every app
    /// has a single unambiguous rule.
    pub fn assign_exclusive(self, cfg: &mut AppConfig, raw_exe: &str) -> Option<String> {
        let cleaned = clean_process_name(raw_exe);
        if cleaned.is_empty() {
            return None;
        }
        for kind in Self::ALL {
            if kind != self {
                kind.list_mut(cfg)
                    .retain(|v| !clean_process_name(v).eq_ignore_ascii_case(&cleaned));
            }
        }
        let target = self.list_mut(cfg);
        if !target
            .iter()
            .any(|v| clean_process_name(v).eq_ignore_ascii_case(&cleaned))
        {
            target.push(cleaned.clone());
        }
        Some(cleaned)
    }

    /// Removes `raw_exe` from all 5 per-app rule lists and clears its user tags.
    pub fn remove_from_all(cfg: &mut AppConfig, raw_exe: &str) -> Option<String> {
        let cleaned = clean_process_name(raw_exe);
        if cleaned.is_empty() {
            return None;
        }
        for kind in Self::ALL {
            kind.list_mut(cfg)
                .retain(|v| !clean_process_name(v).eq_ignore_ascii_case(&cleaned));
        }
        cfg.app_tags
            .retain(|k, _| !clean_process_name(k).eq_ignore_ascii_case(&cleaned));
        Some(cleaned)
    }
}

/// Five directly editable helper filter lists on the Filters tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterField {
    MusicTabs,
    Browsers,
    ScreenShare,
    IgnoredMics,
    VideoPlayers,
}

impl FilterField {
    pub const ALL: [FilterField; 5] = [
        FilterField::MusicTabs,
        FilterField::Browsers,
        FilterField::ScreenShare,
        FilterField::IgnoredMics,
        FilterField::VideoPlayers,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::MusicTabs => "music-tabs",
            Self::Browsers => "browsers",
            Self::ScreenShare => "screen-share",
            Self::IgnoredMics => "ignored-mics",
            Self::VideoPlayers => "video-players",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::MusicTabs => "Browser music tabs",
            Self::Browsers => "Recognized browsers",
            Self::ScreenShare => "Screen-share windows",
            Self::IgnoredMics => "Virtual mic routers",
            Self::VideoPlayers => "Silent fullscreen video players",
        }
    }

    pub fn is_process_list(self) -> bool {
        matches!(
            self,
            Self::Browsers | Self::IgnoredMics | Self::VideoPlayers
        )
    }

    pub fn to_category(self) -> RuleCategory {
        match self {
            Self::MusicTabs => RuleCategory::MusicBrowserTitles,
            Self::Browsers => RuleCategory::Browsers,
            Self::ScreenShare => RuleCategory::ScreenShareTitles,
            Self::IgnoredMics => RuleCategory::IgnoreMicApps,
            Self::VideoPlayers => RuleCategory::VideoPlayers,
        }
    }

    pub fn list(self, cfg: &AppConfig) -> &Vec<String> {
        self.to_category().list(cfg)
    }

    pub fn list_mut(self, cfg: &mut AppConfig) -> &mut Vec<String> {
        self.to_category().list_mut(cfg)
    }
}

/// Complete catalog of all 10 underlying `AppConfig` process/title lists.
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
            Self::NeverBlock => "Never block",
            Self::MusicApps => "Ignore audio",
            Self::RecordingApps => "Awake (running)",
            Self::NeverMinimize => "Never minimize",
            Self::IgnoreMicApps => "Virtual mic routers",
            Self::ExemptForeground => "Awake (focused)",
            Self::Browsers => "Recognized browsers",
            Self::MusicBrowserTitles => "Browser music tabs",
            Self::VideoPlayers => "Silent fullscreen video players",
            Self::ScreenShareTitles => "Screen-share windows",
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

    pub fn conflicting_categories(self) -> &'static [RuleCategory] {
        match self {
            Self::NeverBlock => &[
                Self::ExemptForeground,
                Self::RecordingApps,
                Self::VideoPlayers,
                Self::NeverMinimize,
            ],
            Self::MusicApps => &[Self::VideoPlayers, Self::ExemptForeground],
            Self::RecordingApps => &[Self::NeverBlock],
            Self::NeverMinimize => &[Self::NeverBlock],
            Self::ExemptForeground => &[Self::NeverBlock, Self::MusicApps],
            Self::VideoPlayers => &[Self::NeverBlock, Self::MusicApps],
            _ => &[],
        }
    }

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
    DrawerManual,
    FilterAdd(FilterField),
    NewTag,
    PresetName,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalKind {
    ResetDefaults,
    Uninstall,
    SavePreset,
    TagEditor,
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
    pub data_dir_exists: bool,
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
    fn five_app_rules_assign_exclusively_without_duplicates() {
        let mut cfg = AppConfig::default();
        assert_eq!(
            AppRuleKind::current_rule_for(&cfg, "Spotify.exe"),
            Some(AppRuleKind::IgnoreAudio)
        );
        assert_eq!(
            AppRuleKind::default_rule_for("Spotify"),
            Some(AppRuleKind::IgnoreAudio)
        );

        let moved = AppRuleKind::AwakeFocused
            .assign_exclusive(&mut cfg, r"Apps\Spotify.exe")
            .expect("assign");
        assert_eq!(moved, "Spotify");
        assert_eq!(
            AppRuleKind::current_rule_for(&cfg, "Spotify"),
            Some(AppRuleKind::AwakeFocused)
        );
        assert!(
            !AppRuleKind::IgnoreAudio
                .list(&cfg)
                .iter()
                .any(|v| v.eq_ignore_ascii_case("Spotify"))
        );
    }

    #[test]
    fn conflicting_categories_are_symmetric() {
        for a in RuleCategory::ALL {
            for b in a.conflicting_categories() {
                assert!(
                    b.conflicting_categories().contains(&a),
                    "{a:?} conflicts with {b:?} but not vice versa"
                );
            }
        }
    }

    #[test]
    fn all_ten_categories_split_cleanly_between_five_rules_and_five_filters() {
        assert_eq!(
            AppRuleKind::ALL.len() + FilterField::ALL.len(),
            RuleCategory::ALL.len()
        );
        let mut covered = Vec::new();
        for r in AppRuleKind::ALL {
            covered.push(r.to_category());
        }
        for f in FilterField::ALL {
            covered.push(f.to_category());
        }
        for c in RuleCategory::ALL {
            assert!(covered.contains(&c), "{c:?} not covered");
        }
    }
}
