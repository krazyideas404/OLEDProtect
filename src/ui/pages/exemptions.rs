// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 2: Smart Exemptions — Video & Audible Playback (3 toggles + 4-pill Audio Sensitivity),
// Gaming / Controllers / Calls / Recording (6 toggles), and collapsible Advanced Windows Signals.

use crate::ui::components::glass_card::{glass_card, glass_section};
use crate::ui::components::segmented::render_segmented_bar;
use crate::ui::components::tooltip::{build_tooltip, info_badge};
use crate::ui::shell::StillGuardShell;
use crate::ui::theme::ThemePalette;
use crate::ui::tokens;
use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px};

const AUDIO_THRESHOLDS: [f64; 4] = [0.0005, 0.001, 0.005, 0.02];
const AUDIO_LABELS: [&str; 4] = ["High (0.0005)", "Default (0.001)", "Medium (0.005)", "Low (0.02)"];

pub fn render_exemptions_page(
    shell: &StillGuardShell,
    palette: &ThemePalette,
    cx: &mut Context<StillGuardShell>,
) -> AnyElement {
    let p = *palette;

    // ── 1. Video & Audible Playback ─────────────────────────────────────────
    let mut best_idx = 1usize;
    let mut best_diff = f64::MAX;
    for (i, &val) in AUDIO_THRESHOLDS.iter().enumerate() {
        let diff = (shell.config.audio_peak_threshold - val).abs();
        if diff < best_diff {
            best_diff = diff;
            best_idx = i;
        }
    }

    let sens_options: &[(&str, &str)] = &[
        (
            "High (0.0005)",
            "Most sensitive — detects very quiet movie dialogue, though faint background hiss on some streams may keep windows open.",
        ),
        (
            "Default (0.001)",
            "Recommended default — reliably detects active video playback while ignoring paused or silent players.",
        ),
        (
            "Medium (0.005)",
            "Moderate threshold — ignores soft ambient noise and requires clearly audible playback.",
        ),
        (
            "Low (0.02)",
            "Strict threshold — only louder audio playback pauses OLED auto-minimization.",
        ),
    ];

    let sens_title = "Audio Detection Sensitivity";
    let sens_sub = "Minimum WASAPI audio peak level required to treat a visible window as actively playing video.";
    let sens_tip = "Controls the Windows Core Audio (WASAPI) peak meter threshold. Default (0.001) catches quiet movie dialogue while ignoring silent streams.";

    let sens_row = div()
        .id("ex-audio-sensitivity-row")
        .mx(px(6.0))
        .my(px(2.0))
        .px(px(12.0))
        .py(px(11.0))
        .rounded(tokens::RADIUS_CONTROL)
        .flex()
        .flex_col()
        .gap(px(9.0))
        .hover(move |s| s.bg(p.bg_row_hover))
        .tooltip(build_tooltip(sens_title, sens_tip, p))
        .on_hover(cx.listener(move |this, hovered, _, cx| {
            if *hovered {
                this.set_hover(sens_title.to_uppercase(), sens_tip, cx);
            }
        }))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .child(sens_title),
                        )
                        .child(info_badge(p)),
                )
                .child(div().text_xs().text_color(p.text_secondary).child(sens_sub)),
        )
        .child(render_segmented_bar(
            "seg-audio-sensitivity",
            sens_options,
            Some(best_idx),
            palette,
            StillGuardShell::on_component_hover,
            |idx, _win, cx| {
                let threshold = AUDIO_THRESHOLDS[idx];
                let lbl = AUDIO_LABELS[idx];
                StillGuardShell::with_shell(cx, |this, cx| {
                    this.commit_config_change(
                        format!("Audio Sensitivity -> {lbl}"),
                        move |cfg| cfg.audio_peak_threshold = threshold,
                        None,
                        cx,
                    );
                });
            },
        ))
        .into_any_element();

    let media_card = glass_section(
        "Video & Audible Playback",
        palette,
        vec![
            shell.render_toggle_row(
                "ex-audio",
                "Keep Open for Videos with Sound",
                "Pause auto-minimize while a visible video player or browser plays audible audio.",
                "Uses Windows Core Audio (WASAPI) across all active output devices to detect real audio output. Muted or paused videos still minimize, and music apps or Discord never block.",
                shell.config.check_audio_playback,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_audio_playback;
                    this.commit_config_change(
                        if next {
                            "Video Audio Exemption ON"
                        } else {
                            "Video Audio Exemption OFF"
                        },
                        move |cfg| cfg.check_audio_playback = next,
                        None,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-visible-audio",
                "Require Visible Window for Audio",
                "Ignore audio coming from hidden or already-minimized background apps.",
                "When ON (recommended), an app producing sound only pauses OLED protection if it currently has a visible, non-minimized window on screen.",
                shell.config.require_visible_window_for_audio,
                palette,
                |this, _win, cx| {
                    let next = !this.config.require_visible_window_for_audio;
                    this.commit_config_change(
                        if next {
                            "Require Visible Audio Window ON"
                        } else {
                            "Require Visible Audio Window OFF"
                        },
                        move |cfg| cfg.require_visible_window_for_audio = next,
                        None,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-silent-video",
                "Keep Muted Fullscreen Video Players Open",
                "Prevent dedicated video players (VLC, mpv, Plex, Stremio) from minimizing when fullscreen even if silent.",
                "When ON, apps in your Video Players list stay open while fullscreen even if paused or muted. Leave OFF (default) so paused movies still protect your OLED panel.",
                shell.config.exempt_fullscreen_video_players_when_silent,
                palette,
                |this, _win, cx| {
                    let next = !this.config.exempt_fullscreen_video_players_when_silent;
                    this.commit_config_change(
                        if next {
                            "Silent Fullscreen Video Exemption ON"
                        } else {
                            "Silent Fullscreen Video Exemption OFF"
                        },
                        move |cfg| cfg.exempt_fullscreen_video_players_when_silent = next,
                        None,
                        cx,
                    );
                },
                cx,
            ),
            sens_row,
        ],
    );

    // ── 2. Gaming, Controllers, Calls & Recording (6 toggles) ───────────────
    let activity_card = glass_section(
        "Gaming, Controllers, Calls & Recording",
        palette,
        vec![
            shell.render_toggle_row(
                "ex-d3d",
                "Fullscreen Direct3D Games",
                "Keep exclusive fullscreen Direct3D games open automatically.",
                "Queries Windows' SHQueryUserNotificationState API for exclusive fullscreen Direct3D games so StillGuard never minimizes your game during cutscenes or lobbies.",
                shell.config.check_d3d_fullscreen,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_d3d_fullscreen;
                    this.commit_config_change(
                        if next {
                            "Fullscreen Direct3D Exemption ON"
                        } else {
                            "Fullscreen Direct3D Exemption OFF"
                        },
                        move |cfg| cfg.check_d3d_fullscreen = next,
                        None,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-xinput",
                "Xbox & XInput Controllers",
                "Detect button presses, triggers, and thumbstick movement on XInput gamepads.",
                "Monitors up to 4 connected Xbox or Steam Input controllers via XInput with deadzone filtering so minor desk stick drift never defeats OLED protection.",
                shell.config.check_gamepad_input,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_gamepad_input;
                    this.commit_config_change(
                        if next {
                            "XInput Controller Detection ON"
                        } else {
                            "XInput Controller Detection OFF"
                        },
                        move |cfg| cfg.check_gamepad_input = next,
                        None,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-dinput",
                "PlayStation, Switch & USB Controllers",
                "Detect DualSense, DualShock 4, Switch Pro, steering wheels, and flight sticks.",
                "Uses Windows multimedia joystick APIs (winmm.dll) with analog deadzone filtering so desk drift never blocks protection.",
                shell.config.check_direct_input_controllers,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_direct_input_controllers;
                    this.commit_config_change(
                        if next {
                            "DirectInput Controller Detection ON"
                        } else {
                            "DirectInput Controller Detection OFF"
                        },
                        move |cfg| cfg.check_direct_input_controllers = next,
                        None,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-webcam",
                "Active Webcam Protection",
                "Pause auto-minimize while a video call or camera app uses your webcam.",
                "Reads Windows' CapabilityAccessManager ConsentStore to detect live webcam usage (Zoom, Teams, Google Meet). Apps in Never Block (like Discord) are ignored.",
                shell.config.check_webcam_active,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_webcam_active;
                    this.commit_config_change(
                        if next {
                            "Active Webcam Exemption ON"
                        } else {
                            "Active Webcam Exemption OFF"
                        },
                        move |cfg| cfg.check_webcam_active = next,
                        None,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-mic",
                "Active Microphone Protection",
                "Pause auto-minimize while a call app actively uses your microphone.",
                "Detects live microphone usage while ignoring always-on mic utilities (NVIDIA Broadcast, Krisp, Voicemeeter, Sonar, WaveLink) and Never Block apps.",
                shell.config.check_microphone_active,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_microphone_active;
                    this.commit_config_change(
                        if next {
                            "Active Microphone Exemption ON"
                        } else {
                            "Active Microphone Exemption OFF"
                        },
                        move |cfg| cfg.check_microphone_active = next,
                        None,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-rec",
                "Screen Recording & Screen Sharing",
                "Pause while capture studios run or a screen-sharing banner is visible.",
                "Checks your Recording Apps list (OBS Studio, Streamlabs, XSplit, Loom) and visible screen-sharing indicator banners so active recordings stay undisturbed.",
                shell.config.check_screen_recording_and_sharing,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_screen_recording_and_sharing;
                    this.commit_config_change(
                        if next {
                            "Screen Recording & Sharing Exemption ON"
                        } else {
                            "Screen Recording & Sharing Exemption OFF"
                        },
                        move |cfg| cfg.check_screen_recording_and_sharing = next,
                        None,
                        cx,
                    );
                },
                cx,
            ),
        ],
    );

    // ── 3. Collapsible WinUI 3 Advanced Windows Signals Expander ────────────
    let adv_count = usize::from(shell.config.check_presentation_mode)
        + usize::from(shell.config.check_display_required);
    let adv_header = shell.render_expander_header(
        "expander-adv-signals",
        "Advanced Windows Signals",
        format!("{adv_count} of 2 enabled"),
        "Optional Windows notification and power-request signals (off by default to prevent noisy background apps from defeating OLED protection).",
        shell.expand_adv_signals,
        palette,
        |this, cx| {
            this.expand_adv_signals = !this.expand_adv_signals;
            cx.notify();
        },
        cx,
    );

    let mut adv_children: Vec<AnyElement> = vec![adv_header];
    if shell.expand_adv_signals {
        adv_children.push(
            div()
                .mx(px(16.0))
                .h(px(1.0))
                .bg(p.border_subtle)
                .into_any_element(),
        );
        adv_children.push(shell.render_toggle_row(
            "ex-pres",
            "Respect Windows Presentation Mode",
            "Pause auto-minimize while Windows Presentation Mode (QUNS_PRESENTATION_MODE) is active.",
            "Optional: defers minimization when Windows reports Presentation Mode. Off by default.",
            shell.config.check_presentation_mode,
            palette,
            |this, _win, cx| {
                let next = !this.config.check_presentation_mode;
                this.commit_config_change(
                    if next {
                        "Presentation Mode Exemption ON"
                    } else {
                        "Presentation Mode Exemption OFF"
                    },
                    move |cfg| cfg.check_presentation_mode = next,
                    None,
                    cx,
                );
            },
            cx,
        ));
        adv_children.push(
            div()
                .mx(px(16.0))
                .h(px(1.0))
                .bg(p.border_subtle)
                .into_any_element(),
        );
        adv_children.push(shell.render_toggle_row(
            "ex-dispreq",
            "Respect 'Keep Display Awake' Requests",
            "Honor apps holding Windows' ES_DISPLAY_REQUIRED power execution flag.",
            "Optional (OFF by default): some browsers and game launchers hold ES_DISPLAY_REQUIRED permanently even when idle, so leave OFF unless specifically needed.",
            shell.config.check_display_required,
            palette,
            |this, _win, cx| {
                let next = !this.config.check_display_required;
                this.commit_config_change(
                    if next {
                        "ES_DISPLAY_REQUIRED Exemption ON"
                    } else {
                        "ES_DISPLAY_REQUIRED Exemption OFF"
                    },
                    move |cfg| cfg.check_display_required = next,
                    None,
                    cx,
                );
            },
            cx,
        ));
    }

    let adv_expander = glass_card(palette, adv_children);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(media_card)
        .child(activity_card)
        .child(adv_expander)
        .into_any_element()
}
