// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Global Ctrl+K command search catalog and renderer covering all 6 OLEDProtect v0.5.2 tabs
// (Protection, Exemptions, Apps & Rules, Filters, Presets, Live Activity) and Settings menu.

use crate::components::glass_card::glass_section;
use crate::components::tooltip::build_tooltip;
use crate::shell::OLEDProtectShell;
use crate::state::{ActiveInput, AppRuleKind, ModalKind, RuleCategory, TabId};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};
use oledprotect_core::profile::RuntimeProfile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpandTarget {
    Timing,
    AdvSignals,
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
    pub app_rule_filter: Option<AppRuleKind>,
    pub expand: Option<ExpandTarget>,
    pub opens_modal: Option<ModalKind>,
    pub opens_task_picker: bool,
    pub opens_settings_menu: bool,
    pub visibility: CatalogVisibility,
}

pub const SEARCH_CATALOG: &[SearchCatalogItem] = &[
    // ── Protection ──────────────────────────────────────────────────────────
    SearchCatalogItem {
        title: "Idle timer",
        subtitle: "Minimize windows automatically after inactivity (2m / 5m / 10m)",
        explanation: "How long your PC must have zero genuine mouse, keyboard, controller, or exempt media activity before OLEDProtect minimizes open windows. Default: 5 minutes.",
        keywords: "idleTimeoutSeconds timer minutes burn-in presets sweep 2m 5m 10m",
        tab: TabId::Protection,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Auto-hide taskbar",
        subtitle: "Hide the Windows taskbar when your pointer leaves the screen edge",
        explanation: "Hides static taskbar icons, Start button, and clock to prevent OLED burn-in along the bottom edge. Installed mode backs up and restores your original setting when removed.",
        keywords: "taskbar auto hide StuckRects3 SHAppBarMessage",
        tab: TabId::Protection,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Activity buffer",
        subtitle: "Quiet wait after active use before starting the guarding countdown",
        explanation: "Wait this long after active mouse, keyboard, or controller use before starting the idle countdown. Audio interfaces and exemptions are not checked during this quiet buffer. Default: 10 minutes.",
        keywords: "activityBufferSeconds buffer quiet audio crackle discord wait timing",
        tab: TabId::Protection,
        rule_category: None,
        app_rule_filter: None,
        expand: Some(ExpandTarget::Timing),
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Idle taskbar check",
        subtitle: "How often to clear orange flashing taskbar alerts while idle-protected",
        explanation: "While idle-protected, periodically check for flashing orange taskbar alerts (such as Steam or Discord messages) and re-hide the taskbar cleanly. Default: 15 minutes.",
        keywords: "idleTaskbarCheckSeconds taskbar orange flash steam discord alert timing",
        tab: TabId::Protection,
        rule_category: None,
        app_rule_filter: None,
        expand: Some(ExpandTarget::Timing),
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Check interval",
        subtitle: "How often OLEDProtect checks idle time once past the buffer",
        explanation: "Controls how frequently the daemon evaluates idle time while counting down. Audio interfaces are only checked once the countdown completes. Default: 5 seconds (~0% CPU).",
        keywords: "pollIntervalSeconds timing cadence interval sweep",
        tab: TabId::Protection,
        rule_category: None,
        app_rule_filter: None,
        expand: Some(ExpandTarget::Timing),
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Re-minimize cooldown",
        subtitle: "Minimum wait before sweeping again if a popup appears while away",
        explanation: "Minimum wait before running another sweep if a popup restores a window while idle. Default: 60 seconds.",
        keywords: "recheckMinimizeCooldownSeconds popup cooldown timing",
        tab: TabId::Protection,
        rule_category: None,
        app_rule_filter: None,
        expand: Some(ExpandTarget::Timing),
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Minimize now",
        subtitle: "Run an OLED desktop sweep immediately to clear static windows",
        explanation: "Minimizes eligible open windows right away (respecting your Never minimize rules) and clears flashing taskbar attention alerts.",
        keywords: "minimize sweep clear desktop test now",
        tab: TabId::Protection,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Reset settings",
        subtitle: "Restore default timers and toggles while keeping rules and presets",
        explanation: "Resets application timers, toggles, and exemption settings to defaults while preserving your Apps & Rules, tags, filters, and presets. Reversible with Ctrl+Z.",
        keywords: "reset defaults restore settings menu undo",
        tab: TabId::Protection,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: Some(ModalKind::ResetDefaults),
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    // ── Exemptions ──────────────────────────────────────────────────────────
    SearchCatalogItem {
        title: "Fullscreen Direct3D games",
        subtitle: "Keep exclusive fullscreen Direct3D games open automatically",
        explanation: "Pauses idle sweeps during exclusive fullscreen Direct3D games so cutscenes and lobbies never minimize.",
        keywords: "checkD3DFullscreen gaming fullscreen d3d directx",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Xbox & XInput controllers",
        subtitle: "Detect Xbox and Steam Input gamepads with deadzone filtering",
        explanation: "Monitors up to 4 connected XInput controllers with analog stick deadzone filtering.",
        keywords: "checkGamepadInput xbox xinput controller gamepad steam gaming",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "PlayStation & USB controllers",
        subtitle: "Detect DualSense, DualShock, Switch Pro, wheels, and flight sticks",
        explanation: "Uses Windows multimedia joystick APIs with deadzone filtering to detect non-XInput controllers.",
        keywords: "checkDirectInputControllers dualsense ps5 switch wheel hotas joystick gaming",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Videos with sound",
        subtitle: "Pause while a visible video player or browser plays audible audio",
        explanation: "Monitors Windows Core Audio across active render endpoints. Paused or muted videos still minimize, while music apps and Discord never block.",
        keywords: "checkAudioPlayback audio video wasapi youtube twitch netflix",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Visible window required",
        subtitle: "Ignore audio from hidden or minimized background apps",
        explanation: "Sound only pauses OLED protection if the app currently has a visible, non-minimized window on screen.",
        keywords: "requireVisibleWindowForAudio hidden minimized background audio",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Active webcam",
        subtitle: "Pause while a video call or camera app uses your webcam",
        explanation: "Detects live webcam calls (Zoom, Teams, Meet). Apps in Never block (like Discord) are ignored.",
        keywords: "checkWebcamActive webcam camera zoom teams meet call",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Active microphone",
        subtitle: "Pause while a voice or video call uses your microphone",
        explanation: "Detects live microphone usage while ignoring virtual mic routers in Filters and Never block apps.",
        keywords: "checkMicrophoneActive microphone mic voice call",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Screen recording & sharing",
        subtitle: "Pause while OBS or screen-sharing banners are active",
        explanation: "Checks Awake (running) recording apps and Screen-share windows in Filters so active recordings stay undisturbed.",
        keywords: "checkScreenRecordingAndSharing obs streamlabs capture recording share",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Presentation mode",
        subtitle: "Pause while Windows Presentation Mode is active",
        explanation: "Optional (OFF by default): defers minimization during Windows Presentation Mode.",
        keywords: "checkPresentationMode presentation slides advanced signals",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: Some(ExpandTarget::AdvSignals),
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Keep-awake requests",
        subtitle: "Honor apps holding Windows' display-required power flag",
        explanation: "Optional (OFF by default): honors ES_DISPLAY_REQUIRED power requests.",
        keywords: "checkDisplayRequired ES_DISPLAY_REQUIRED power awake advanced signals",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: Some(ExpandTarget::AdvSignals),
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Silent fullscreen video",
        subtitle: "Keep fullscreen video players open even when paused or muted",
        explanation: "Optional (OFF by default): keeps listed video players open while fullscreen even when silent.",
        keywords: "exemptFullscreenVideoPlayersWhenSilent muted paused silent vlc mpv advanced",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: Some(ExpandTarget::AdvSignals),
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Audio sensitivity",
        subtitle: "Minimum audio peak level for active video detection",
        explanation: "Controls the WASAPI peak threshold required to treat a visible window as playing video. Default: 0.001.",
        keywords: "audioPeakThreshold sensitivity threshold 0.0005 0.001 0.005 0.02 advanced",
        tab: TabId::Exemptions,
        rule_category: None,
        app_rule_filter: None,
        expand: Some(ExpandTarget::AdvSignals),
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    // ── Apps & Rules (5 Exact Engine Rules + Add App Drawer) ────────────────
    SearchCatalogItem {
        title: "Add app (running apps & .exe)",
        subtitle: "Pick from currently running apps or browse for any .exe",
        explanation: "Opens the Add App drawer to assign any running app or .exe to one of the 5 per-app rules.",
        keywords: "add app task picker pick running app browse exe assign process live",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::NeverBlock),
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: true,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Ignore audio",
        subtitle: "Everything still minimizes while music keeps playing in the background",
        explanation: "Music players (Spotify, Apple Music, Cider, foobar2000) minimize on idle while audio keeps playing.",
        keywords: "ignoreAudioFromProcesses spotify cider music apple tidal foobar2000",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::MusicApps),
        app_rule_filter: Some(AppRuleKind::IgnoreAudio),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Never block",
        subtitle: "Audio, mic, and webcam never stop the timer (e.g. Discord)",
        explanation: "Apps like Discord never prevent OLED auto-minimization while voice calls stay connected.",
        keywords: "neverBlockProcesses discord chat block background",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::NeverBlock),
        app_rule_filter: Some(AppRuleKind::NeverBlock),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Awake (running)",
        subtitle: "Pauses protection for your entire PC while open, even in the background",
        explanation: "Recording and capture studios (OBS Studio, Streamlabs, Loom) keep your screen awake whenever running.",
        keywords: "captureRecordingProcesses obs64 streamlabs loom xsplit keep awake running",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::RecordingApps),
        app_rule_filter: Some(AppRuleKind::AwakeRunning),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Awake (focused)",
        subtitle: "Pauses protection for your entire PC only while this is your front window",
        explanation: "Pauses OLED auto-minimization only while the app is your active foreground window.",
        keywords: "exemptForegroundProcesses foreground active focus keep awake focused",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::ExemptForeground),
        app_rule_filter: Some(AppRuleKind::AwakeFocused),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Never minimize",
        subtitle: "All other windows still minimize — only this app stays visible",
        explanation: "Listed apps are skipped during idle sweeps while every other window minimizes and the taskbar hides.",
        keywords: "neverMinimizeProcesses keep visible exclude sweep pinned",
        tab: TabId::AppsRules,
        rule_category: Some(RuleCategory::NeverMinimize),
        app_rule_filter: Some(AppRuleKind::NeverMinimize),
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    // ── Filters (Dedicated Tab 4) ───────────────────────────────────────────
    SearchCatalogItem {
        title: "Browser music tabs",
        subtitle: "Browser tab titles treated as background music so OLED can sleep",
        explanation: "Browsers stay awake for videos with sound, but tabs matching these music titles let your OLED sleep.",
        keywords: "filters ignoreMusicBrowserTitlePatterns music tabs youtube music soundcloud spotify",
        tab: TabId::Filters,
        rule_category: Some(RuleCategory::MusicBrowserTitles),
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Recognized browsers",
        subtitle: "Web browsers inspected against Browser music tabs",
        explanation: "Browsers (Chrome, Edge, Firefox, Brave, Opera, Vivaldi, Arc, Zen) checked for music tab titles.",
        keywords: "filters browserProcesses chrome edge firefox brave opera vivaldi arc zen",
        tab: TabId::Filters,
        rule_category: Some(RuleCategory::Browsers),
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Screen-share windows",
        subtitle: "Window title phrases that pause sweeps while presenting or sharing",
        explanation: "Visible window title phrases indicating active screen sharing so your stream stays open.",
        keywords: "filters screenShareWindowTitlePatterns zoom share banner meeting presenting",
        tab: TabId::Filters,
        rule_category: Some(RuleCategory::ScreenShareTitles),
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Virtual mic routers",
        subtitle: "Always-on audio routers ignored by microphone call detection",
        explanation: "Always-on audio utilities (NVIDIA Broadcast, Krisp, Voicemeeter, WaveLink, Sonar) ignored by mic call detection.",
        keywords: "filters ignoreMicrophoneFromProcesses nvidia broadcast krisp voicemeeter wavelink sonar",
        tab: TabId::Filters,
        rule_category: Some(RuleCategory::IgnoreMicApps),
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Silent fullscreen video players",
        subtitle: "Dedicated video players kept awake when fullscreen and muted",
        explanation: "Video players (VLC, mpv, Plex, Stremio, PotPlayer) used when Silent fullscreen video is enabled under Exemptions.",
        keywords: "filters videoPlayerProcesses vlc mpv plex stremio potplayer kodi netflix",
        tab: TabId::Filters,
        rule_category: Some(RuleCategory::VideoPlayers),
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    // ── Presets (Dedicated Tab 5) ───────────────────────────────────────────
    SearchCatalogItem {
        title: "Presets",
        subtitle: "Save, switch, or delete named Apps & Rules presets",
        explanation: "Snapshot your current Apps & Rules and category tags into reusable presets and switch in one click.",
        keywords: "presets default profile snapshot save apply switch rules",
        tab: TabId::Presets,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    // ── Live Activity (Tab 6) ───────────────────────────────────────────────
    SearchCatalogItem {
        title: "Live activity monitor",
        subtitle: "Real-time idle timer, exemption status, audio streams, and windows",
        explanation: "Inspect live idle countdown, active audio streams, visible windows, and 0 MB GPU protection service status.",
        keywords: "live activity diagnostics monitor telemetry raw input vram shm ipc windows audio",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::All,
    },
    // ── Settings Menu ───────────────────────────────────────────────────────
    SearchCatalogItem {
        title: "Close (×) action",
        subtitle: "Settings menu: choose whether × hides to tray (0 MB VRAM) or quits OLEDProtect",
        explanation: "Switch the titlebar Close (×) button between hiding the GPU window to the tray (0 MB VRAM, protection stays active) and quitting OLEDProtect completely.",
        keywords: "closeToQuit close x button hide tray quit exit vram window settings menu",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: true,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Minimize to tray",
        subtitle: "Settings menu: clicking _ hides the window to tray (0 MB VRAM) instead of taskbar",
        explanation: "When enabled, clicking Minimize (_) dismisses the Settings window cleanly to the system tray with 0 MB GPU VRAM and no taskbar button.",
        keywords: "minimizeToTray minimize hide tray taskbar vram window settings menu",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: true,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Start minimized to tray",
        subtitle: "Settings menu: launch silently to the tray even when opened manually",
        explanation: "Skips opening the Settings window on manual launch and starts directly in the tray at 0 MB VRAM. Launching a second time while running still opens Settings.",
        keywords: "startMinimizedToTray silent background launch open tray settings menu",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: true,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Always on top",
        subtitle: "Settings menu: keep this Settings window pinned above other apps",
        explanation: "Pins the OLEDProtect Settings window above other windows via Win32 HWND_TOPMOST without restarting the window.",
        keywords: "alwaysOnTop pin topmost float window above settings menu",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: true,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Remember window size & position",
        subtitle: "Settings menu: restore window bounds safely clamped to connected displays",
        explanation: "Saves window position and size on close only when moved or resized, and clamps automatically to connected displays so unplugged monitors never strand the window.",
        keywords: "rememberWindowBounds window size position geometry bounds monitor settings menu",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: true,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Quit OLEDProtect (Ctrl+Q)",
        subtitle: "Settings menu: stop the background tray daemon and close this window",
        explanation: "Cleanly stops background OLED protection, removes the tray icon, and closes this window without hunting in the system tray overflow.",
        keywords: "quit exit stop daemon shutdown ctrl+q settings menu maintenance",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: true,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Show tray icon",
        subtitle: "Settings menu: keep OLEDProtect's icon in the system tray",
        explanation: "Displays OLEDProtect's 0 MB GPU VRAM tray icon for quick pause, sweep, and Settings access.",
        keywords: "showTrayIcon tray icon notification area system tray settings menu",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: true,
        visibility: CatalogVisibility::All,
    },
    SearchCatalogItem {
        title: "Start with Windows",
        subtitle: "Settings menu: launch OLEDProtect automatically when you sign in",
        explanation: "Registers a per-user Windows Task Scheduler logon task (OLEDProtect_AutoStart) via native COM ITaskService.",
        keywords: "startup boot logon task scheduler autostart windows settings menu",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: true,
        visibility: CatalogVisibility::InstalledOnly,
    },
    SearchCatalogItem {
        title: "Uninstall OLEDProtect",
        subtitle: "Settings menu: stop protection, restore taskbar, and remove installed files",
        explanation: "Stops the daemon, removes OLEDProtect_AutoStart, restores your original taskbar setting, and deletes installed files.",
        keywords: "uninstall remove clean delete localappdata restore taskbar settings menu",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: Some(ModalKind::Uninstall),
        opens_task_picker: false,
        opens_settings_menu: false,
        visibility: CatalogVisibility::InstalledOnly,
    },
    SearchCatalogItem {
        title: "Portable mode",
        subtitle: "Settings menu: running standalone without changing Windows settings",
        explanation: "OLEDProtect Portable runs in an isolated namespace with zero registry, Task Scheduler, or Start Menu changes.",
        keywords: "portable standalone zero install usb isolated settings menu",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: true,
        visibility: CatalogVisibility::PortableOnly,
    },
    SearchCatalogItem {
        title: "Debug mode & logs",
        subtitle: "Settings menu: opt-in diagnostic logging (--debug CLI or toggle)",
        explanation: "Zero logs are written by default. Open Settings to enable Debug mode or open an existing oledprotect-debug.log.",
        keywords: "debug --debug logEnabled maxLogSizeKB logging oledprotect-debug.log open debug log settings menu",
        tab: TabId::LiveActivity,
        rule_category: None,
        app_rule_filter: None,
        expand: None,
        opens_modal: None,
        opens_task_picker: false,
        opens_settings_menu: true,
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
                        .child("Try searching for \"idle\", \"taskbar\", \"Discord\", \"preset\", \"filter\", \"controller\", or \"debug\"."),
                )
                .into_any_element(),
        );
    } else {
        let p_copy = *palette;
        for (idx, item) in matches.into_iter().enumerate() {
            let item_tab = item.tab;
            let item_rule_category = item.rule_category;
            let item_rule_filter = item.app_rule_filter;
            let item_expand = item.expand;
            let item_modal = item.opens_modal;
            let opens_picker = item.opens_task_picker;
            let opens_settings = item.opens_settings_menu;
            let title = item.title;
            let explanation = item.explanation;
            let tab_badge = if opens_settings {
                "Settings".to_string()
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
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.global_search.clear();
                        this.active_input = ActiveInput::None;
                        this.input_cursor = 0;
                        this.input_selected_all = false;
                        if opens_settings {
                            if !this.settings_menu_open {
                                this.toggle_settings_menu(cx);
                            }
                        } else {
                            this.settings_menu_open = false;
                            this.active_tab = item_tab;
                        }
                        if let Some(rf) = item_rule_filter {
                            this.app_rule_filter = Some(rf);
                            this.app_scope = crate::state::AppScope::All;
                        }
                        if let Some(cat) = item_rule_category {
                            let target_filter = match cat {
                                RuleCategory::MusicBrowserTitles => {
                                    Some(crate::state::FilterField::MusicTabs)
                                }
                                RuleCategory::Browsers => Some(crate::state::FilterField::Browsers),
                                RuleCategory::ScreenShareTitles => {
                                    Some(crate::state::FilterField::ScreenShare)
                                }
                                RuleCategory::IgnoreMicApps => {
                                    Some(crate::state::FilterField::IgnoredMics)
                                }
                                RuleCategory::VideoPlayers => {
                                    Some(crate::state::FilterField::VideoPlayers)
                                }
                                _ => None,
                            };
                            if let Some(field) = target_filter {
                                this.expand_filter_for_navigation(field);
                            }
                        }
                        if opens_picker {
                            this.open_add_app_picker(window, cx);
                        }
                        if let Some(exp) = item_expand {
                            match exp {
                                ExpandTarget::Timing => this.expand_timing = true,
                                ExpandTarget::AdvSignals => this.expand_adv_signals = true,
                            }
                        }
                        if let Some(modal) = item_modal {
                            this.active_modal = Some(modal);
                        }
                        cx.notify();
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
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.text_primary)
                                    .truncate()
                                    .child(title),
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
                            .text_color(palette.live_accent)
                            .flex_shrink_0()
                            .child(tab_badge),
                    )
                    .into_any_element(),
            );
        }
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .child(crate::components::glass_card::page_header(
            "Search settings",
            None,
            None,
            palette,
        ))
        .child(glass_section(&header, palette, rows))
        .into_any_element()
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
            "activityBufferSeconds",
            "idleTaskbarCheckSeconds",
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
            "add app",
            "browse",
            "filters",
            "presets",
            "live activity",
            "tray",
            "minimizeToTray",
            "closeToQuit",
            "alwaysOnTop",
            "rememberWindowBounds",
            "startMinimizedToTray",
            "quit",
            "debug",
            "--debug",
            "reset",
        ] {
            assert!(
                !search_catalog_for_mode(query, false).is_empty(),
                "Installed search returned 0 matches for '{query}'"
            );
        }

        assert!(
            search_catalog_for_mode("debug", false)
                .iter()
                .any(|item| item.opens_settings_menu)
        );
        assert!(
            search_catalog_for_mode("startup", false)
                .iter()
                .any(|item| item.opens_settings_menu)
        );
        assert!(
            search_catalog_for_mode("portable", true)
                .iter()
                .any(|item| item.opens_settings_menu)
        );

        assert!(!search_catalog_for_mode("startup", false).is_empty());
        assert!(search_catalog_for_mode("startup", true).is_empty());
        assert!(!search_catalog_for_mode("uninstall", false).is_empty());
        assert!(search_catalog_for_mode("uninstall", true).is_empty());
        assert!(!search_catalog_for_mode("portable", true).is_empty());
        assert!(search_catalog_for_mode("portable", false).is_empty());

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
