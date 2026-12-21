// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// StillGuard GPUI 0.3.0 Settings Application View.
// Apple Music desktop layout (floating rounded panes, top-left global search pill,
// vector-glyph sidebar nav pills, top-right "Now Protecting" live scrubber capsule,
// segmented controls) fused with Discord & Spotify pure-black OLED dark aesthetics,
// dual hover explanations on every setting, and native Windows install/startup controls.

use crate::config::{AppConfig, clean_process_name};
use crate::engine::{ActivityReport, MonitorEngine, evaluate_activity_with_config, minimize_all_apps_with_config};
use crate::installer;
use crate::platform;
use crate::ui::theme::{self, c, hsla};
use crate::ui::widgets::{
    build_tooltip, build_tooltip_owned, render_checkbox, render_custom_titlebar,
    render_info_badge, render_section_card, render_toggle_switch,
};
use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, SharedString, Window, div,
    linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageId {
    Protection = 0,
    Exemptions = 1,
    AppRules = 2,
    MediaBrowsers = 3,
    SystemStartup = 4,
    Diagnostics = 5,
}

impl PageId {
    fn index(self) -> usize {
        self as usize
    }

    fn title(self) -> &'static str {
        match self {
            PageId::Protection => "Protection & Timer",
            PageId::Exemptions => "Smart Exemptions",
            PageId::AppRules => "App Rules",
            PageId::MediaBrowsers => "Media & Browsers",
            PageId::SystemStartup => "System & Startup",
            PageId::Diagnostics => "Live Diagnostics",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            PageId::Protection => {
                "Control idle timeout, Windows taskbar auto-hide, and background sweep timing."
            }
            PageId::Exemptions => {
                "Choose which active videos, games, calls, and recording sessions pause OLED minimization."
            }
            PageId::AppRules => {
                "Visually select running or installed apps for every rule — zero config file editing."
            }
            PageId::MediaBrowsers => {
                "Customize music browser tab keywords, web browsers, video players, and screen-share banners."
            }
            PageId::SystemStartup => {
                "Manage Windows boot auto-start, clean system installation, tray icon, and logging."
            }
            PageId::Diagnostics => {
                "Inspect real-time idle progress, active exemptions, and visible windows on this PC."
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveInput {
    None,
    GlobalSearch,
    RuleFilter,
    RuleAdd,
}

#[derive(Debug, Clone)]
struct RunningEntry {
    value: String,
    running_title: Option<String>,
    is_running: bool,
}

struct SearchCatalogItem {
    title: &'static str,
    subtitle: &'static str,
    explanation: &'static str,
    page: PageId,
}

const SEARCH_CATALOG: &[SearchCatalogItem] = &[
    SearchCatalogItem {
        title: "Idle Timeout",
        subtitle: "Minimize open windows automatically after inactivity",
        explanation: "How long your PC must have no mouse, keyboard, controller, or exempt media activity before StillGuard minimizes all open windows to prevent static OLED burn-in. Default: 5 minutes.",
        page: PageId::Protection,
    },
    SearchCatalogItem {
        title: "Auto-Hide Windows Taskbar",
        subtitle: "Hide the Windows taskbar when your pointer leaves the screen edge",
        explanation: "Eliminates static taskbar icons, the Start button, and clock burn-in on OLED displays. Backed up automatically on install and restored cleanly on uninstall.",
        page: PageId::Protection,
    },
    SearchCatalogItem {
        title: "Background Check Interval",
        subtitle: "How frequently StillGuard checks idle time, audio, and controllers",
        explanation: "Controls how often StillGuard evaluates idle time, WASAPI audio, controllers, webcam, and mic status. Default is 5 seconds — responsive while using virtually 0% CPU.",
        page: PageId::Protection,
    },
    SearchCatalogItem {
        title: "Re-Minimize Cooldown",
        subtitle: "Minimum wait between sweeps if a popup appears while idle",
        explanation: "Minimum wait in seconds before running another minimize sweep if a notification or background popup restores a window while you remain away. Default: 60 seconds.",
        page: PageId::Protection,
    },
    SearchCatalogItem {
        title: "Keep Open for Videos with Sound",
        subtitle: "Pause auto-minimize while a visible video player or browser plays audio",
        explanation: "Uses Windows Core Audio (WASAPI) across all active output devices. Muted or paused videos still minimize after the idle timeout; music apps and Discord never block.",
        page: PageId::Exemptions,
    },
    SearchCatalogItem {
        title: "Require Visible Window for Audio",
        subtitle: "Ignore audio from hidden or already-minimized background apps",
        explanation: "When ON (recommended), an app producing sound only pauses OLED protection if it currently has a visible, non-minimized window on your screen.",
        page: PageId::Exemptions,
    },
    SearchCatalogItem {
        title: "Keep Muted Fullscreen Video Players Open",
        subtitle: "Prevent dedicated video players from minimizing when fullscreen even if silent",
        explanation: "When ON, apps in your Video Players list stay open while fullscreen even if paused or muted. Leave OFF (default) so paused movies still protect your OLED screen.",
        page: PageId::Exemptions,
    },
    SearchCatalogItem {
        title: "Audio Detection Sensitivity",
        subtitle: "WASAPI audio peak threshold for active video detection",
        explanation: "Minimum audio peak level needed to count a visible window as actively playing video. Default (0.001) catches quiet movie dialogue while ignoring silent streams.",
        page: PageId::Exemptions,
    },
    SearchCatalogItem {
        title: "Fullscreen Direct3D Games",
        subtitle: "Keep exclusive fullscreen Direct3D games open automatically",
        explanation: "Queries Windows' SHQueryUserNotificationState API for exclusive fullscreen Direct3D games so games never minimize mid-cutscene or in lobbies.",
        page: PageId::Exemptions,
    },
    SearchCatalogItem {
        title: "Xbox & XInput Controllers",
        subtitle: "Detect Xbox & Steam Input gamepads with deadzone filtering",
        explanation: "Monitors up to 4 connected XInput controllers. Analog stick deadzone filtering ensures minor desk stick drift never defeats OLED protection.",
        page: PageId::Exemptions,
    },
    SearchCatalogItem {
        title: "PlayStation, Switch & USB Controllers",
        subtitle: "Detect DualSense, DualShock 4, Switch Pro, wheels, and flight sticks",
        explanation: "Uses Windows multimedia joystick APIs (winmm.dll) with analog deadzone filtering to detect non-XInput controllers, racing wheels, and HOTAS sticks.",
        page: PageId::Exemptions,
    },
    SearchCatalogItem {
        title: "Active Webcam Protection",
        subtitle: "Pause auto-minimize while a video call uses your webcam",
        explanation: "Reads Windows' CapabilityAccessManager ConsentStore to detect live webcam calls (Zoom, Teams, Google Meet). Apps in Never Block (like Discord) are ignored.",
        page: PageId::Exemptions,
    },
    SearchCatalogItem {
        title: "Active Microphone Protection",
        subtitle: "Pause auto-minimize while a call app uses your microphone",
        explanation: "Detects live microphone usage while ignoring always-on mic utilities (NVIDIA Broadcast, Krisp, Voicemeeter, Sonar, WaveLink) and Never Block apps.",
        page: PageId::Exemptions,
    },
    SearchCatalogItem {
        title: "Screen Recording & Screen Sharing",
        subtitle: "Pause while OBS/capture studios run or screen-sharing banners show",
        explanation: "Checks your Recording Apps list (OBS Studio, Streamlabs, XSplit, Loom) and visible screen-sharing indicator banners so active recordings are undisturbed.",
        page: PageId::Exemptions,
    },
    SearchCatalogItem {
        title: "Never Block Apps (Discord)",
        subtitle: "Apps that never block OLED minimization across any check",
        explanation: "Apps checked here NEVER stop auto-minimize — even with active audio, microphone, webcam, or focus. Example: Discord.",
        page: PageId::AppRules,
    },
    SearchCatalogItem {
        title: "Music Apps (Spotify, Apple Music)",
        subtitle: "Music players that minimize while audio keeps playing",
        explanation: "Music apps checked here still minimize when you go idle so static UI hides while music continues seamlessly in the background.",
        page: PageId::AppRules,
    },
    SearchCatalogItem {
        title: "Recording Apps (OBS Studio)",
        subtitle: "Capture & streaming studios that pause auto-minimize",
        explanation: "Checked capture and recording apps keep your windows open whenever they are running.",
        page: PageId::AppRules,
    },
    SearchCatalogItem {
        title: "Never Minimize Apps",
        subtitle: "Apps kept visible while all other windows minimize",
        explanation: "Apps checked here stay visible while StillGuard minimizes every other window. Use sparingly on OLED displays.",
        page: PageId::AppRules,
    },
    SearchCatalogItem {
        title: "Always-On Mic Utilities",
        subtitle: "NVIDIA Broadcast, Krisp, Voicemeeter, Sonar exclusions",
        explanation: "Background audio/mic processing utilities ignored by active microphone detection so they never permanently disable OLED protection.",
        page: PageId::AppRules,
    },
    SearchCatalogItem {
        title: "Music Tab Keywords & Browsers",
        subtitle: "Browser window title keywords treated as music tabs",
        explanation: "Browser window titles containing checked keywords (Spotify, YouTube Music, Discord, SoundCloud) still minimize when idle instead of blocking protection.",
        page: PageId::MediaBrowsers,
    },
    SearchCatalogItem {
        title: "Start StillGuard with Windows",
        subtitle: "Automatically start StillGuard at Windows boot/logon (no admin)",
        explanation: "Registers a clean per-user Windows Task Scheduler logon task (StillGuard_AutoStart) with zero HKLM or Run-key registry clutter.",
        page: PageId::SystemStartup,
    },
    SearchCatalogItem {
        title: "Windows System Installation & Clean Uninstall",
        subtitle: "Install into LocalAppData with Start Menu & Installed Apps entry",
        explanation: "Installs StillGuard cleanly to %LOCALAPPDATA%\\Programs\\StillGuard with Start Menu shortcuts and a Windows Settings -> Apps -> Installed Apps entry for zero-leftover uninstall.",
        page: PageId::SystemStartup,
    },
    SearchCatalogItem {
        title: "Show System Tray Icon",
        subtitle: "Display StillGuard's monitor icon in the Windows notification area",
        explanation: "Shows StillGuard's dark-teal OLED monitor icon in your system tray for quick pause, status, and settings access.",
        page: PageId::SystemStartup,
    },
    SearchCatalogItem {
        title: "Activity Logging & Log Size",
        subtitle: "Configure oled_protect.log recording and automatic size rotation",
        explanation: "Writes lightweight timestamped status events to oled_protect.log and rotates automatically once the configured KB limit is reached.",
        page: PageId::SystemStartup,
    },
    SearchCatalogItem {
        title: "Live Diagnostics",
        subtitle: "Real-time idle timer, active exemptions, and visible windows",
        explanation: "Inspect live idle countdown, active exemption reasons, taskbar auto-hide state, foreground window, and open windows right now.",
        page: PageId::Diagnostics,
    },
];

pub struct StillGuardView {
    focus_handle: FocusHandle,
    engine: MonitorEngine,
    working: AppConfig,
    taskbar_auto_hide: bool,
    startup_enabled: bool,
    is_installed_app: bool,
    is_dirty: bool,
    active_page: PageId,

    // Sub-tab indices for App Rules (0..6) & Media & Browsers (0..4)
    app_sub_tab: usize,
    media_sub_tab: usize,
    active_only_filter: bool,

    // Text inputs (Apple Music top-left global search + picker filter & custom add)
    active_input: ActiveInput,
    global_search: String,
    rule_filter: String,
    rule_add_input: String,

    // Cached running processes/windows for visual App Picker
    running_apps: BTreeMap<String, String>,

    // Live diagnostics snapshot (updated every 1s via GPUI async executor)
    live_idle_secs: f64,
    live_os_idle_secs: f64,
    filtered_phantom_count: u64,
    live_report: ActivityReport,
    live_taskbar: bool,
    status_toast: Option<String>,

    // Instant bottom Hover Explainer bar content
    hover_title: SharedString,
    hover_body: SharedString,
}

impl StillGuardView {
    pub fn new(
        app_dir: PathBuf,
        config_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let engine = MonitorEngine::new(app_dir, config_path);
        let working = engine.config.clone();
        let taskbar_auto_hide = platform::get_taskbar_auto_hide();
        let startup_enabled = installer::is_startup_enabled();
        let is_installed_app = installer::is_installed();
        let live_idle_secs = platform::get_input_idle_seconds();
        let live_os_idle_secs = platform::get_os_last_input_seconds();
        let filtered_phantom_count = platform::get_filtered_phantom_input_count();
        let live_report = evaluate_activity_with_config(&working);
        let running_apps = Self::scan_running_apps();

        // Spawn 1-second background refresh loop for "Now Protecting" capsule & Live Diagnostics
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let keep_going = this.update(cx, |view, cx| {
                    view.refresh_live_snapshot();
                    cx.notify();
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            focus_handle,
            engine,
            working,
            taskbar_auto_hide,
            startup_enabled,
            is_installed_app,
            is_dirty: false,
            active_page: PageId::Protection,
            app_sub_tab: 0,
            media_sub_tab: 0,
            active_only_filter: false,
            active_input: ActiveInput::None,
            global_search: String::new(),
            rule_filter: String::new(),
            rule_add_input: String::new(),
            running_apps,
            live_idle_secs,
            live_os_idle_secs,
            filtered_phantom_count,
            live_report,
            live_taskbar: taskbar_auto_hide,
            status_toast: None,
            hover_title: "HOVER ANY SETTING FOR DETAILS".into(),
            hover_body: "Move your cursor over any toggle, preset, rule, or button to see a plain-English explanation of how it protects your OLED display.".into(),
        }
    }

    fn scan_running_apps() -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        for w in platform::get_visible_app_windows() {
            if w.process_name.trim().is_empty() {
                continue;
            }
            let key = w.process_name.clone();
            if !map
                .keys()
                .any(|k: &String| k.eq_ignore_ascii_case(&key))
            {
                let short = if w.title.chars().count() > 38 {
                    let s: String = w.title.chars().take(38).collect();
                    format!("{s}...")
                } else {
                    w.title.clone()
                };
                map.insert(key, short);
            }
        }
        for a in platform::get_active_audio_sessions() {
            if !a.is_system_sounds
                && !a.process_name.trim().is_empty()
                && !map
                    .keys()
                    .any(|k: &String| k.eq_ignore_ascii_case(&a.process_name))
            {
                map.insert(a.process_name, "Playing Audio".to_string());
            }
        }
        map
    }

    fn refresh_live_snapshot(&mut self) {
        self.live_idle_secs = platform::get_input_idle_seconds();
        self.live_os_idle_secs = platform::get_os_last_input_seconds();
        self.filtered_phantom_count = platform::get_filtered_phantom_input_count();
        self.live_report = evaluate_activity_with_config(&self.working);
        self.live_taskbar = platform::get_taskbar_auto_hide();
        self.is_installed_app = installer::is_installed();
    }

    fn set_hover(&mut self, title: impl Into<SharedString>, body: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.hover_title = title.into();
        self.hover_body = body.into();
        cx.notify();
    }

    fn mark_dirty(&mut self) {
        self.is_dirty = true;
        self.status_toast = None;
    }

    fn save_and_apply(&mut self, cx: &mut Context<Self>) {
        platform::set_taskbar_auto_hide(self.taskbar_auto_hide);
        let startup_res = installer::set_startup_enabled(self.startup_enabled, None);
        match self.engine.save_config(self.working.clone()) {
            Ok(()) => {
                self.is_dirty = false;
                self.live_taskbar = self.taskbar_auto_hide;
                self.status_toast = Some(match startup_res {
                    Ok(()) => "Saved & applied live (config.json hot-reloads automatically).".to_string(),
                    Err(e) => format!("Config saved, but startup update reported: {e}"),
                });
            }
            Err(err) => {
                self.status_toast = Some(format!("Could not save config.json: {err}"));
            }
        }
        cx.notify();
    }

    fn discard_changes(&mut self, cx: &mut Context<Self>) {
        self.engine.load_config_if_changed();
        self.working = self.engine.config.clone();
        self.taskbar_auto_hide = platform::get_taskbar_auto_hide();
        self.startup_enabled = installer::is_startup_enabled();
        self.is_dirty = false;
        self.status_toast = Some("Discarded unsaved edits.".to_string());
        cx.notify();
    }

    fn reset_defaults(&mut self, cx: &mut Context<Self>) {
        self.working = AppConfig::default();
        self.taskbar_auto_hide = true;
        self.mark_dirty();
        self.set_hover(
            "DEFAULTS LOADED",
            "Recommended OLED-safe defaults (5-minute timeout, Discord never blocks, music apps minimize) are loaded. Click 'Save Changes' to apply.",
            cx,
        );
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;

        // Global Ctrl+S saves immediately
        if ks.modifiers.control && ks.key.eq_ignore_ascii_case("s") {
            self.save_and_apply(cx);
            return;
        }

        // Escape clears active search/input first, or closes window
        if ks.key.eq_ignore_ascii_case("escape") {
            if self.active_input != ActiveInput::None {
                match self.active_input {
                    ActiveInput::GlobalSearch if !self.global_search.is_empty() => {
                        self.global_search.clear();
                    }
                    ActiveInput::RuleFilter if !self.rule_filter.is_empty() => {
                        self.rule_filter.clear();
                    }
                    ActiveInput::RuleAdd if !self.rule_add_input.is_empty() => {
                        self.rule_add_input.clear();
                    }
                    _ => self.active_input = ActiveInput::None,
                }
                cx.notify();
                return;
            }
            if !self.global_search.is_empty() {
                self.global_search.clear();
                cx.notify();
                return;
            }
            window.remove_window();
            return;
        }

        // Handle typing when a search or custom-add pill input is focused
        if self.active_input == ActiveInput::None {
            return;
        }

        if ks.key.eq_ignore_ascii_case("enter") {
            if self.active_input == ActiveInput::RuleAdd {
                self.commit_custom_rule_entry(cx);
            }
            return;
        }

        if ks.key.eq_ignore_ascii_case("backspace") {
            self.active_input_buf_mut().pop();
            cx.notify();
            return;
        }

        if !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform {
            if let Some(ref ch) = ks.key_char {
                if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
                    self.active_input_buf_mut().push_str(ch);
                    cx.notify();
                }
            } else if ks.key.eq_ignore_ascii_case("space") {
                self.active_input_buf_mut().push(' ');
                cx.notify();
            }
        }
    }

    fn active_input_buf_mut(&mut self) -> &mut String {
        match self.active_input {
            ActiveInput::GlobalSearch => &mut self.global_search,
            ActiveInput::RuleFilter => &mut self.rule_filter,
            ActiveInput::RuleAdd | ActiveInput::None => &mut self.rule_add_input,
        }
    }

    fn current_rule_list(&self) -> (&Vec<String>, bool) {
        if self.active_page == PageId::AppRules {
            let list = match self.app_sub_tab {
                0 => &self.working.never_block_processes,
                1 => &self.working.ignore_audio_from_processes,
                2 => &self.working.capture_recording_processes,
                3 => &self.working.never_minimize_processes,
                4 => &self.working.ignore_microphone_from_processes,
                _ => &self.working.exempt_foreground_processes,
            };
            (list, true)
        } else {
            match self.media_sub_tab {
                0 => (&self.working.ignore_music_browser_title_patterns, false),
                1 => (&self.working.browser_processes, true),
                2 => (&self.working.video_player_processes, true),
                _ => (&self.working.screen_share_window_title_patterns, false),
            }
        }
    }

    fn current_rule_list_mut(&mut self) -> (&mut Vec<String>, bool) {
        if self.active_page == PageId::AppRules {
            let list = match self.app_sub_tab {
                0 => &mut self.working.never_block_processes,
                1 => &mut self.working.ignore_audio_from_processes,
                2 => &mut self.working.capture_recording_processes,
                3 => &mut self.working.never_minimize_processes,
                4 => &mut self.working.ignore_microphone_from_processes,
                _ => &mut self.working.exempt_foreground_processes,
            };
            (list, true)
        } else {
            match self.media_sub_tab {
                0 => (&mut self.working.ignore_music_browser_title_patterns, false),
                1 => (&mut self.working.browser_processes, true),
                2 => (&mut self.working.video_player_processes, true),
                _ => (&mut self.working.screen_share_window_title_patterns, false),
            }
        }
    }

    fn toggle_rule_item(&mut self, value: String, cx: &mut Context<Self>) {
        let (list, is_proc) = self.current_rule_list_mut();
        let clean = if is_proc {
            clean_process_name(&value)
        } else {
            value.trim().to_string()
        };
        if clean.is_empty() {
            return;
        }
        if let Some(pos) = list.iter().position(|x| x.eq_ignore_ascii_case(&clean)) {
            list.remove(pos);
        } else {
            list.push(clean);
            list.sort_by_key(|a| a.to_lowercase());
        }
        self.mark_dirty();
        cx.notify();
    }

    fn commit_custom_rule_entry(&mut self, cx: &mut Context<Self>) {
        let raw = self.rule_add_input.trim().to_string();
        if raw.is_empty() {
            return;
        }
        let (list, is_proc) = self.current_rule_list_mut();
        let clean = if is_proc {
            clean_process_name(&raw)
        } else {
            raw
        };
        if !clean.is_empty() && !list.iter().any(|x| x.eq_ignore_ascii_case(&clean)) {
            list.push(clean);
            list.sort_by_key(|a| a.to_lowercase());
            self.mark_dirty();
        }
        self.rule_add_input.clear();
        cx.notify();
    }

    fn app_rules_total(&self) -> usize {
        self.working.never_block_processes.len()
            + self.working.ignore_audio_from_processes.len()
            + self.working.capture_recording_processes.len()
            + self.working.never_minimize_processes.len()
            + self.working.ignore_microphone_from_processes.len()
            + self.working.exempt_foreground_processes.len()
    }

    fn media_rules_total(&self) -> usize {
        self.working.ignore_music_browser_title_patterns.len()
            + self.working.browser_processes.len()
            + self.working.video_player_processes.len()
            + self.working.screen_share_window_title_patterns.len()
    }

    // -------------------------------------------------------------------------
    // Sidebar (Apple Music Floating Left Rail + Global Search + Shield Card)
    // -------------------------------------------------------------------------
    fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let search_focused = self.active_input == ActiveInput::GlobalSearch;
        let search_text = self.global_search.clone();
        let app_total = self.app_rules_total();
        let media_total = self.media_rules_total();
        let idle_mins = (self.working.idle_timeout_seconds as f64 / 60.0).round().max(1.0) as u32;

        div()
            .w(px(248.))
            .h_full()
            .flex_shrink_0()
            .bg(c(theme::SIDEBAR_BG))
            .border_1()
            .border_color(c(theme::BORDER))
            .rounded(px(14.))
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            // Brand header
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(2.))
                    .py(px(2.))
                    .child(
                        div()
                            .w(px(34.))
                            .h(px(34.))
                            .rounded(px(10.))
                            .bg(c(theme::ACCENT_SOFT))
                            .border_1()
                            .border_color(c(theme::ACCENT_DARK))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(theme::ACCENT))
                            .child("◆"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(theme::TEXT_PRIMARY))
                                    .child("StillGuard"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(c(theme::TEXT_MUTED))
                                    .child("Native Rust • GPUI"),
                            ),
                    ),
            )
            // Apple Music-style top-left Global Search Pill
            .child(
                div()
                    .id("global-search-pill")
                    .h(px(34.))
                    .w_full()
                    .px(px(11.))
                    .rounded(px(10.))
                    .bg(c(theme::SURFACE_ELEVATED))
                    .border_1()
                    .border_color(if search_focused {
                        c(theme::ACCENT)
                    } else {
                        c(theme::BORDER)
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .cursor_text()
                    .tooltip(build_tooltip(
                        "Quick Settings Search",
                        "Click and type any keyword (like 'Discord', 'taskbar', 'controller', 'startup', or 'OBS') to jump straight to any setting.",
                    ))
                    .on_hover(cx.listener(|this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(
                                "QUICK SETTINGS SEARCH",
                                "Click and type any keyword (like 'Discord', 'taskbar', 'controller', 'startup', or 'OBS') to jump straight to any setting.",
                                cx,
                            );
                        }
                    }))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.active_input = ActiveInput::GlobalSearch;
                        this.focus_handle.focus(window, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(if search_focused {
                                        c(theme::ACCENT)
                                    } else {
                                        c(theme::TEXT_MUTED)
                                    })
                                    .child("⌕"),
                            )
                            .child(if search_text.is_empty() && !search_focused {
                                div()
                                    .text_xs()
                                    .text_color(c(theme::TEXT_MUTED))
                                    .truncate()
                                    .child("Search settings...")
                            } else {
                                div()
                                    .text_xs()
                                    .text_color(c(theme::TEXT_PRIMARY))
                                    .truncate()
                                    .child(if search_focused {
                                        format!("{search_text}|")
                                    } else {
                                        search_text.clone()
                                    })
                            }),
                    )
                    .when(!search_text.is_empty(), |d| {
                        d.child(
                            div()
                                .id("global-search-clear")
                                .w(px(18.))
                                .h(px(18.))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(c(theme::TEXT_MUTED))
                                .cursor_pointer()
                                .hover(|s| s.bg(c(theme::HOVER)).text_color(c(theme::TEXT_PRIMARY)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.global_search.clear();
                                    cx.notify();
                                }))
                                .child("×"),
                        )
                    }),
            )
            // Navigation sections
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .id("sidebar-scroll")
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(self.render_nav_header("GENERAL"))
                    .child(self.render_nav_pill(
                        PageId::Protection,
                        "◈",
                        None,
                        "Set idle timeout, Windows taskbar auto-hide, and background sweep timing.",
                        cx,
                    ))
                    .child(self.render_nav_pill(
                        PageId::Exemptions,
                        "✦",
                        None,
                        "Control which active videos, games, controllers, calls, and recordings pause minimization.",
                        cx,
                    ))
                    .child(self.render_nav_header("APPS & RULES"))
                    .child(self.render_nav_pill(
                        PageId::AppRules,
                        "⊞",
                        Some(app_total.to_string()),
                        "Visually pick running or installed apps across Never Block, Music Apps, Recording, Never Minimize, Mic Utilities, and Focused Exempt.",
                        cx,
                    ))
                    .child(self.render_nav_pill(
                        PageId::MediaBrowsers,
                        "▶",
                        Some(media_total.to_string()),
                        "Customize browser music tab keywords, recognized browsers, video players, and screen-share window phrases.",
                        cx,
                    ))
                    .child(self.render_nav_header("SYSTEM"))
                    .child(self.render_nav_pill(
                        PageId::SystemStartup,
                        "⚙",
                        None,
                        "Toggle Windows boot/logon auto-start, clean system installation/uninstall, tray icon, and logging.",
                        cx,
                    ))
                    .child(self.render_nav_pill(
                        PageId::Diagnostics,
                        "∿",
                        None,
                        "Inspect live idle countdown, active exemptions, foreground window, and visible windows right now.",
                        cx,
                    )),
            )
            // Bottom OLED Guard Profile Card
            .child(
                div()
                    .id("sidebar-profile-card")
                    .w_full()
                    .bg(c(theme::SURFACE))
                    .border_1()
                    .border_color(c(theme::BORDER_SUBTLE))
                    .rounded(px(11.))
                    .px(px(12.))
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .tooltip(build_tooltip(
                        "Active OLED Protection Profile",
                        "Summary of your current idle timeout, taskbar auto-hide, and Windows boot startup configuration.",
                    ))
                    .on_hover(cx.listener(|this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(
                                "ACTIVE OLED PROTECTION PROFILE",
                                "Summary of your current idle timeout, taskbar auto-hide, and Windows boot startup configuration.",
                                cx,
                            );
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .w(px(7.))
                                    .h(px(7.))
                                    .rounded_full()
                                    .bg(if self.engine.is_manual_paused {
                                        c(theme::WARNING)
                                    } else {
                                        c(theme::ACCENT)
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if self.engine.is_manual_paused {
                                        c(theme::WARNING)
                                    } else {
                                        c(theme::ACCENT)
                                    })
                                    .child(if self.engine.is_manual_paused {
                                        "OLED Guard Paused"
                                    } else {
                                        "OLED Guard Active"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::TEXT_MUTED))
                            .truncate()
                            .child(format!(
                                "{idle_mins}m idle • Startup {}",
                                if self.startup_enabled { "ON" } else { "OFF" }
                            )),
                    ),
            )
            .into_any_element()
    }

    fn render_nav_header(&self, label: &'static str) -> AnyElement {
        div()
            .pt(px(10.))
            .pb(px(3.))
            .pl(px(10.))
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .text_color(c(theme::TEXT_MUTED))
            .child(label)
            .into_any_element()
    }

    fn render_nav_pill(
        &self,
        page: PageId,
        glyph: &'static str,
        badge: Option<String>,
        explanation: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.global_search.trim().is_empty() && self.active_page == page;
        let title = page.title();

        div()
            .id(SharedString::from(format!("nav-{}", page.index())))
            .h(px(36.))
            .w_full()
            .px(px(10.))
            .rounded(px(9.))
            .flex()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .when(active, |d| d.bg(c(theme::ACCENT_SOFT)))
            .when(!active, |d| d.hover(|s| s.bg(c(0x181D29))))
            .tooltip(build_tooltip(title, explanation))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(title.to_uppercase(), explanation, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.global_search.clear();
                this.active_input = ActiveInput::None;
                this.active_page = page;
                if page == PageId::Diagnostics {
                    this.refresh_live_snapshot();
                } else if page == PageId::AppRules || page == PageId::MediaBrowsers {
                    this.running_apps = Self::scan_running_apps();
                }
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .min_w_0()
                    .child(
                        div()
                            .w(px(3.))
                            .h(px(16.))
                            .rounded_full()
                            .bg(if active {
                                c(theme::ACCENT)
                            } else {
                                c(theme::SIDEBAR_BG)
                            }),
                    )
                    .child(
                        div()
                            .w(px(16.))
                            .flex()
                            .justify_center()
                            .text_sm()
                            .text_color(if active {
                                c(theme::ACCENT)
                            } else {
                                c(theme::TEXT_MUTED)
                            })
                            .child(glyph),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(if active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if active {
                                c(theme::TEXT_PRIMARY)
                            } else {
                                c(theme::TEXT_SECONDARY)
                            })
                            .truncate()
                            .child(title),
                    ),
            )
            .when_some(badge, |d, b| {
                d.child(
                    div()
                        .px(px(7.))
                        .py(px(2.))
                        .rounded_full()
                        .bg(if active {
                            c(0x143E35)
                        } else {
                            c(theme::SURFACE_ELEVATED)
                        })
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(if active {
                            c(theme::ACCENT)
                        } else {
                            c(theme::TEXT_MUTED)
                        })
                        .child(b),
                )
            })
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Hero Header + Apple Music "Now Protecting" Scrubber Capsule
    // -------------------------------------------------------------------------
    fn render_hero_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let in_search = !self.global_search.trim().is_empty();
        let glow_hex = if in_search {
            theme::PAGE_HEADER_GLOWS[6]
        } else {
            theme::PAGE_HEADER_GLOWS[self.active_page.index()]
        };
        let title = if in_search {
            "Search Settings".to_string()
        } else {
            self.active_page.title().to_string()
        };
        let subtitle = if in_search {
            format!(
                "Settings matching \"{}\" — click any result to jump straight to its page.",
                self.global_search.trim()
            )
        } else {
            self.active_page.subtitle().to_string()
        };

        let timeout = f64::from(self.working.idle_timeout_seconds.max(10));
        let ratio = (self.live_idle_secs / timeout).clamp(0.0, 1.0) as f32;

        let (cap_primary, cap_dot) = if self.engine.is_manual_paused {
            ("Protection Paused".to_string(), c(theme::WARNING))
        } else if self.live_report.is_exempt_active {
            let reason = self
                .live_report
                .reasons
                .first()
                .cloned()
                .unwrap_or_else(|| "Activity".to_string());
            (format!("Exempt • {reason}"), c(theme::WARNING))
        } else {
            (
                format!(
                    "Monitoring • {:.0}s / {}s",
                    self.live_idle_secs, self.working.idle_timeout_seconds
                ),
                c(theme::ACCENT),
            )
        };
        let win_count = self.live_report.visible_windows.len();
        let cap_secondary = format!(
            "Taskbar {} • {} window{}",
            if self.live_taskbar { "Auto-Hide" } else { "Visible" },
            win_count,
            if win_count == 1 { "" } else { "s" }
        );
        let is_paused = self.engine.is_manual_paused;

        div()
            .w_full()
            .bg(linear_gradient(
                180.,
                linear_color_stop(hsla(glow_hex), 0.),
                linear_color_stop(hsla(theme::STAGE_BG), 1.),
            ))
            .border_b_1()
            .border_color(c(theme::BORDER_SUBTLE))
            .px(px(24.))
            .py(px(16.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(theme::TEXT_PRIMARY))
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::TEXT_SECONDARY))
                            .truncate()
                            .child(subtitle),
                    ),
            )
            // Apple Music "Now Protecting" capsule with live scrubber & quick actions
            .child(
                div()
                    .id("now-protecting-capsule")
                    .w(px(336.))
                    .flex_shrink_0()
                    .bg(c(theme::SURFACE))
                    .border_1()
                    .border_color(c(theme::BORDER_HIGHLIGHT))
                    .rounded(px(11.))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .tooltip(build_tooltip(
                        "Live Protection Capsule",
                        "Real-time StillGuard monitoring status and idle progress bar. Use the buttons on the right to pause for 1 hour or test minimizing all open windows immediately.",
                    ))
                    .on_hover(cx.listener(|this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(
                                "LIVE PROTECTION CAPSULE",
                                "Real-time StillGuard monitoring status and idle progress bar. Use the quick buttons to pause for 1 hour or minimize open windows immediately.",
                                cx,
                            );
                        }
                    }))
                    .child(
                        div()
                            .px(px(12.))
                            .py(px(8.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(9.))
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .w(px(8.))
                                            .h(px(8.))
                                            .rounded_full()
                                            .bg(cap_dot)
                                            .flex_shrink_0(),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(c(theme::TEXT_PRIMARY))
                                                    .truncate()
                                                    .child(cap_primary),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(c(theme::TEXT_MUTED))
                                                    .truncate()
                                                    .child(cap_secondary),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .id("cap-pause")
                                            .w(px(30.))
                                            .h(px(28.))
                                            .rounded(px(8.))
                                            .bg(if is_paused {
                                                c(theme::ACCENT_SOFT)
                                            } else {
                                                c(theme::SURFACE_ELEVATED)
                                            })
                                            .border_1()
                                            .border_color(if is_paused {
                                                c(theme::ACCENT_DARK)
                                            } else {
                                                c(theme::BORDER)
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_xs()
                                            .text_color(if is_paused {
                                                c(theme::ACCENT)
                                            } else {
                                                c(theme::TEXT_PRIMARY)
                                            })
                                            .cursor_pointer()
                                            .hover(|s| s.bg(c(theme::HOVER)))
                                            .tooltip(build_tooltip(
                                                "Pause / Resume Protection",
                                                "Temporarily pauses OLED auto-minimization for 1 hour, or resumes immediately if paused.",
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if this.engine.is_manual_paused {
                                                    this.engine.resume();
                                                } else {
                                                    this.engine.pause_for_hours(1);
                                                }
                                                this.refresh_live_snapshot();
                                                cx.notify();
                                            }))
                                            .child(if is_paused { "▶" } else { "⏸" }),
                                    )
                                    .child(
                                        div()
                                            .id("cap-min")
                                            .w(px(30.))
                                            .h(px(28.))
                                            .rounded(px(8.))
                                            .bg(c(theme::SURFACE_ELEVATED))
                                            .border_1()
                                            .border_color(c(theme::BORDER))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_xs()
                                            .text_color(c(theme::TEXT_PRIMARY))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(c(theme::HOVER)))
                                            .tooltip(build_tooltip(
                                                "Minimize All Windows Now",
                                                "Immediately sweeps open windows (respecting your Never Minimize list) so you can preview OLED desktop protection.",
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let n = minimize_all_apps_with_config(&this.working);
                                                this.set_hover(
                                                    "OLED DESKTOP SWEEP COMPLETE",
                                                    if n > 0 {
                                                        format!("Minimized {n} open window(s). Pair with a pure-black (#000000) desktop wallpaper for true OLED pixel rest.")
                                                    } else {
                                                        "Desktop is already clear (no eligible open windows to minimize).".to_string()
                                                    },
                                                    cx,
                                                );
                                                this.refresh_live_snapshot();
                                                cx.notify();
                                            }))
                                            .child("▁"),
                                    ),
                            ),
                    )
                    // Apple Music bottom progress scrubber bar
                    .child(
                        div()
                            .h(px(3.))
                            .w_full()
                            .bg(c(theme::BORDER_SUBTLE))
                            .child(div().h_full().w(relative(ratio)).bg(cap_dot)),
                    ),
            )
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Reusable Setting Rows (Inset Rounded Hover Pill + Dual Hover Tooltips)
    // -------------------------------------------------------------------------
    fn render_toggle_row(
        &self,
        id: &'static str,
        title: &'static str,
        subtitle: &'static str,
        explanation: &'static str,
        checked: bool,
        on_toggle: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(id)
            .mx(px(6.))
            .my(px(2.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(9.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .cursor_pointer()
            .hover(|s| s.bg(c(theme::SURFACE_HOVER)))
            .tooltip(build_tooltip(title, explanation))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(title.to_uppercase(), explanation, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                on_toggle(this, cx);
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(theme::TEXT_PRIMARY))
                                    .child(title),
                            )
                            .child(render_info_badge()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::TEXT_SECONDARY))
                            .child(subtitle),
                    ),
            )
            .child(render_toggle_switch(checked))
            .into_any_element()
    }

    fn render_stepper_row(
        &self,
        id: &'static str,
        title: &'static str,
        subtitle: &'static str,
        explanation: &'static str,
        value_label: String,
        ratio: f32,
        on_dec: impl Fn(&mut Self) + 'static,
        on_inc: impl Fn(&mut Self) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let dec_id = SharedString::from(format!("{id}-dec"));
        let inc_id = SharedString::from(format!("{id}-inc"));

        div()
            .id(id)
            .mx(px(6.))
            .my(px(2.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(9.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .hover(|s| s.bg(c(theme::SURFACE_HOVER)))
            .tooltip(build_tooltip(title, explanation))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(title.to_uppercase(), explanation, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(7.))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(c(theme::TEXT_PRIMARY))
                                            .child(title),
                                    )
                                    .child(render_info_badge()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(c(theme::TEXT_SECONDARY))
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .px(px(12.))
                            .py(px(4.))
                            .rounded_full()
                            .bg(c(theme::ACCENT_SOFT))
                            .border_1()
                            .border_color(c(theme::ACCENT_DARK))
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(theme::ACCENT))
                            .child(value_label),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .id(dec_id)
                            .w(px(28.))
                            .h(px(26.))
                            .rounded(px(8.))
                            .bg(c(theme::SURFACE_ELEVATED))
                            .border_1()
                            .border_color(c(theme::BORDER))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(theme::TEXT_PRIMARY))
                            .cursor_pointer()
                            .hover(|s| s.bg(c(theme::HOVER)).border_color(c(theme::BORDER_HIGHLIGHT)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_dec(this);
                                this.mark_dirty();
                                cx.notify();
                            }))
                            .child("−"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(7.))
                            .rounded_full()
                            .bg(c(0x283144))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(ratio.clamp(0.02, 1.0)))
                                    .rounded_full()
                                    .bg(c(theme::ACCENT)),
                            ),
                    )
                    .child(
                        div()
                            .id(inc_id)
                            .w(px(28.))
                            .h(px(26.))
                            .rounded(px(8.))
                            .bg(c(theme::SURFACE_ELEVATED))
                            .border_1()
                            .border_color(c(theme::BORDER))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(theme::TEXT_PRIMARY))
                            .cursor_pointer()
                            .hover(|s| s.bg(c(theme::HOVER)).border_color(c(theme::BORDER_HIGHLIGHT)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_inc(this);
                                this.mark_dirty();
                                cx.notify();
                            }))
                            .child("+"),
                    ),
            )
            .into_any_element()
    }

    fn render_segmented_row(
        &self,
        id: &'static str,
        title: &'static str,
        subtitle: &'static str,
        explanation: &'static str,
        options: &[(&'static str, &'static str)],
        selected: Option<usize>,
        on_pick: impl Fn(&mut Self, usize) + Copy + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut bar = div()
            .w_full()
            .p(px(3.))
            .rounded(px(10.))
            .bg(c(theme::SEGMENT_TRACK))
            .border_1()
            .border_color(c(theme::BORDER))
            .flex()
            .items_center()
            .gap(px(3.));

        for (idx, (label, seg_tip)) in options.iter().enumerate() {
            let is_sel = selected == Some(idx);
            let seg_id = SharedString::from(format!("{id}-seg-{idx}"));
            let seg_label = *label;
            let seg_explanation = *seg_tip;
            bar = bar.child(
                div()
                    .id(seg_id)
                    .flex_1()
                    .h(px(28.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(if is_sel {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .cursor_pointer()
                    .when(is_sel, |d| {
                        d.bg(c(theme::SEGMENT_ACTIVE))
                            .border_1()
                            .border_color(c(theme::ACCENT_DARK))
                            .text_color(c(theme::ACCENT))
                    })
                    .when(!is_sel, |d| {
                        d.text_color(c(theme::TEXT_SECONDARY))
                            .hover(|s| s.bg(c(0x181E2A)).text_color(c(theme::TEXT_PRIMARY)))
                    })
                    .tooltip(build_tooltip_owned(
                        format!("{title} • {seg_label}"),
                        seg_explanation.to_string(),
                    ))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(
                                format!("{} • {}", title.to_uppercase(), seg_label.to_uppercase()),
                                seg_explanation,
                                cx,
                            );
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_pick(this, idx);
                        this.mark_dirty();
                        cx.notify();
                    }))
                    .child(seg_label),
            );
        }

        div()
            .id(id)
            .mx(px(6.))
            .my(px(2.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(9.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .hover(|s| s.bg(c(theme::SURFACE_HOVER)))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(title.to_uppercase(), explanation, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(theme::TEXT_PRIMARY))
                                    .child(title),
                            )
                            .child(render_info_badge()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::TEXT_SECONDARY))
                            .child(subtitle),
                    ),
            )
            .child(bar)
            .into_any_element()
    }

    fn render_action_row(
        &self,
        id: &'static str,
        title: &'static str,
        subtitle: impl Into<SharedString>,
        button_label: &'static str,
        explanation: &'static str,
        accent_style: bool,
        danger_style: bool,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let btn_id = SharedString::from(format!("{id}-btn"));

        div()
            .id(id)
            .mx(px(6.))
            .my(px(2.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(9.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(14.))
            .hover(|s| s.bg(c(theme::SURFACE_HOVER)))
            .tooltip(build_tooltip(title, explanation))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(title.to_uppercase(), explanation, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(theme::TEXT_PRIMARY))
                                    .child(title),
                            )
                            .child(render_info_badge()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::TEXT_SECONDARY))
                            .child(subtitle.into()),
                    ),
            )
            .child(
                div()
                    .id(btn_id)
                    .px(px(14.))
                    .h(px(32.))
                    .rounded(px(9.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .cursor_pointer()
                    .when(accent_style, |d| {
                        d.bg(c(theme::ACCENT_SOFT))
                            .border_1()
                            .border_color(c(theme::ACCENT_DARK))
                            .text_color(c(theme::ACCENT))
                            .hover(|s| s.bg(c(0x143E35)).border_color(c(theme::ACCENT)))
                    })
                    .when(danger_style, |d| {
                        d.bg(c(theme::DANGER_SOFT))
                            .border_1()
                            .border_color(c(theme::DANGER))
                            .text_color(c(0xFECACA))
                            .hover(|s| s.bg(c(theme::DANGER)).text_color(c(0xFFFFFF)))
                    })
                    .when(!accent_style && !danger_style, |d| {
                        d.bg(c(theme::SURFACE_ELEVATED))
                            .border_1()
                            .border_color(c(theme::BORDER))
                            .text_color(c(theme::TEXT_PRIMARY))
                            .hover(|s| s.bg(c(theme::HOVER)).border_color(c(theme::BORDER_HIGHLIGHT)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_click(this, cx);
                        cx.notify();
                    }))
                    .child(button_label),
            )
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Page 0: Protection & Timer
    // -------------------------------------------------------------------------
    fn render_protection_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let idle_mins = (self.working.idle_timeout_seconds as f64 / 60.0)
            .round()
            .clamp(1.0, 120.0) as u32;
        let idle_presets: &[(&str, &str)] = &[
            ("2 min", "Aggressive OLED protection — clears static windows after 2 minutes of inactivity."),
            ("5 min (Default)", "Recommended balance — protects your OLED panel after 5 minutes away without interrupting brief pauses."),
            ("10 min", "Relaxed protection — waits 10 minutes before minimizing open windows."),
            ("15 min", "Extended reading timeout — waits 15 minutes before minimizing open windows."),
            ("30 min", "Long timeout — waits 30 minutes of complete inactivity before minimizing."),
        ];
        let preset_vals = [2u32, 5, 10, 15, 30];
        let selected_preset = preset_vals.iter().position(|&m| m == idle_mins);

        let main_card = render_section_card(
            "OLED Screen Protection",
            vec![
                self.render_stepper_row(
                    "idle-timeout",
                    "Idle Timeout",
                    "Minimize open windows automatically after this period of inactivity.",
                    "How long your PC must have zero mouse, keyboard, controller, or exempt media activity before StillGuard minimizes all open windows to prevent static OLED burn-in. Default: 5 minutes.",
                    if idle_mins == 1 {
                        "1 min".to_string()
                    } else {
                        format!("{idle_mins} min")
                    },
                    idle_mins as f32 / 120.0,
                    |this| {
                        let m = (this.working.idle_timeout_seconds / 60).saturating_sub(1).max(1);
                        this.working.idle_timeout_seconds = m * 60;
                    },
                    |this| {
                        let m = ((this.working.idle_timeout_seconds / 60) + 1).min(120);
                        this.working.idle_timeout_seconds = m * 60;
                    },
                    cx,
                ),
                self.render_segmented_row(
                    "idle-presets",
                    "Quick Idle Presets",
                    "Pick a recommended OLED burn-in protection timeout in one click.",
                    "Apple-style segmented shortcuts for Idle Timeout. 2–5 minutes offers strong burn-in protection; 10–15 minutes suits long reading sessions.",
                    idle_presets,
                    selected_preset,
                    |this, idx| {
                        let vals = [2u32, 5, 10, 15, 30];
                        this.working.idle_timeout_seconds = vals[idx] * 60;
                    },
                    cx,
                ),
                self.render_toggle_row(
                    "taskbar-autohide",
                    "Auto-Hide Windows Taskbar",
                    "Automatically hides the Windows taskbar when your pointer leaves the screen edge.",
                    "Eliminates the #1 cause of OLED monitor burn-in: static taskbar icons, Start button, and clock. Backed up on install and restored cleanly on uninstall.",
                    self.taskbar_auto_hide,
                    |this, _| {
                        this.taskbar_auto_hide = !this.taskbar_auto_hide;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_action_row(
                    "test-minimize",
                    "Test OLED Desktop Clear",
                    "Immediately minimize open windows (respecting your Never Minimize list).",
                    "Minimize All Now",
                    "Runs StillGuard's window sweep right now so you can verify how cleanly your OLED desktop clears.",
                    true,
                    false,
                    |this, cx| {
                        let n = minimize_all_apps_with_config(&this.working);
                        this.set_hover(
                            "OLED DESKTOP SWEEP COMPLETE",
                            if n > 0 {
                                format!("Minimized {n} open window(s). Pair with a pure-black (#000000) desktop wallpaper for true OLED pixel rest.")
                            } else {
                                "Desktop is already clear (no eligible open windows to minimize).".to_string()
                            },
                            cx,
                        );
                    },
                    cx,
                ),
            ],
        );

        let poll = self.working.poll_interval_seconds.clamp(1, 30);
        let cooldown = self.working.recheck_minimize_cooldown_seconds.clamp(10, 300);

        let timing_card = render_section_card(
            "Background Sweep Timing",
            vec![
                self.render_stepper_row(
                    "poll-interval",
                    "Background Check Interval",
                    "How frequently StillGuard checks idle time, audio playback, and controllers.",
                    "Controls how often StillGuard evaluates idle time, WASAPI audio, controllers, webcam, and mic status. Default is 5 seconds — responsive while using ~0% CPU.",
                    format!("{poll} sec"),
                    poll as f32 / 30.0,
                    |this| {
                        this.working.poll_interval_seconds =
                            this.working.poll_interval_seconds.saturating_sub(1).max(1);
                    },
                    |this| {
                        this.working.poll_interval_seconds =
                            (this.working.poll_interval_seconds + 1).min(30);
                    },
                    cx,
                ),
                self.render_stepper_row(
                    "remin-cooldown",
                    "Re-Minimize Cooldown",
                    "Minimum wait before minimizing again if a popup appears while you stay away.",
                    "After StillGuard minimizes your windows, it waits at least this many seconds before sweeping again if a notification or popup restores a window while you stay idle. Default: 60 seconds.",
                    format!("{cooldown} sec"),
                    cooldown as f32 / 300.0,
                    |this| {
                        this.working.recheck_minimize_cooldown_seconds = this
                            .working
                            .recheck_minimize_cooldown_seconds
                            .saturating_sub(10)
                            .max(10);
                    },
                    |this| {
                        this.working.recheck_minimize_cooldown_seconds =
                            (this.working.recheck_minimize_cooldown_seconds + 10).min(300);
                    },
                    cx,
                ),
            ],
        );

        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(main_card)
            .child(timing_card)
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Page 1: Smart Exemptions
    // -------------------------------------------------------------------------
    fn render_exemptions_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let sens_vals = [0.0005f64, 0.001, 0.005, 0.02];
        let mut best_sens = 1usize;
        let mut best_diff = f64::MAX;
        for (i, &v) in sens_vals.iter().enumerate() {
            let d = (self.working.audio_peak_threshold - v).abs();
            if d < best_diff {
                best_diff = d;
                best_sens = i;
            }
        }
        let sens_opts: &[(&str, &str)] = &[
            ("High (0.0005)", "Most sensitive — detects very quiet audio scenes, though faint hiss on some streams may keep windows open."),
            ("Default (0.001)", "Recommended default — reliably detects movies and streams while ignoring silent/paused players."),
            ("Medium (0.005)", "Moderate threshold — ignores low ambient noise and requires clearly audible playback."),
            ("Low (0.02)", "Strict threshold — only louder audio playback pauses OLED auto-minimization."),
        ];

        let media_card = render_section_card(
            "Video & Audible Playback",
            vec![
                self.render_toggle_row(
                    "ex-audio",
                    "Keep Open for Videos with Sound",
                    "Pause auto-minimize while a visible video player or browser plays audible audio.",
                    "Uses Windows Core Audio (WASAPI) across all active output devices to detect real audio output. Muted or paused videos still minimize, and music apps or Discord never block.",
                    self.working.check_audio_playback,
                    |this, _| {
                        this.working.check_audio_playback = !this.working.check_audio_playback;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_toggle_row(
                    "ex-visible-audio",
                    "Require Visible Window for Audio",
                    "Ignore audio coming from hidden or already-minimized background apps.",
                    "When ON (recommended), an app producing sound only pauses OLED protection if it currently has a visible, non-minimized window on screen.",
                    self.working.require_visible_window_for_audio,
                    |this, _| {
                        this.working.require_visible_window_for_audio =
                            !this.working.require_visible_window_for_audio;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_toggle_row(
                    "ex-silent-video",
                    "Keep Muted Fullscreen Video Players Open",
                    "Prevent dedicated video players (VLC, mpv, Plex, etc.) from minimizing when fullscreen even if silent.",
                    "When ON, apps in your Video Players list stay open while fullscreen even if paused or muted. Leave OFF (default) so paused movies still protect your OLED panel.",
                    self.working.exempt_fullscreen_video_players_when_silent,
                    |this, _| {
                        this.working.exempt_fullscreen_video_players_when_silent =
                            !this.working.exempt_fullscreen_video_players_when_silent;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_segmented_row(
                    "audio-sens",
                    "Audio Detection Sensitivity",
                    "Minimum audio peak level needed to count a visible window as actively playing video.",
                    "Controls the WASAPI peak meter threshold. Default (0.001) catches quiet dialogue while ignoring silent streams.",
                    sens_opts,
                    Some(best_sens),
                    |this, idx| {
                        let vals = [0.0005f64, 0.001, 0.005, 0.02];
                        this.working.audio_peak_threshold = vals[idx];
                    },
                    cx,
                ),
            ],
        );

        let gaming_card = render_section_card(
            "Gaming & Controllers",
            vec![
                self.render_toggle_row(
                    "ex-d3d",
                    "Fullscreen Direct3D Games",
                    "Keep exclusive fullscreen Direct3D games open automatically.",
                    "Queries Windows' SHQueryUserNotificationState API for exclusive fullscreen Direct3D games so StillGuard never minimizes your game during cutscenes or lobbies.",
                    self.working.check_d3d_fullscreen,
                    |this, _| {
                        this.working.check_d3d_fullscreen = !this.working.check_d3d_fullscreen;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_toggle_row(
                    "ex-xinput",
                    "Xbox & XInput Controllers",
                    "Detect button presses, triggers, and thumbstick movement on XInput gamepads.",
                    "Monitors up to 4 connected Xbox or Steam Input controllers via XInput with deadzone filtering so minor desk stick drift never defeats OLED protection.",
                    self.working.check_gamepad_input,
                    |this, _| {
                        this.working.check_gamepad_input = !this.working.check_gamepad_input;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_toggle_row(
                    "ex-dinput",
                    "PlayStation, Switch & USB Controllers",
                    "Detect DualSense, DualShock 4, Switch Pro, steering wheels, and flight sticks.",
                    "Uses Windows multimedia joystick APIs (winmm.dll) with analog deadzone filtering so desk drift never blocks protection.",
                    self.working.check_direct_input_controllers,
                    |this, _| {
                        this.working.check_direct_input_controllers =
                            !this.working.check_direct_input_controllers;
                        this.mark_dirty();
                    },
                    cx,
                ),
            ],
        );

        let calls_card = render_section_card(
            "Calls, Recording & Screen Sharing",
            vec![
                self.render_toggle_row(
                    "ex-webcam",
                    "Active Webcam Protection",
                    "Pause auto-minimize while a video call or camera app uses your webcam.",
                    "Reads Windows' CapabilityAccessManager ConsentStore to detect live webcam usage (Zoom, Teams, Google Meet). Apps in Never Block (like Discord) are ignored.",
                    self.working.check_webcam_active,
                    |this, _| {
                        this.working.check_webcam_active = !this.working.check_webcam_active;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_toggle_row(
                    "ex-mic",
                    "Active Microphone Protection",
                    "Pause auto-minimize while a call app actively uses your microphone.",
                    "Detects live microphone usage while ignoring always-on mic utilities (NVIDIA Broadcast, Krisp, Voicemeeter, Sonar, WaveLink) and Never Block apps.",
                    self.working.check_microphone_active,
                    |this, _| {
                        this.working.check_microphone_active =
                            !this.working.check_microphone_active;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_toggle_row(
                    "ex-rec",
                    "Screen Recording & Screen Sharing",
                    "Pause while capture studios run or a screen-sharing banner is visible.",
                    "Checks your Recording Apps list (OBS Studio, Streamlabs, XSplit, Loom) and visible screen-sharing indicator banners so active recordings stay undisturbed.",
                    self.working.check_screen_recording_and_sharing,
                    |this, _| {
                        this.working.check_screen_recording_and_sharing =
                            !this.working.check_screen_recording_and_sharing;
                        this.mark_dirty();
                    },
                    cx,
                ),
            ],
        );

        let adv_card = render_section_card(
            "Advanced Windows Signals (Optional)",
            vec![
                self.render_toggle_row(
                    "ex-pres",
                    "Respect Windows Presentation Mode",
                    "Pause auto-minimize while Windows Presentation Mode is active.",
                    "Optional: defers minimization when Windows reports Presentation Mode (QUNS_PRESENTATION_MODE). Off by default.",
                    self.working.check_presentation_mode,
                    |this, _| {
                        this.working.check_presentation_mode =
                            !this.working.check_presentation_mode;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_toggle_row(
                    "ex-dispreq",
                    "Respect 'Keep Display Awake' Requests",
                    "Honor apps holding Windows' ES_DISPLAY_REQUIRED power flag.",
                    "Optional (OFF by default): some browsers and game launchers hold this flag permanently even when idle, so leave OFF unless specifically needed.",
                    self.working.check_display_required,
                    |this, _| {
                        this.working.check_display_required = !this.working.check_display_required;
                        this.mark_dirty();
                    },
                    cx,
                ),
            ],
        );

        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(media_card)
            .child(gaming_card)
            .child(calls_card)
            .child(adv_card)
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Pages 2 & 3: Visual App & Keyword Picker (Apple Music Segmented Switcher)
    // -------------------------------------------------------------------------
    fn render_rules_page(&self, is_app_page: bool, cx: &mut Context<Self>) -> AnyElement {
        let app_tabs: &[(&str, &str, &str)] = &[
            (
                "Never Block",
                "Checked apps NEVER block OLED auto-minimize — even while playing sound, using your microphone/webcam, or focused. Example: Discord.",
                "Add app name that should never block (e.g. Discord)...",
            ),
            (
                "Music Apps",
                "Checked music apps still minimize when you go idle while your music keeps playing seamlessly in the background.",
                "Add music player process (e.g. Spotify, foobar2000)...",
            ),
            (
                "Recording",
                "Checked capture & streaming apps pause auto-minimize whenever they are running so recordings are never interrupted.",
                "Add recording app process (e.g. obs64, Loom)...",
            ),
            (
                "Never Minimize",
                "Checked apps remain visible on screen while StillGuard minimizes every other window. Use sparingly on OLED monitors.",
                "Add app that should stay visible...",
            ),
            (
                "Mic Utilities",
                "Always-on microphone filters & mixers ignored by active-mic detection so they never permanently disable OLED protection.",
                "Add mic utility process (e.g. NVIDIA Broadcast, Krisp)...",
            ),
            (
                "Focused Exempt",
                "Checked apps pause auto-minimize whenever they are your active foreground window (even without audio or input).",
                "Add always-exempt foreground app...",
            ),
        ];

        let media_tabs: &[(&str, &str, &str)] = &[
            (
                "Music Tabs",
                "Browser window titles containing any checked keyword (Spotify, YouTube Music, Discord, SoundCloud) still minimize on idle.",
                "Add browser music keyword (e.g. SoundCloud, Tidal)...",
            ),
            (
                "Browsers",
                "Web browsers inspected against your Music Tabs keywords so music tabs minimize while video tabs (YouTube, Twitch, Netflix) stay open.",
                "Add browser process name (e.g. chrome, firefox, brave)...",
            ),
            (
                "Video Players",
                "Dedicated video players recognized when 'Keep Muted Fullscreen Video Players Open' is enabled under Smart Exemptions.",
                "Add video player process (e.g. vlc, mpv, Plex)...",
            ),
            (
                "Screen Share",
                "Visible window title text phrases indicating active screen sharing (e.g. browser or Zoom sharing banners).",
                "Add screen-share window title phrase...",
            ),
        ];

        let tabs = if is_app_page { app_tabs } else { media_tabs };
        let active_tab = if is_app_page {
            self.app_sub_tab.min(tabs.len() - 1)
        } else {
            self.media_sub_tab.min(tabs.len() - 1)
        };
        let counts: Vec<usize> = if is_app_page {
            vec![
                self.working.never_block_processes.len(),
                self.working.ignore_audio_from_processes.len(),
                self.working.capture_recording_processes.len(),
                self.working.never_minimize_processes.len(),
                self.working.ignore_microphone_from_processes.len(),
                self.working.exempt_foreground_processes.len(),
            ]
        } else {
            vec![
                self.working.ignore_music_browser_title_patterns.len(),
                self.working.browser_processes.len(),
                self.working.video_player_processes.len(),
                self.working.screen_share_window_title_patterns.len(),
            ]
        };

        // Segmented sub-tab switcher
        let mut seg_bar = div()
            .w_full()
            .p(px(3.))
            .rounded(px(10.))
            .bg(c(theme::SEGMENT_TRACK))
            .border_1()
            .border_color(c(theme::BORDER))
            .flex()
            .items_center()
            .gap(px(3.));

        for (idx, (name, desc, _)) in tabs.iter().enumerate() {
            let is_sel = idx == active_tab;
            let count = counts[idx];
            let label = format!("{name} ({count})");
            let tab_id = SharedString::from(format!(
                "{}-tab-{idx}",
                if is_app_page { "app" } else { "media" }
            ));
            let tip_title = *name;
            let tip_body = *desc;

            seg_bar = seg_bar.child(
                div()
                    .id(tab_id)
                    .flex_1()
                    .h(px(30.))
                    .px(px(6.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(if is_sel {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .cursor_pointer()
                    .when(is_sel, |d| {
                        d.bg(c(theme::SEGMENT_ACTIVE))
                            .border_1()
                            .border_color(c(theme::ACCENT_DARK))
                            .text_color(c(theme::ACCENT))
                    })
                    .when(!is_sel, |d| {
                        d.text_color(c(theme::TEXT_SECONDARY))
                            .hover(|s| s.bg(c(0x181E2A)).text_color(c(theme::TEXT_PRIMARY)))
                    })
                    .tooltip(build_tooltip(tip_title, tip_body))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(tip_title.to_uppercase(), tip_body, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_app_page {
                            this.app_sub_tab = idx;
                        } else {
                            this.media_sub_tab = idx;
                        }
                        this.rule_filter.clear();
                        cx.notify();
                    }))
                    .child(label),
            );
        }

        let (selected_list, include_running) = self.current_rule_list();
        let selected_set: HashSet<String> = selected_list.iter().map(|s| s.to_lowercase()).collect();

        // Build unified sorted list: selected items first, then detected running apps
        let mut entries: Vec<RunningEntry> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for s in selected_list {
            let low = s.to_lowercase();
            if seen.insert(low.clone()) {
                let run_title = if include_running {
                    self.running_apps
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(s))
                        .map(|(_, v)| v.clone())
                } else {
                    None
                };
                entries.push(RunningEntry {
                    value: s.clone(),
                    is_running: run_title.is_some(),
                    running_title: run_title,
                });
            }
        }
        if include_running && !self.active_only_filter {
            for (proc_name, win_title) in &self.running_apps {
                let low = proc_name.to_lowercase();
                if seen.insert(low) {
                    entries.push(RunningEntry {
                        value: proc_name.clone(),
                        is_running: true,
                        running_title: Some(win_title.clone()),
                    });
                }
            }
        }

        let filter_q = self.rule_filter.trim().to_lowercase();
        let filtered: Vec<RunningEntry> = entries
            .into_iter()
            .filter(|e| {
                if self.active_only_filter && !selected_set.contains(&e.value.to_lowercase()) {
                    return false;
                }
                if filter_q.is_empty() {
                    return true;
                }
                e.value.to_lowercase().contains(&filter_q)
                    || e.running_title
                        .as_deref()
                        .map(|t| t.to_lowercase().contains(&filter_q))
                        .unwrap_or(false)
            })
            .collect();

        let filter_focused = self.active_input == ActiveInput::RuleFilter;
        let add_focused = self.active_input == ActiveInput::RuleAdd;
        let (_, tab_desc, add_placeholder) = tabs[active_tab];
        let active_count = selected_list.len();

        // Build clickable list rows
        let mut list_box = div()
            .id("rule-picker-list")
            .w_full()
            .bg(c(theme::SURFACE))
            .border_1()
            .border_color(c(theme::BORDER))
            .rounded(px(12.))
            .p(px(6.))
            .flex()
            .flex_col()
            .gap(px(2.));

        if filtered.is_empty() {
            list_box = list_box.child(
                div()
                    .px(px(14.))
                    .py(px(18.))
                    .text_xs()
                    .text_color(c(theme::TEXT_MUTED))
                    .child("No matching entries. Use the bar below to add a custom app or keyword."),
            );
        } else {
            for (idx, item) in filtered.into_iter().enumerate() {
                let checked = selected_set.contains(&item.value.to_lowercase());
                let val_clone = item.value.clone();
                let row_id = SharedString::from(format!("rule-row-{idx}-{}", item.value));

                list_box = list_box.child(
                    div()
                        .id(row_id)
                        .h(px(36.))
                        .px(px(10.))
                        .rounded(px(8.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .cursor_pointer()
                        .hover(|s| s.bg(c(theme::SURFACE_HOVER)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_rule_item(val_clone.clone(), cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .min_w_0()
                                .flex_1()
                                .child(render_checkbox(checked))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(if checked {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(if checked {
                                            c(theme::TEXT_PRIMARY)
                                        } else {
                                            c(theme::TEXT_SECONDARY)
                                        })
                                        .truncate()
                                        .child(item.value),
                                ),
                        )
                        .when(item.is_running, |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .flex_shrink_0()
                                    .when_some(item.running_title, |inner, title| {
                                        inner.child(
                                            div()
                                                .max_w(px(200.))
                                                .text_xs()
                                                .text_color(c(theme::TEXT_MUTED))
                                                .truncate()
                                                .child(title),
                                        )
                                    })
                                    .child(
                                        div()
                                            .px(px(8.))
                                            .py(px(2.))
                                            .rounded_full()
                                            .bg(c(theme::SUCCESS_SOFT))
                                            .flex()
                                            .items_center()
                                            .gap(px(5.))
                                            .child(
                                                div()
                                                    .w(px(6.))
                                                    .h(px(6.))
                                                    .rounded_full()
                                                    .bg(c(theme::SUCCESS)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(c(theme::SUCCESS))
                                                    .child("Running"),
                                            ),
                                    ),
                            )
                        }),
                );
            }
        }

        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(seg_bar)
            // Category explanation banner
            .child(
                div()
                    .w_full()
                    .px(px(14.))
                    .py(px(10.))
                    .rounded(px(10.))
                    .bg(c(theme::SURFACE))
                    .border_1()
                    .border_color(c(theme::BORDER))
                    .text_xs()
                    .text_color(c(theme::TEXT_SECONDARY))
                    .child(tab_desc),
            )
            // Filter + count + Selected Only + Refresh toolbar
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("rule-filter-input")
                            .flex_1()
                            .h(px(34.))
                            .px(px(11.))
                            .rounded(px(10.))
                            .bg(c(theme::SURFACE_ELEVATED))
                            .border_1()
                            .border_color(if filter_focused {
                                c(theme::ACCENT)
                            } else {
                                c(theme::BORDER)
                            })
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .cursor_text()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.active_input = ActiveInput::RuleFilter;
                                this.focus_handle.focus(window, cx);
                                cx.notify();
                            }))
                            .child(div().text_xs().text_color(c(theme::TEXT_MUTED)).child("⌕"))
                            .child(if self.rule_filter.is_empty() && !filter_focused {
                                div()
                                    .text_xs()
                                    .text_color(c(theme::TEXT_MUTED))
                                    .child(if include_running {
                                        "Filter apps or running windows..."
                                    } else {
                                        "Filter keywords..."
                                    })
                            } else {
                                div().text_xs().text_color(c(theme::TEXT_PRIMARY)).child(
                                    if filter_focused {
                                        format!("{}|", self.rule_filter)
                                    } else {
                                        self.rule_filter.clone()
                                    },
                                )
                            }),
                    )
                    .child(
                        div()
                            .px(px(10.))
                            .h(px(28.))
                            .rounded_full()
                            .bg(c(theme::ACCENT_SOFT))
                            .flex()
                            .items_center()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(theme::ACCENT))
                            .child(if active_count == 1 {
                                "1 active".to_string()
                            } else {
                                format!("{active_count} active")
                            }),
                    )
                    .child(
                        div()
                            .id("rule-selected-only")
                            .px(px(11.))
                            .h(px(32.))
                            .rounded(px(9.))
                            .flex()
                            .items_center()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .cursor_pointer()
                            .when(self.active_only_filter, |d| {
                                d.bg(c(theme::ACCENT_SOFT))
                                    .border_1()
                                    .border_color(c(theme::ACCENT_DARK))
                                    .text_color(c(theme::ACCENT))
                            })
                            .when(!self.active_only_filter, |d| {
                                d.bg(c(theme::SURFACE_ELEVATED))
                                    .border_1()
                                    .border_color(c(theme::BORDER))
                                    .text_color(c(theme::TEXT_PRIMARY))
                                    .hover(|s| s.bg(c(theme::HOVER)))
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_only_filter = !this.active_only_filter;
                                cx.notify();
                            }))
                            .child("Selected Only"),
                    )
                    .when(include_running, |d| {
                        d.child(
                            div()
                                .id("rule-refresh-running")
                                .px(px(11.))
                                .h(px(32.))
                                .rounded(px(9.))
                                .bg(c(theme::SURFACE_ELEVATED))
                                .border_1()
                                .border_color(c(theme::BORDER))
                                .flex()
                                .items_center()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(theme::TEXT_PRIMARY))
                                .cursor_pointer()
                                .hover(|s| s.bg(c(theme::HOVER)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.running_apps = Self::scan_running_apps();
                                    cx.notify();
                                }))
                                .child("↻ Refresh"),
                        )
                    }),
            )
            // Add custom entry bar
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("rule-add-input")
                            .flex_1()
                            .h(px(34.))
                            .px(px(12.))
                            .rounded(px(10.))
                            .bg(c(theme::SURFACE_ELEVATED))
                            .border_1()
                            .border_color(if add_focused {
                                c(theme::ACCENT)
                            } else {
                                c(theme::BORDER)
                            })
                            .flex()
                            .items_center()
                            .cursor_text()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.active_input = ActiveInput::RuleAdd;
                                this.focus_handle.focus(window, cx);
                                cx.notify();
                            }))
                            .child(if self.rule_add_input.is_empty() && !add_focused {
                                div()
                                    .text_xs()
                                    .text_color(c(theme::TEXT_MUTED))
                                    .child(add_placeholder)
                            } else {
                                div().text_xs().text_color(c(theme::TEXT_PRIMARY)).child(
                                    if add_focused {
                                        format!("{}|", self.rule_add_input)
                                    } else {
                                        self.rule_add_input.clone()
                                    },
                                )
                            }),
                    )
                    .child(
                        div()
                            .id("rule-add-btn")
                            .px(px(14.))
                            .h(px(34.))
                            .rounded(px(10.))
                            .bg(c(theme::ACCENT))
                            .flex()
                            .items_center()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(theme::PURE_BLACK))
                            .cursor_pointer()
                            .hover(|s| s.bg(c(theme::ACCENT_HOVER)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.commit_custom_rule_entry(cx);
                            }))
                            .child("+ Add & Enable"),
                    ),
            )
            .child(list_box)
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Page 4: System, Boot Startup & Clean Windows Install/Uninstall
    // -------------------------------------------------------------------------
    fn render_system_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let log_vals = [128u32, 256, 512, 1024, 2048];
        let mut best_log = 2usize;
        let mut best_diff = i64::MAX;
        for (i, &v) in log_vals.iter().enumerate() {
            let d = (i64::from(self.working.max_log_size_kb) - i64::from(v)).abs();
            if d < best_diff {
                best_diff = d;
                best_log = i;
            }
        }
        let log_opts: &[(&str, &str)] = &[
            ("128 KB", "Compact log cap (128 KB) before automatic rotation."),
            ("256 KB", "Small log cap (256 KB) before automatic rotation."),
            ("512 KB (Default)", "Recommended default (512 KB) — retains weeks of lightweight status logs."),
            ("1 MB", "Larger log history (1024 KB) before automatic rotation."),
            ("2 MB", "Extended troubleshooting history (2048 KB) before automatic rotation."),
        ];

        let install_loc = installer::install_dir().display().to_string();
        let install_subtitle = if self.is_installed_app {
            format!("Installed cleanly at {install_loc} (registered in Windows Settings -> Apps).")
        } else {
            format!("Running in portable mode. Click to install cleanly to {install_loc} with Start Menu & Windows Installed Apps uninstall support.")
        };

        let startup_card = render_section_card(
            "Windows Boot Startup & Clean Installation",
            vec![
                self.render_toggle_row(
                    "sys-startup",
                    "Start StillGuard with Windows",
                    "Launch StillGuard automatically in the system tray when Windows boots and signs in.",
                    "Uses Windows Task Scheduler (StillGuard_AutoStart, AtLogOn, interactive session) with zero admin rights and zero HKLM or HKCU\\Run registry clutter. Applied on Save Changes.",
                    self.startup_enabled,
                    |this, _| {
                        this.startup_enabled = !this.startup_enabled;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_action_row(
                    "sys-install",
                    if self.is_installed_app {
                        "Reinstall / Repair System Installation"
                    } else {
                        "Install as Native Windows App"
                    },
                    install_subtitle,
                    if self.is_installed_app {
                        "Repair Install"
                    } else {
                        "Install Cleanly"
                    },
                    "Installs StillGuard into %LOCALAPPDATA%\\Programs\\StillGuard (no admin needed), creates Start Menu shortcuts, enables boot logon startup, and registers a single isolated per-user Uninstall entry in Windows Settings -> Apps -> Installed Apps.",
                    true,
                    false,
                    |this, cx| {
                        match installer::install(false, false, true) {
                            Ok(_) => {
                                this.is_installed_app = true;
                                this.startup_enabled = true;
                                this.status_toast = Some("Installed cleanly to LocalAppData with Start Menu & Windows Installed Apps support.".to_string());
                            }
                            Err(err) => {
                                this.status_toast = Some(format!("Install failed: {err}"));
                            }
                        }
                        cx.notify();
                    },
                    cx,
                ),
                self.render_action_row(
                    "sys-uninstall",
                    "Cleanly Uninstall StillGuard",
                    "Stops StillGuard, removes startup task, restores taskbar auto-hide, and removes all installed files & its single HKCU Uninstall key.",
                    "Uninstall StillGuard",
                    "Performs a 100% clean uninstall without leaving orphaned files, tasks, or registry keys, and restores your original Windows taskbar auto-hide setting from backup_state.json.",
                    false,
                    true,
                    |this, cx| {
                        match installer::uninstall(false, false, false) {
                            Ok(_) => {
                                this.is_installed_app = false;
                                this.startup_enabled = false;
                                this.status_toast = Some("StillGuard uninstalled cleanly.".to_string());
                            }
                            Err(err) => {
                                this.status_toast = Some(format!("Uninstall error: {err}"));
                            }
                        }
                        cx.notify();
                    },
                    cx,
                ),
            ],
        );

        let tray_log_card = render_section_card(
            "Tray & Activity Logging",
            vec![
                self.render_toggle_row(
                    "sys-tray",
                    "Show System Tray Icon",
                    "Display StillGuard's monitor icon in the Windows notification area.",
                    "Shows StillGuard's dark-teal OLED monitor icon in your Windows system tray for one-click pause, taskbar toggle, startup toggle, and settings access.",
                    self.working.show_tray_icon,
                    |this, _| {
                        this.working.show_tray_icon = !this.working.show_tray_icon;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_toggle_row(
                    "sys-log",
                    "Enable Activity Logging",
                    "Record lightweight minimization and status events to oled_protect.log.",
                    "Writes timestamped entries whenever StillGuard minimizes idle windows, reloads settings, or pauses/resumes.",
                    self.working.log_enabled,
                    |this, _| {
                        this.working.log_enabled = !this.working.log_enabled;
                        this.mark_dirty();
                    },
                    cx,
                ),
                self.render_segmented_row(
                    "sys-log-size",
                    "Maximum Log File Size",
                    "Automatically rotates the log file once it reaches this size limit.",
                    "Keeps disk usage minimal by automatically archiving oled_protect.log to oled_protect.log.old once the size cap is reached. Default: 512 KB.",
                    log_opts,
                    Some(best_log),
                    |this, idx| {
                        let vals = [128u32, 256, 512, 1024, 2048];
                        this.working.max_log_size_kb = vals[idx];
                    },
                    cx,
                ),
                self.render_action_row(
                    "sys-open-log",
                    "Open Activity Log",
                    "View recent StillGuard minimization events and status logs in Notepad.",
                    "Open Log File",
                    "Opens oled_protect.log in Notepad so you can inspect recent auto-minimize timestamps and configuration reloads.",
                    false,
                    false,
                    |this, _| {
                        if !this.engine.log_path().exists() {
                            this.engine.log("INFO", "Activity log opened from Settings.");
                        }
                        platform::open_file_in_notepad(this.engine.log_path());
                    },
                    cx,
                ),
                self.render_action_row(
                    "sys-open-dir",
                    "Open StillGuard Folder",
                    format!("Open {} in File Explorer.", self.engine.app_dir().display()),
                    "Open Folder",
                    "Opens StillGuard's active folder in Windows File Explorer.",
                    false,
                    false,
                    |this, _| {
                        platform::open_folder_in_explorer(this.engine.app_dir());
                    },
                    cx,
                ),
            ],
        );

        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(startup_card)
            .child(tray_log_card)
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Page 5: Live Diagnostics
    // -------------------------------------------------------------------------
    fn render_diagnostics_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let timeout = f64::from(self.working.idle_timeout_seconds.max(10));
        let ratio = (self.live_idle_secs / timeout).clamp(0.0, 1.0) as f32;
        let state_text = if self.engine.is_manual_paused {
            "Paused manually"
        } else if self.live_report.is_exempt_active {
            "Exempt (Activity Detected)"
        } else {
            "Active (Monitoring)"
        };
        let state_col = if self.engine.is_manual_paused || self.live_report.is_exempt_active {
            c(theme::WARNING)
        } else {
            c(theme::SUCCESS)
        };
        let exempt_text = if self.live_report.reasons.is_empty() {
            "None — ready to protect when idle".to_string()
        } else {
            self.live_report.reasons.join(", ")
        };
        let fg_text = match &self.live_report.foreground {
            Some(fg) => format!(
                "{}{} — {}",
                fg.process_name,
                if fg.is_fullscreen { " [Fullscreen]" } else { "" },
                fg.title
            ),
            None => "Desktop / None".to_string(),
        };
        let would_min = !self.live_report.is_exempt_active
            && self.live_idle_secs >= timeout
            && !self.live_report.visible_windows.is_empty();

        let metric_row = |id: &'static str,
                          label: &'static str,
                          val: String,
                          val_col: gpui::Rgba,
                          explanation: &'static str,
                          cx: &mut Context<Self>|
         -> AnyElement {
            div()
                .id(id)
                .mx(px(6.))
                .my(px(2.))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(14.))
                .hover(|s| s.bg(c(theme::SURFACE_HOVER)))
                .tooltip(build_tooltip(label, explanation))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(label.to_uppercase(), explanation, cx);
                    }
                }))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(theme::TEXT_PRIMARY))
                        .child(label),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(val_col)
                        .truncate()
                        .child(val),
                )
                .into_any_element()
        };

        let progress_row = div()
            .id("diag-idle-bar")
            .mx(px(6.))
            .my(px(2.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .hover(|s| s.bg(c(theme::SURFACE_HOVER)))
            .tooltip(build_tooltip(
                "Idle Timer Progress",
                "Visualizes your current keyboard/mouse idle duration against your Idle Timeout. When full (and no exemptions are active), StillGuard minimizes open windows.",
            ))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(theme::TEXT_PRIMARY))
                            .child("Idle Timer Progress"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(theme::ACCENT))
                            .child(format!(
                                "{:.0}s / {}s ({:.1} min)",
                                self.live_idle_secs,
                                self.working.idle_timeout_seconds,
                                timeout / 60.0
                            )),
                    ),
            )
            .child(
                div()
                    .h(px(8.))
                    .w_full()
                    .rounded_full()
                    .bg(c(theme::SURFACE_ELEVATED))
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(relative(ratio))
                            .rounded_full()
                            .bg(c(theme::ACCENT)),
                    ),
            )
            .into_any_element();

        let os_phantom_detected =
            self.live_idle_secs >= 3.0 && self.live_os_idle_secs < 1.5;
        let signal_text = if !platform::is_raw_input_tracker_active() {
            format!("OS GetLastInputInfo ({:.0}s)", self.live_os_idle_secs)
        } else if os_phantom_detected {
            format!(
                "Raw Input active • filtering phantom OS resets (OS={:.1}s, {} ignored)",
                self.live_os_idle_secs, self.filtered_phantom_count
            )
        } else if self.filtered_phantom_count > 0 {
            format!(
                "Raw Input active • OS={:.0}s ({} micro-jitter/phantom events ignored)",
                self.live_os_idle_secs, self.filtered_phantom_count
            )
        } else {
            format!("Raw Input active • OS={:.0}s (clean)", self.live_os_idle_secs)
        };
        let signal_col = if os_phantom_detected {
            c(theme::ACCENT)
        } else {
            c(theme::TEXT_SECONDARY)
        };

        let monitor_card = render_section_card(
            "Real-Time OLED Protection Monitor (Auto-Updates Every 1s)",
            vec![
                metric_row(
                    "diag-state",
                    "Protection State",
                    state_text.to_string(),
                    state_col,
                    "Shows whether StillGuard is actively counting down, paused, or exempt due to active media, games, calls, or recording.",
                    cx,
                ),
                progress_row,
                metric_row(
                    "diag-signal",
                    "Idle Signal Filter",
                    signal_text,
                    signal_col,
                    "StillGuard uses Win32 Raw Input (WM_INPUT) to track real mouse moves (>= 4 px), clicks, and keystrokes while ignoring phantom 0-pixel HID packets, controller/hub spam, and optical micro-jitter that defeat Windows GetLastInputInfo().",
                    cx,
                ),
                metric_row(
                    "diag-exempt",
                    "Active Exemptions Right Now",
                    exempt_text,
                    if self.live_report.reasons.is_empty() {
                        c(theme::SUCCESS)
                    } else {
                        c(theme::WARNING)
                    },
                    "Lists any live audio streams, fullscreen D3D games, webcam/mic calls, or capture apps currently pausing OLED minimization.",
                    cx,
                ),
                metric_row(
                    "diag-startup",
                    "Start with Windows",
                    if self.startup_enabled {
                        "Enabled (At Logon)".to_string()
                    } else {
                        "Disabled".to_string()
                    },
                    if self.startup_enabled {
                        c(theme::SUCCESS)
                    } else {
                        c(theme::TEXT_SECONDARY)
                    },
                    "Reports whether the per-user Windows logon auto-start task (StillGuard_AutoStart) is registered.",
                    cx,
                ),
                metric_row(
                    "diag-taskbar",
                    "Windows Taskbar Auto-Hide",
                    if self.live_taskbar {
                        "Enabled (ON)".to_string()
                    } else {
                        "Disabled (OFF)".to_string()
                    },
                    if self.live_taskbar {
                        c(theme::SUCCESS)
                    } else {
                        c(theme::TEXT_SECONDARY)
                    },
                    "Live Windows taskbar auto-hide setting currently active on your desktop.",
                    cx,
                ),
                metric_row(
                    "diag-fg",
                    "Foreground Window",
                    fg_text,
                    c(theme::TEXT_SECONDARY),
                    "Currently focused application window and whether it covers the full monitor.",
                    cx,
                ),
                metric_row(
                    "diag-would",
                    "Would Minimize Right Now?",
                    if would_min {
                        "Yes (Ready to minimize)".to_string()
                    } else {
                        "No".to_string()
                    },
                    if would_min {
                        c(theme::ACCENT)
                    } else {
                        c(theme::TEXT_SECONDARY)
                    },
                    "Evaluates whether StillGuard would trigger minimization right now based on idle time, exemptions, and open windows.",
                    cx,
                ),
            ],
        );

        let mut win_lines = div().flex().flex_col().gap(px(4.)).px(px(14.)).py(px(10.));
        if self.live_report.visible_windows.is_empty() {
            win_lines = win_lines.child(
                div()
                    .text_xs()
                    .text_color(c(theme::TEXT_MUTED))
                    .child("Desktop is currently clear (no visible application windows)."),
            );
        } else {
            for w in self.live_report.visible_windows.iter().take(8) {
                win_lines = win_lines.child(
                    div()
                        .text_xs()
                        .text_color(c(theme::TEXT_SECONDARY))
                        .truncate()
                        .child(format!("• [{}]  {}", w.process_name, w.title)),
                );
            }
            if self.live_report.visible_windows.len() > 8 {
                win_lines = win_lines.child(
                    div()
                        .text_xs()
                        .text_color(c(theme::TEXT_MUTED))
                        .child(format!(
                            "  ... and {} more window(s)",
                            self.live_report.visible_windows.len() - 8
                        )),
                );
            }
        }

        let windows_card = render_section_card(
            &format!(
                "Detected Visible Application Windows ({})",
                self.live_report.visible_windows.len()
            ),
            vec![
                win_lines.into_any_element(),
                self.render_action_row(
                    "diag-refresh",
                    "Refresh Diagnostics Now",
                    "Re-scan active audio, visible windows, and exemptions immediately.",
                    "↻ Refresh Now",
                    "Forces an immediate refresh of the live diagnostics snapshot.",
                    false,
                    false,
                    |this, _| {
                        this.refresh_live_snapshot();
                    },
                    cx,
                ),
            ],
        );

        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(monitor_card)
            .child(windows_card)
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Global Search Results View
    // -------------------------------------------------------------------------
    fn render_search_results(&self, cx: &mut Context<Self>) -> AnyElement {
        let q = self.global_search.trim().to_lowercase();
        let matches: Vec<&SearchCatalogItem> = SEARCH_CATALOG
            .iter()
            .filter(|item| {
                item.title.to_lowercase().contains(&q)
                    || item.subtitle.to_lowercase().contains(&q)
                    || item.explanation.to_lowercase().contains(&q)
                    || item.page.title().to_lowercase().contains(&q)
            })
            .collect();

        let header = if matches.len() == 1 {
            "1 Matching Setting".to_string()
        } else {
            format!("{} Matching Settings", matches.len())
        };

        let mut rows: Vec<AnyElement> = Vec::new();
        if matches.is_empty() {
            rows.push(
                div()
                    .px(px(16.))
                    .py(px(18.))
                    .text_xs()
                    .text_color(c(theme::TEXT_MUTED))
                    .child("No matching settings found. Try 'idle', 'taskbar', 'startup', 'Discord', 'controller', or 'webcam'.")
                    .into_any_element(),
            );
        } else {
            for (idx, item) in matches.into_iter().enumerate() {
                let target_page = item.page;
                let title = item.title;
                let explanation = item.explanation;
                rows.push(
                    div()
                        .id(SharedString::from(format!("search-hit-{idx}")))
                        .mx(px(6.))
                        .my(px(2.))
                        .px(px(14.))
                        .py(px(11.))
                        .rounded(px(9.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .cursor_pointer()
                        .hover(|s| s.bg(c(theme::SURFACE_HOVER)))
                        .tooltip(build_tooltip(title, explanation))
                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                            if *hovered {
                                this.set_hover(title.to_uppercase(), explanation, cx);
                            }
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.global_search.clear();
                            this.active_input = ActiveInput::None;
                            this.active_page = target_page;
                            if target_page == PageId::Diagnostics {
                                this.refresh_live_snapshot();
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(c(theme::TEXT_PRIMARY))
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(c(theme::TEXT_SECONDARY))
                                        .child(item.subtitle),
                                ),
                        )
                        .child(
                            div()
                                .px(px(10.))
                                .py(px(4.))
                                .rounded_full()
                                .bg(c(theme::BLURPLE_SOFT))
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(theme::BLURPLE))
                                .flex_shrink_0()
                                .child(target_page.title()),
                        )
                        .into_any_element(),
                );
            }
        }

        render_section_card(&header, rows)
    }

    // -------------------------------------------------------------------------
    // Bottom Instant Hover Explainer Card + Discord Unsaved Changes Footer Bar
    // -------------------------------------------------------------------------
    fn render_bottom_bars(&self, cx: &mut Context<Self>) -> AnyElement {
        let footer_msg = if self.is_dirty {
            "Careful — you have unsaved changes!".to_string()
        } else if let Some(ref toast) = self.status_toast {
            toast.clone()
        } else {
            "All changes saved  •  Hot-reloads live".to_string()
        };

        div()
            .w_full()
            .px(px(24.))
            .pb(px(14.))
            .pt(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            // Instant Hover Explainer Card
            .child(
                div()
                    .w_full()
                    .bg(c(0x10141D))
                    .border_1()
                    .border_color(c(theme::BORDER))
                    .rounded(px(11.))
                    .px(px(14.))
                    .py(px(9.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(
                                div()
                                    .w(px(6.))
                                    .h(px(6.))
                                    .rounded_full()
                                    .bg(c(theme::ACCENT))
                                    .flex_shrink_0(),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(theme::ACCENT))
                                    .truncate()
                                    .child(self.hover_title.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::TEXT_SECONDARY))
                            .truncate()
                            .child(self.hover_body.clone()),
                    ),
            )
            // Discord-style Floating Unsaved Changes / Save Action Bar
            .child(
                div()
                    .w_full()
                    .h(px(52.))
                    .bg(c(theme::SURFACE))
                    .border_1()
                    .border_color(if self.is_dirty {
                        c(theme::WARNING)
                    } else {
                        c(theme::BORDER)
                    })
                    .rounded(px(12.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .id("footer-reset")
                                    .px(px(12.))
                                    .h(px(32.))
                                    .rounded(px(9.))
                                    .bg(c(theme::SURFACE_ELEVATED))
                                    .border_1()
                                    .border_color(c(theme::BORDER))
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(theme::TEXT_SECONDARY))
                                    .cursor_pointer()
                                    .flex_shrink_0()
                                    .hover(|s| {
                                        s.bg(c(theme::DANGER_SOFT))
                                            .border_color(c(theme::DANGER))
                                            .text_color(c(0xFECACA))
                                    })
                                    .tooltip(build_tooltip(
                                        "Reset to Recommended Defaults",
                                        "Restores all timers, smart exemptions, and app lists to OLED-safe defaults. Click Save Changes to apply.",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.reset_defaults(cx);
                                    }))
                                    .child("↺ Reset Defaults"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if self.is_dirty {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if self.is_dirty {
                                        c(theme::WARNING)
                                    } else {
                                        c(theme::TEXT_MUTED)
                                    })
                                    .truncate()
                                    .child(footer_msg),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .id("footer-cancel")
                                    .px(px(14.))
                                    .h(px(32.))
                                    .rounded(px(9.))
                                    .bg(c(theme::SURFACE_ELEVATED))
                                    .border_1()
                                    .border_color(c(theme::BORDER))
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c(theme::TEXT_PRIMARY))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(c(theme::HOVER)))
                                    .tooltip(build_tooltip(
                                        "Discard / Close (Esc)",
                                        "Discards unsaved edits, or closes Settings if there are no unsaved changes.",
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if this.is_dirty {
                                            this.discard_changes(cx);
                                        } else {
                                            window.remove_window();
                                        }
                                    }))
                                    .child(if self.is_dirty { "Discard" } else { "Close" }),
                            )
                            .child(
                                div()
                                    .id("footer-save")
                                    .px(px(16.))
                                    .h(px(32.))
                                    .rounded(px(9.))
                                    .bg(c(theme::ACCENT))
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(theme::PURE_BLACK))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(c(theme::ACCENT_HOVER)))
                                    .tooltip(build_tooltip(
                                        "Save & Apply Changes (Ctrl+S)",
                                        "Saves config.json, applies Windows taskbar auto-hide & boot startup, and hot-reloads the running StillGuard tray daemon.",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_and_apply(cx);
                                    }))
                                    .child("✓ Save Changes"),
                            ),
                    ),
            )
            .into_any_element()
    }
}

impl Render for StillGuardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body_content = if !self.global_search.trim().is_empty() {
            self.render_search_results(cx)
        } else {
            match self.active_page {
                PageId::Protection => self.render_protection_page(cx),
                PageId::Exemptions => self.render_exemptions_page(cx),
                PageId::AppRules => self.render_rules_page(true, cx),
                PageId::MediaBrowsers => self.render_rules_page(false, cx),
                PageId::SystemStartup => self.render_system_page(cx),
                PageId::Diagnostics => self.render_diagnostics_page(cx),
            }
        };

        div()
            .id("stillguard-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .size_full()
            .bg(c(theme::PURE_BLACK))
            .text_color(c(theme::TEXT_PRIMARY))
            .flex()
            .flex_col()
            .child(render_custom_titlebar(window))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .px(px(10.))
                    .pb(px(10.))
                    .flex()
                    .gap(px(10.))
                    .child(self.render_sidebar(cx))
                    // Floating rounded right main stage
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .bg(c(theme::STAGE_BG))
                            .border_1()
                            .border_color(c(theme::BORDER))
                            .rounded(px(14.))
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(self.render_hero_header(cx))
                            .child(
                                div()
                                    .id("main-content-scroll")
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .overflow_y_scroll()
                                    .px(px(24.))
                                    .py(px(16.))
                                    .child(body_content),
                            )
                            .child(self.render_bottom_bars(cx)),
                    ),
            )
    }
}
