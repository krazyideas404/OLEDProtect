// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Exhaustive global search catalog and results renderer covering all 4 StillGuard v3.0 tabs,
// all 29 config.json settings, and system/OLED controls.

use crate::ui::components::glass_card::glass_section;
use crate::ui::components::tooltip::{build_tooltip, info_badge};
use crate::ui::shell::StillGuardShell;
use crate::ui::state::{ActiveInput, ModalKind, RuleCategory, TabId};
use crate::ui::theme::ThemePalette;
use crate::ui::tokens;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpandTarget {
    Timing,
    AdvSignals,
    Logging,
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
}

pub const SEARCH_CATALOG: &[SearchCatalogItem] = &[
    // ── Protection ──────────────────────────────────────────────────────────
    SearchCatalogItem {
        title: "Idle Timeout",
        subtitle: "Minimize open windows automatically after inactivity (2m / 5m / 10m / 15m / 30m)",
        explanation: "How long your PC must have zero mouse, keyboard, controller, or exempt media activity before StillGuard minimizes open windows to prevent static OLED burn-in. Default: 5 minutes.",
        keywords: "idleTimeoutSeconds timer minutes burn-in presets sweep",
        tab: TabId::Protection,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Auto-Hide Windows Taskbar",
        subtitle: "Hide the Windows taskbar when your pointer leaves the screen edge",
        explanation: "Eliminates the #1 cause of OLED monitor burn-in: static taskbar icons, Start button, and clock. Backed up on install and restored cleanly on uninstall.",
        keywords: "taskbar auto hide StuckRects3 SHAppBarMessage",
        tab: TabId::Protection,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Background Check Interval",
        subtitle: "How frequently StillGuard evaluates idle time, audio, and controllers",
        explanation: "Controls how often StillGuard checks idle time, WASAPI audio, controllers, webcam, and mic status. Default is 5 seconds — responsive while using ~0% CPU.",
        keywords: "pollIntervalSeconds cadence timing sweep",
        tab: TabId::Protection,
        rule_category: None,
        expand: Some(ExpandTarget::Timing),
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Re-Minimize Cooldown",
        subtitle: "Minimum wait between sweeps if a popup appears while you stay away",
        explanation: "After minimizing open windows, StillGuard waits at least this many seconds before running another sweep if a notification or popup reappears while idle. Default: 60 seconds.",
        keywords: "recheckMinimizeCooldownSeconds popup cooldown timing",
        tab: TabId::Protection,
        rule_category: None,
        expand: Some(ExpandTarget::Timing),
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Test OLED Desktop Sweep (Minimize All Now)",
        subtitle: "Immediately minimize eligible open windows and clear taskbar flashes",
        explanation: "Runs StillGuard's window sweep right now (respecting your Never Minimize list) so you can verify how cleanly your OLED desktop clears.",
        keywords: "minimize sweep clear desktop test now",
        tab: TabId::Protection,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Reset to Recommended OLED Defaults",
        subtitle: "Restore 5-minute timeout, smart exemptions, and default app rules",
        explanation: "Opens a confirmation modal before restoring all StillGuard settings to OLED-safe defaults (5-minute timeout, Discord never blocks, music apps minimize). Reversible with Ctrl+Z.",
        keywords: "reset defaults restore factory undo",
        tab: TabId::Protection,
        rule_category: None,
        expand: None,
        opens_modal: Some(ModalKind::ResetDefaults),
    },
    // ── Smart Exemptions ────────────────────────────────────────────────────
    SearchCatalogItem {
        title: "Keep Open for Videos with Sound",
        subtitle: "Pause auto-minimize while a visible video player or browser plays audio",
        explanation: "Uses Windows Core Audio (WASAPI) across all active output devices. Muted or paused videos still minimize after the idle timeout; music apps and Discord never block.",
        keywords: "checkAudioPlayback audio video wasapi youtube twitch netflix",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Require Visible Window for Audio",
        subtitle: "Ignore audio from hidden or already-minimized background apps",
        explanation: "When ON (recommended), an app producing sound only pauses OLED protection if it currently has a visible, non-minimized window on your screen.",
        keywords: "requireVisibleWindowForAudio hidden minimized background audio",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Keep Muted Fullscreen Video Players Open",
        subtitle: "Prevent dedicated video players from minimizing when fullscreen even if silent",
        explanation: "When ON, apps in your Video Players list stay open while fullscreen even if paused or muted. Leave OFF (default) so paused movies still protect your OLED screen.",
        keywords: "exemptFullscreenVideoPlayersWhenSilent muted paused silent vlc mpv",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Audio Detection Sensitivity",
        subtitle: "WASAPI audio peak threshold for active video detection",
        explanation: "Minimum audio peak level needed to count a visible window as actively playing video. Default (0.001) catches quiet movie dialogue while ignoring silent streams.",
        keywords: "audioPeakThreshold sensitivity threshold 0.0005 0.001 0.005 0.02",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Fullscreen Direct3D Games",
        subtitle: "Keep exclusive fullscreen Direct3D games open automatically",
        explanation: "Queries Windows' SHQueryUserNotificationState API for exclusive fullscreen Direct3D games so games never minimize mid-cutscene or in lobbies.",
        keywords: "checkD3DFullscreen gaming fullscreen d3d directx",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Xbox & XInput Controllers",
        subtitle: "Detect Xbox & Steam Input gamepads with deadzone filtering",
        explanation: "Monitors up to 4 connected XInput controllers. Analog stick deadzone filtering ensures minor desk stick drift never defeats OLED protection.",
        keywords: "checkGamepadInput xbox xinput controller gamepad steam",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "PlayStation, Switch & USB Controllers",
        subtitle: "Detect DualSense, DualShock 4, Switch Pro, wheels, and flight sticks",
        explanation: "Uses Windows multimedia joystick APIs (winmm.dll) with analog deadzone filtering to detect non-XInput controllers, racing wheels, and HOTAS sticks.",
        keywords: "checkDirectInputControllers dualsense ps5 switch wheel hotas joystick",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Active Webcam Protection",
        subtitle: "Pause auto-minimize while a video call uses your webcam",
        explanation: "Reads Windows' CapabilityAccessManager ConsentStore to detect live webcam calls (Zoom, Teams, Google Meet). Apps in Never Block (like Discord) are ignored.",
        keywords: "checkWebcamActive webcam camera zoom teams meet call",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Active Microphone Protection",
        subtitle: "Pause auto-minimize while a call app uses your microphone",
        explanation: "Detects live microphone usage while ignoring always-on mic utilities (NVIDIA Broadcast, Krisp, Voicemeeter, Sonar, WaveLink) and Never Block apps.",
        keywords: "checkMicrophoneActive microphone mic voice call",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Screen Recording & Screen Sharing",
        subtitle: "Pause while OBS/capture studios run or screen-sharing banners show",
        explanation: "Checks your Recording Apps list (OBS Studio, Streamlabs, XSplit, Loom) and visible screen-sharing indicator banners so active recordings are undisturbed.",
        keywords: "checkScreenRecordingAndSharing obs streamlabs capture recording share",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Respect Windows Presentation Mode",
        subtitle: "Pause auto-minimize while Windows Presentation Mode is active",
        explanation: "Optional (OFF by default): defers minimization when Windows reports Presentation Mode (QUNS_PRESENTATION_MODE).",
        keywords: "checkPresentationMode presentation slides advanced",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: Some(ExpandTarget::AdvSignals),
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Respect 'Keep Display Awake' Requests",
        subtitle: "Honor apps holding Windows' ES_DISPLAY_REQUIRED power flag",
        explanation: "Optional (OFF by default): some browsers and game launchers hold ES_DISPLAY_REQUIRED permanently even when idle, so leave OFF unless needed.",
        keywords: "checkDisplayRequired ES_DISPLAY_REQUIRED power awake advanced",
        tab: TabId::Exemptions,
        rule_category: None,
        expand: Some(ExpandTarget::AdvSignals),
        opens_modal: None,
    },
    // ── Apps & Media (All 10 Rule Categories) ───────────────────────────────
    SearchCatalogItem {
        title: "Never Block Apps (Discord)",
        subtitle: "Apps that never block OLED minimization across any check",
        explanation: "Checked apps (like Discord) NEVER block minimization across audio, mic, webcam, or focus checks.",
        keywords: "neverBlockProcesses discord chat block",
        tab: TabId::AppsMedia,
        rule_category: Some(RuleCategory::NeverBlock),
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Music Apps (Spotify, Apple Music, TIDAL)",
        subtitle: "Music players that minimize while audio keeps playing seamlessly",
        explanation: "Checked music players minimize when idle so static album art hides while your music continues playing in the background.",
        keywords: "ignoreAudioFromProcesses spotify music apple tidal foobar2000",
        tab: TabId::AppsMedia,
        rule_category: Some(RuleCategory::MusicApps),
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Recording & Capture Apps (OBS Studio)",
        subtitle: "Capture & streaming studios that pause auto-minimize while running",
        explanation: "Running capture studios (OBS, Streamlabs, XSplit, Loom) keep your OLED screen awake while recording.",
        keywords: "captureRecordingProcesses obs64 streamlabs loom xsplit",
        tab: TabId::AppsMedia,
        rule_category: Some(RuleCategory::Recording),
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Never Minimize Apps",
        subtitle: "Apps kept visible while StillGuard minimizes every other window",
        explanation: "Checked apps are skipped during idle sweeps — useful for a reference window on a secondary non-OLED screen.",
        keywords: "neverMinimizeProcesses keep visible exclude sweep",
        tab: TabId::AppsMedia,
        rule_category: Some(RuleCategory::NeverMinimize),
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Always-On Mic Utilities",
        subtitle: "NVIDIA Broadcast, Krisp, Voicemeeter, Sonar & WaveLink exclusions",
        explanation: "Always-on audio routers ignored by active microphone detection so they never falsely trigger call protection.",
        keywords: "ignoreMicrophoneFromProcesses nvidia broadcast krisp voicemeeter wavelink sonar",
        tab: TabId::AppsMedia,
        rule_category: Some(RuleCategory::MicUtilities),
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Focused Exempt Apps",
        subtitle: "Explicit apps kept open whenever they are your foreground window",
        explanation: "Checked apps pause OLED auto-minimize whenever they are the active foreground window.",
        keywords: "exemptForegroundProcesses foreground active focus",
        tab: TabId::AppsMedia,
        rule_category: Some(RuleCategory::FocusedExempt),
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Music Browser Tab Keywords",
        subtitle: "Browser titles treated as music tabs so they still minimize on idle",
        explanation: "Browser tabs whose title contains a checked keyword (Spotify, YouTube Music, Discord, SoundCloud) still minimize on idle.",
        keywords: "ignoreMusicBrowserTitlePatterns music tabs youtube music soundcloud tidal",
        tab: TabId::AppsMedia,
        rule_category: Some(RuleCategory::MusicTabs),
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Recognized Web Browsers",
        subtitle: "Web browsers inspected for video playback vs. music-only tabs",
        explanation: "Recognized web browsers (Chrome, Edge, Firefox, Brave, Opera, Arc, Zen) checked against your Music Tab Keywords.",
        keywords: "browserProcesses chrome edge firefox brave opera vivaldi arc zen",
        tab: TabId::AppsMedia,
        rule_category: Some(RuleCategory::Browsers),
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Dedicated Video Players",
        subtitle: "VLC, mpv, Plex, Stremio & PotPlayer recognized for fullscreen video rules",
        explanation: "Dedicated video players eligible for silent fullscreen exemption when enabled under Smart Exemptions.",
        keywords: "videoPlayerProcesses vlc mpv plex stremio potplayer kodi netflix",
        tab: TabId::AppsMedia,
        rule_category: Some(RuleCategory::VideoPlayers),
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Screen Share Window Phrases",
        subtitle: "Visible window title banners indicating active screen sharing",
        explanation: "Visible window title phrases indicating an active Zoom or browser screen-sharing session so your stream stays open.",
        keywords: "screenShareWindowTitlePatterns zoom share banner meeting",
        tab: TabId::AppsMedia,
        rule_category: Some(RuleCategory::ScreenShare),
        expand: None,
        opens_modal: None,
    },
    // ── System & Live ───────────────────────────────────────────────────────
    SearchCatalogItem {
        title: "Live Diagnostics & Raw Input Signal Filter",
        subtitle: "Real-time idle countdown, phantom HID filter, Daemon IPC & visible windows",
        explanation: "Inspect live idle countdown, Win32 Raw Input phantom-packet filtering, active exemptions, foreground window, and 0.0 MB VRAM daemon IPC status.",
        keywords: "diagnostics live monitor telemetry raw input phantom jitter vram ipc windows",
        tab: TabId::SystemLive,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "OLED Surface Material (Mica-Glass / Acrylic / Pure #000000)",
        subtitle: "Switch between smoked Win11 MicaAlt, Liquid Acrylic, or true 0-nit OLED Black",
        explanation: "Controls the Settings window backdrop material live via DWM compositing. Pure #000000 keeps every pixel at true 0-nit OLED off.",
        keywords: "uiMaterial surface material mica glass acrylic oled black translucency theme",
        tab: TabId::SystemLive,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Start StillGuard with Windows",
        subtitle: "Automatically launch StillGuard at Windows logon (no admin required)",
        explanation: "Registers a clean per-user Windows Task Scheduler logon task (StillGuard_AutoStart) with zero HKLM or HKCU\\Run registry clutter.",
        keywords: "startup boot logon task scheduler autostart windows",
        tab: TabId::SystemLive,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Native Windows Installation & Clean Uninstall",
        subtitle: "Install/repair in LocalAppData or cleanly uninstall with taskbar restore",
        explanation: "Installs StillGuard cleanly to %LOCALAPPDATA%\\Programs\\StillGuard with Start Menu shortcuts and a Windows Settings -> Apps -> Installed Apps entry for zero-leftover uninstall.",
        keywords: "install repair uninstall localappdata start menu clean remove",
        tab: TabId::SystemLive,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Show System Tray Icon",
        subtitle: "Display StillGuard's emerald OLED monitor icon in the Windows notification area",
        explanation: "Shows StillGuard's dark-teal OLED monitor icon in your Windows system tray (0.0 MB GPU VRAM daemon) for quick pause, status, and settings access.",
        keywords: "showTrayIcon tray notification icon daemon",
        tab: TabId::SystemLive,
        rule_category: None,
        expand: None,
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Enable Activity Logging",
        subtitle: "Record timestamped minimization and reload events to oled_protect.log",
        explanation: "Writes lightweight timestamped status events to oled_protect.log whenever StillGuard minimizes windows, reloads settings, or pauses/resumes.",
        keywords: "logEnabled logging oled_protect.log notepad",
        tab: TabId::SystemLive,
        rule_category: None,
        expand: Some(ExpandTarget::Logging),
        opens_modal: None,
    },
    SearchCatalogItem {
        title: "Maximum Log File Size & Rotation",
        subtitle: "Configure automatic oled_protect.log rotation threshold (128 KB – 2 MB)",
        explanation: "Automatically rotates oled_protect.log to oled_protect.log.old once it reaches the selected KB limit. Default: 512 KB.",
        keywords: "maxLogSizeKB log size rotation 128 256 512 1024 2048",
        tab: TabId::SystemLive,
        rule_category: None,
        expand: Some(ExpandTarget::Logging),
        opens_modal: None,
    },
];

pub fn search_catalog(query: &str) -> Vec<&'static SearchCatalogItem> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return SEARCH_CATALOG.iter().collect();
    }
    let terms: Vec<&str> = q.split_whitespace().collect();
    SEARCH_CATALOG
        .iter()
        .filter(|item| {
            let title = item.title.to_lowercase();
            let sub = item.subtitle.to_lowercase();
            let exp = item.explanation.to_lowercase();
            let kw = item.keywords.to_lowercase();
            let tab = item.tab.title().to_lowercase();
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

pub fn render_search_results(
    shell: &StillGuardShell,
    palette: &ThemePalette,
    cx: &mut Context<StillGuardShell>,
) -> AnyElement {
    let matches = search_catalog(&shell.global_search);
    let header = if matches.len() == 1 {
        "1 Matching Setting".to_string()
    } else {
        format!("{} Matching Settings", matches.len())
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
                        .child("No matching settings found"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.text_tertiary)
                        .child("Try searching for \"idle\", \"taskbar\", \"mica\", \"Discord\", \"controller\", \"webcam\", \"startup\", or \"uninstall\"."),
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
                    .hover(|s| s.bg(p_copy.bg_row_hover))
                    .tooltip(build_tooltip(title, explanation, p_copy))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(title.to_uppercase(), explanation, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.global_search.clear();
                        this.active_input = ActiveInput::None;
                        this.active_tab = item_tab;
                        if let Some(cat) = item_cat {
                            this.active_rule_cat = cat;
                        }
                        if let Some(exp) = item_expand {
                            match exp {
                                ExpandTarget::Timing => this.expand_timing = true,
                                ExpandTarget::AdvSignals => this.expand_adv_signals = true,
                                ExpandTarget::Logging => this.expand_logging = true,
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
    fn search_catalog_covers_all_tabs_and_key_features() {
        for tab in TabId::ALL {
            assert!(
                SEARCH_CATALOG.iter().any(|item| item.tab == tab),
                "SEARCH_CATALOG missing coverage for tab {:?}",
                tab
            );
        }

        for cat in RuleCategory::APP_GROUP
            .iter()
            .chain(RuleCategory::MEDIA_GROUP.iter())
        {
            assert!(
                SEARCH_CATALOG
                    .iter()
                    .any(|item| item.rule_category == Some(*cat)),
                "SEARCH_CATALOG missing coverage for RuleCategory {:?}",
                cat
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
            "display",
            "discord",
            "spotify",
            "obs",
            "startup",
            "mica",
            "install",
            "uninstall",
            "diagnostics",
            "log",
            "reset",
        ] {
            assert!(
                !search_catalog(query).is_empty(),
                "SEARCH_CATALOG returned 0 matches for '{query}'"
            );
        }
    }
}
