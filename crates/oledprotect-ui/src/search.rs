// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Global Ctrl+K command search catalog and renderer covering all 4 OLEDProtect v4.0 tabs,
// Live Task Picker, all 10 app/media rule categories, opt-in Debug mode, and Portable mode.

use crate::components::glass_card::glass_section;
use crate::components::tooltip::{build_tooltip, info_badge};
use crate::shell::OLEDProtectShell;
use crate::state::{ActiveInput, ModalKind, RuleCategory, TabId};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};
use oledprotect_core::profile::RuntimeProfile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpandTarget {
    Timing,
    AdvSignals,
    Debug,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogVisibility {
    All,
    InstalledOnly,
    PortableOnly,
}

#[derive(Debug, Clone, Copy)]
pub struct SearchCatalogItem {
    pub title: &'static str,
    pub subtitle: &'static str,
    pub explanation: &'static str,
    pub keywords: &'static str,
    pub tab: TabId,
    pub rule_category: Option<RuleCategory>,
    pub expand: Option<ExpandTarget>,
    pub opens_modal: Option<ModalKind>,
    pub opens_task_picker: bool,
    pub visibility: CatalogVisibility,
}

pub const SEARCH_CATALOG: &[SearchCatalogItem] = &[
    // ── Protection ──────────────────────────────────────────────────────────
    SearchCatalogItem {
        title: "Idle timer",
        subtitle: "Minimize windows automatically after inactivity (2m / 5m / 10m)",
        explanation: "How long your PC must have zero genuine mouse, keyboard, controller, or exempt media activity before OLEDProtect minimizes open windows to prevent static burn-in. Default: 5 minutes.",
        keywords: "idleTimeoutSeconds timer minutes burn-in presets sweep 2m 5m 10m",
        tab: TabId::Protection,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Auto-hide taskbar",
        subtitle: "Hide the Windows taskbar when your pointer leaves the screen edge",
        explanation: "Hides static taskbar icons, Start button, and clock to prevent OLED burn-in along the bottom edge. In Installed mode, your original setting is backed up and restored on uninstall.",
        keywords: "taskbar auto hide StuckRects3 SHAppBarMessage",
        tab: TabId::Protection,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Check interval",
        subtitle: "How often OLEDProtect checks idle time and active exemptions",
        explanation: "Controls how frequently OLEDProtect evaluates idle time, WASAPI audio, controllers, webcam, and microphone state. Default is 5 seconds (~0% CPU).",
        keywords: "pollIntervalSeconds timing cadence interval sweep",
        tab: TabId::Protection,
        rule_category: None,
        expand: Some(ExpandTarget::Timing),
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Re-minimize cooldown",
        subtitle: "Minimum wait before sweeping again if a popup appears while away",
        explanation: "After minimizing open windows, OLEDProtect waits at least this many seconds before sweeping again if a notification or popup restores a window while you remain idle. Default: 60 seconds.",
        keywords: "recheckMinimizeCooldownSeconds popup cooldown timing",
        tab: TabId::Protection,
        rule_category: None,
        expand: Some(ExpandTarget::Timing),
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Minimize now",
        subtitle: "Run an OLED desktop sweep immediately to clear static windows",
        explanation: "Minimizes eligible open windows right away (respecting your Never Minimize list) and clears flashing taskbar attention alerts.",
        keywords: "minimize sweep clear desktop test now",
        tab: TabId::Protection,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Reset defaults",
        subtitle: "Restore 5-minute idle timer, exemptions, and default app rules",
        explanation: "Opens a confirmation dialog before restoring OLED-safe defaults (5-minute timer, Discord never blocks, music apps minimize). Reversible with Ctrl+Z.",
        keywords: "reset defaults restore factory undo",
        tab: TabId::Protection,
        rule_category: None,
        expand: None,
        opens_modal: Some(ModalKind::ResetDefaults),
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    // ── Exemptions ──────────────────────────────────────────────────────────
    SearchCatalogItem {
        title: "Fullscreen Direct3D games",
        subtitle: "Keep exclusive fullscreen Direct3D games open automatically",
        explanation: "Queries Windows' SHQueryUserNotificationState API for exclusive fullscreen Direct3D games so OLEDProtect never minimizes your game during cutscenes or lobbies.",
        keywords: "checkD3DFullscreen gaming fullscreen d3d directx",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Xbox & XInput controllers",
        subtitle: "Detect Xbox and Steam Input gamepads with deadzone filtering",
        explanation: "Monitors up to 4 connected XInput controllers with analog stick deadzone filtering so minor desk stick drift never defeats OLED protection.",
        keywords: "checkGamepadInput xbox xinput controller gamepad steam gaming",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "PlayStation & USB controllers",
        subtitle: "Detect DualSense, DualShock, Switch Pro, wheels, and flight sticks",
        explanation: "Uses Windows multimedia joystick APIs (winmm.dll) with analog deadzone filtering to detect non-XInput controllers, steering wheels, and HOTAS sticks.",
        keywords: "checkDirectInputControllers dualsense ps5 switch wheel hotas joystick gaming",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Videos with sound",
        subtitle: "Pause while a visible video player or browser plays audible audio",
        explanation: "Monitors Windows Core Audio (WASAPI) across active render endpoints. Paused or muted videos still minimize, while music apps and Discord never block.",
        keywords: "checkAudioPlayback audio video wasapi youtube twitch netflix",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Visible window required",
        subtitle: "Ignore audio from hidden or minimized background apps",
        explanation: "When ON (recommended), an app producing sound only pauses OLED protection if it currently has a visible, non-minimized window on your screen.",
        keywords: "requireVisibleWindowForAudio hidden minimized background audio",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Active webcam",
        subtitle: "Pause while a video call or camera app uses your webcam",
        explanation: "Reads Windows' CapabilityAccessManager ConsentStore to detect live webcam calls (Zoom, Teams, Google Meet). Apps in Never Block (like Discord) are ignored.",
        keywords: "checkWebcamActive webcam camera zoom teams meet call",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Active microphone",
        subtitle: "Pause while a voice or video call uses your microphone",
        explanation: "Detects live microphone usage while ignoring always-on audio routers (NVIDIA Broadcast, Krisp, Voicemeeter, Sonar, WaveLink) and Never Block apps.",
        keywords: "checkMicrophoneActive microphone mic voice call",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Screen recording & sharing",
        subtitle: "Pause while OBS or screen-sharing banners are active",
        explanation: "Checks your Recording Apps list (OBS Studio, Streamlabs, XSplit, Loom) and visible screen-sharing indicator banners so active recordings stay undisturbed.",
        keywords: "checkScreenRecordingAndSharing obs streamlabs capture recording share",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Presentation mode",
        subtitle: "Pause while Windows Presentation Mode is active",
        explanation: "Optional (OFF by default): defers minimization when Windows reports QUNS_PRESENTATION_MODE during slide presentations.",
        keywords: "checkPresentationMode presentation slides advanced signals",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: Some(ExpandTarget::AdvSignals),
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Keep-awake requests",
        subtitle: "Honor apps holding Windows' display-required power flag",
        explanation: "Optional (OFF by default): some browsers and launchers hold ES_DISPLAY_REQUIRED permanently even when idle, so leave OFF unless specifically needed.",
        keywords: "checkDisplayRequired ES_DISPLAY_REQUIRED power awake advanced signals",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: Some(ExpandTarget::AdvSignals),
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Silent fullscreen video",
        subtitle: "Keep fullscreen video players open even when paused or muted",
        explanation: "When ON, apps in your Video Players list stay open while fullscreen even if silent. Leave OFF (default) so paused movies still protect your OLED screen.",
        keywords: "exemptFullscreenVideoPlayersWhenSilent muted paused silent vlc mpv advanced",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: Some(ExpandTarget::AdvSignals),
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Audio sensitivity",
        subtitle: "Minimum audio peak level for active video detection",
        explanation: "Controls the WASAPI peak meter threshold required to treat a visible window as actively playing video. Default (0.001) catches quiet dialogue while ignoring silent streams.",
        keywords: "audioPeakThreshold sensitivity threshold 0.0005 0.001 0.005 0.02 advanced",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: Some(ExpandTarget::AdvSignals),
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    // ── Apps & Rules (Task Picker + All 10 Categories) ──────────────────────
    SearchCatalogItem {
        title: "Pick running app (Task Picker)",
        subtitle: "Assign any currently running app or browse an .exe cleanly",
        explanation: "Opens the live Task Picker showing running visible windows and audio apps with one-click assignment, conflict resolution, and native Browse .exe… fallback.",
        keywords: "task picker pick running app browse exe assign process live",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::NeverBlock),
        expand: None,
        opens_modal: None,
        opens_task_picker: true,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Never Block",
        subtitle: "Apps that never block OLED protection when idle (e.g. Discord)",
        explanation: "Apps in Never Block (like Discord) never prevent OLED auto-minimization across audio, microphone, webcam, or foreground checks.",
        keywords: "neverBlockProcesses discord chat block",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::NeverBlock),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Music Apps",
        subtitle: "Music keeps playing while windows still minimize",
        explanation: "Music players (Spotify, Cider, Apple Music, TIDAL, foobar2000) minimize on idle so static album art hides while audio keeps playing.",
        keywords: "ignoreAudioFromProcesses spotify cider music apple tidal foobar2000",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::MusicApps),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Recording Apps",
        subtitle: "Keeps the screen awake while recording or streaming",
        explanation: "Running capture studios (OBS Studio, Streamlabs, XSplit, Loom) keep your OLED screen awake while recording or broadcasting.",
        keywords: "captureRecordingProcesses obs64 streamlabs loom xsplit",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::RecordingApps),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Never Minimize",
        subtitle: "Keeps these windows visible during an OLED sweep",
        explanation: "Checked apps are skipped during idle sweeps — useful for a reference window on a secondary non-OLED monitor.",
        keywords: "neverMinimizeProcesses keep visible exclude sweep",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::NeverMinimize),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Ignore Mic Apps",
        subtitle: "Audio mixers/filters that should not look like an active call",
        explanation: "Always-on audio routers (NVIDIA Broadcast, Krisp, Voicemeeter, SteelSeries Sonar, WaveLink) ignored by microphone call detection.",
        keywords: "ignoreMicrophoneFromProcesses nvidia broadcast krisp voicemeeter wavelink sonar",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::IgnoreMicApps),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Always Exempt",
        subtitle: "Always pauses protection while focused in the foreground",
        explanation: "Checked apps pause OLED auto-minimization whenever they are the active foreground window.",
        keywords: "exemptForegroundProcesses foreground active focus",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::ExemptForeground),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Web Browsers",
        subtitle: "Browsers checked for active video or music tabs",
        explanation: "Recognized web browsers (Chrome, Edge, Firefox, Brave, Opera, Vivaldi, Arc, Zen) inspected against Music Tab Titles.",
        keywords: "browserProcesses chrome edge firefox brave opera vivaldi arc zen",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::Browsers),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Music Tab Titles",
        subtitle: "Browser tab keywords treated as background music",
        explanation: "Browser tabs whose title matches a checked keyword (Spotify, YouTube Music, Discord, SoundCloud) still minimize on idle.",
        keywords: "ignoreMusicBrowserTitlePatterns music tabs youtube music soundcloud tidal",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::MusicBrowserTitles),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Video Players",
        subtitle: "Dedicated video players exempt during playback",
        explanation: "Dedicated video players (VLC, mpv, Plex, Stremio, PotPlayer) recognized for video playback and silent fullscreen rules.",
        keywords: "videoPlayerProcesses vlc mpv plex stremio potplayer kodi netflix",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::VideoPlayers),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Screen Share Titles",
        subtitle: "Window title keywords indicating active screen sharing",
        explanation: "Visible window title phrases indicating an active Zoom or browser screen-sharing session so your stream stays open.",
        keywords: "screenShareWindowTitlePatterns zoom share banner meeting",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::ScreenShareTitles),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    // ── Diagnostics ─────────────────────────────────────────────────────────
    SearchCatalogItem {
        title: "Live activity monitor",
        subtitle: "Real-time idle timer, exemption status, audio sessions, and windows",
        explanation: "Inspect live idle countdown, filtered phantom HID packets, active exemptions, WASAPI audio sessions, and 0 MB GPU protection service status.",
        keywords: "diagnostics live monitor telemetry raw input phantom vram shm ipc windows audio",
        tab: TabId::Diagnostics,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Start with Windows",
        subtitle: "Launch OLEDProtect automatically when you sign in",
        explanation: "Registers a clean per-user Windows Task Scheduler logon task (OLEDProtect_AutoStart) via native COM ITaskService — zero admin rights and zero HKLM or HKCU\\Run registry writes.",
        keywords: "startup boot logon task scheduler autostart windows",
        tab: TabId::Diagnostics,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::InstalledOnly,
    },
    SearchCatalogItem {
        title: "Uninstall OLEDProtect",
        subtitle: "Stop protection, restore taskbar, and remove installed files",
        explanation: "Opens a confirmation dialog before launching clean uninstall: stops the daemon, removes OLEDProtect_AutoStart, restores your backed-up taskbar setting, and deletes all installed files.",
        keywords: "uninstall remove clean delete localappdata restore taskbar",
        tab: TabId::Diagnostics,
        rule_category: None,
        expand: None,
        opens_modal: Some(ModalKind::Uninstall),
        opens_task_picker: false,
        visibility: CatalogVisibility::InstalledOnly,
    },
    SearchCatalogItem {
        title: "Portable mode",
        subtitle: "Running standalone without changing Windows settings",
        explanation: "OLEDProtect Portable runs in an isolated namespace with zero registry writes, zero Task Scheduler entries, and zero Start Menu changes.",
        keywords: "portable standalone zero install usb isolated",
        tab: TabId::Diagnostics,
        rule_category: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::PortableOnly,
    },
    SearchCatalogItem {
        title: "Debug mode & logs",
        subtitle: "Opt-in diagnostic logging (--debug CLI or Settings toggle)",
        explanation: "Zero logs are written by default. Enable Debug mode here or start with --debug to record bounded rotating diagnostics to oledprotect-debug.log.",
        keywords: "debug --debug logEnabled maxLogSizeKB logging oledprotect-debug.log",
        tab: TabId::Diagnostics,
        rule_category: None,
        expand: Some(ExpandTarget::Debug),
        opens_modal: None,
        opens_task_picker: false,
        visibility: CatalogVisibility::All,
    },
];

pub fn search_catalog_for_mode(query: &str, is_portable: bool) -> Vec<&'static SearchCatalogItem> {
    let q = query.trim().to_lowercase();
    let terms: Vec<&str> = q.split_whitespace().collect();

    SEARCH_CATALOG
        .iter()
        .filter(|item| match item.visibility {
            CatalogVisibility::All => true,
            CatalogVisibility::InstalledOnly => !is_portable,
            CatalogVisibility::PortableOnly => is_portable,
        })
        .filter(|item| {
            if terms.is_empty() {
                return true;
            }
            let title = item.title.to_lowercase();
            let sub = item.subtitle.to_lowercase();
            let exp = item.explanation.to_lowercase();
            let kw = item.keywords.to_lowercase();
            let tab = item.tab.label().to_lowercase();
            terms.iter().all(|t| {
                title.contains(t)
                    || sub.contains(t)
                    || exp.contains(t)
                    || kw.contains(t)
                    || tab.contains(t)
            })
        })
        .collect()
}

pub fn search_catalog(query: &str, profile: &RuntimeProfile) -> Vec<&'static SearchCatalogItem> {
    search_catalog_for_mode(query, profile.is_portable())
}

pub fn render_search_results(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let matches = search_catalog(&shell.global_search, &shell.profile);
    let header = if matches.len() == 1 {
        "1 matching setting".to_string()
    } else {
        format!("{} matching settings", matches.len())
    };

    let mut rows: Vec<AnyElement> = Vec::new();
    if matches.is_empty() {
        rows.push(
            div()
                .px(px(16.0))
                .py(px(20.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary)
                        .child("No matching settings"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.text_tertiary)
                        .child("Try searching for \"idle\", \"taskbar\", \"Discord\", \"task picker\", \"controller\", \"webcam\", or \"debug\"."),
                )
                .into_any_element(),
        );
    } else {
        let p_copy = *palette;
        for (idx, item) in matches.into_iter().enumerate() {
            let item_tab = item.tab;
            let item_cat = item.rule_category;
            let item_expand = item.expand;
            let item_modal = item.opens_modal;
            let opens_picker = item.opens_task_picker;
            let title = item.title;
            let explanation = item.explanation;
            let tab_badge = if let Some(cat) = item_cat {
                format!("{} · {}", item_tab.label(), cat.label())
            } else {
                item_tab.label().to_string()
            };

            rows.push(
                div()
                    .id(SharedString::from(format!("search-hit-{idx}")))
                    .mx(px(6.0))
                    .my(px(2.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p_copy.bg_row_hover))
                    .tooltip(build_tooltip(title, explanation, p_copy))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(title.to_uppercase(), explanation, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.global_search.clear();
                        this.active_input = ActiveInput::None;
                        this.input_cursor = 0;
                        this.input_selected_all = false;
                        this.active_tab = item_tab;
                        if let Some(cat) = item_cat {
                            this.active_rule_cat = cat;
                        }
                        if opens_picker {
                            this.task_picker_open = true;
                            this.refresh_telemetry_now(cx);
                        }
                        if let Some(exp) = item_expand {
                            match exp {
                                ExpandTarget::Timing => this.expand_timing = true,
                                ExpandTarget::AdvSignals => this.expand_adv_signals = true,
                                ExpandTarget::Debug => this.expand_debug = true,
                            }
                        }
                        if let Some(modal) = item_modal {
                            this.active_modal = Some(modal);
                        }
                        this.set_hover(title.to_uppercase(), explanation, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(7.0))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.text_primary)
                                            .truncate()
                                            .child(title),
                                    )
                                    .child(info_badge(p_copy)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.text_secondary)
                                    .truncate()
                                    .child(item.subtitle),
                            ),
                    )
                    .child(
                        div()
                            .px(px(9.0))
                            .py(px(3.0))
                            .rounded_full()
                            .bg(palette.accent_soft)
                            .border_1()
                            .border_color(palette.accent_border)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.accent)
                            .flex_shrink_0()
                            .child(tab_badge),
                    )
                    .into_any_element(),
            );
        }
    }

    glass_section(&header, palette, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_catalog_covers_all_tabs_categories_and_modes() {
        for tab in TabId::ALL {
            assert!(
                SEARCH_CATALOG.iter().any(|item| item.tab == tab),
                "SEARCH_CATALOG missing coverage for tab {tab:?}"
            );
        }

        for cat in RuleCategory::ALL {
            assert!(
                SEARCH_CATALOG
                    .iter()
                    .any(|item| item.rule_category == Some(cat)),
                "SEARCH_CATALOG missing coverage for RuleCategory {cat:?}"
            );
        }

        for query in [
            "idle",
            "taskbar",
            "pollIntervalSeconds",
            "cooldown",
            "audio",
            "controller",
            "webcam",
            "microphone",
            "presentation",
            "awake",
            "discord",
            "spotify",
            "obs",
            "task picker",
            "browse",
            "diagnostics",
            "debug",
            "--debug",
            "reset",
        ] {
            assert!(
                !search_catalog_for_mode(query, false).is_empty(),
                "Installed search returned 0 matches for '{query}'"
            );
        }

        // Mode-specific visibility
        assert!(!search_catalog_for_mode("startup", false).is_empty());
        assert!(search_catalog_for_mode("startup", true).is_empty());
        assert!(!search_catalog_for_mode("uninstall", false).is_empty());
        assert!(search_catalog_for_mode("uninstall", true).is_empty());
        assert!(!search_catalog_for_mode("portable", true).is_empty());
        assert!(search_catalog_for_mode("portable", false).is_empty());

        // Zero hits for legacy removed brand, log name, or surface material tokens
        for forbidden in [
            concat!("Still", "Guard"),
            concat!("oled_protect", ".log"),
            concat!("ui", "Material"),
        ] {
            assert!(
                search_catalog_for_mode(forbidden, false).is_empty(),
                "SEARCH_CATALOG must return 0 hits for legacy query '{forbidden}'"
            );
            assert!(
                search_catalog_for_mode(forbidden, true).is_empty(),
                "Portable SEARCH_CATALOG must return 0 hits for legacy query '{forbidden}'"
            );
        }
    }
}
