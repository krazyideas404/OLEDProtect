// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 2: Exemptions — Plain-English switches for Gaming & controllers, Visible video & audio,
// Voice & video calls, Screen recording & sharing, plus collapsed Advanced signals drawer.

use crate::components::glass_card::{glass_card, glass_section};
use crate::components::segmented::render_segmented_bar;
use crate::components::tooltip::{build_tooltip, info_badge};
use crate::shell::OLEDProtectShell;
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px};

const AUDIO_THRESHOLDS: [f64; 4] = [0.0005, 0.001, 0.005, 0.02];
const AUDIO_LABELS: [&str; 4] = ["High", "Default", "Medium", "Low"];

pub fn render_exemptions_page(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;

    // ── 1. Gaming & controllers ─────────────────────────────────────────────
    let gaming_card = glass_section(
        "Gaming & controllers",
        palette,
        vec![
            shell.render_toggle_row(
                "ex-d3d",
                "Fullscreen Direct3D games",
                "Pause while an exclusive fullscreen game is running.",
                "Queries Windows' SHQueryUserNotificationState API for exclusive fullscreen Direct3D games (checkD3DFullscreen) so cutscenes and lobbies never minimize.",
                shell.config.check_d3d_fullscreen,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_d3d_fullscreen;
                    this.commit_config_change(
                        if next {
                            "Fullscreen Direct3D games ON"
                        } else {
                            "Fullscreen Direct3D games OFF"
                        },
                        move |cfg| cfg.check_d3d_fullscreen = next,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-xinput",
                "Xbox & XInput controllers",
                "Pause while using an Xbox or Steam Input gamepad.",
                "Monitors up to 4 connected XInput controllers (checkGamepadInput) with analog deadzone filtering so minor desk stick drift never defeats OLED protection.",
                shell.config.check_gamepad_input,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_gamepad_input;
                    this.commit_config_change(
                        if next {
                            "Xbox & XInput controllers ON"
                        } else {
                            "Xbox & XInput controllers OFF"
                        },
                        move |cfg| cfg.check_gamepad_input = next,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-dinput",
                "PlayStation & USB controllers",
                "Pause while using DualSense, Switch Pro, wheels, or flight sticks.",
                "Uses Windows multimedia joystick APIs (winmm.dll joyGetPosEx, checkDirectInputControllers) with analog deadzone filtering to ignore resting stick drift.",
                shell.config.check_direct_input_controllers,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_direct_input_controllers;
                    this.commit_config_change(
                        if next {
                            "PlayStation & USB controllers ON"
                        } else {
                            "PlayStation & USB controllers OFF"
                        },
                        move |cfg| cfg.check_direct_input_controllers = next,
                        cx,
                    );
                },
                cx,
            ),
        ],
    );

    // ── 2. Visible video & audio ────────────────────────────────────────────
    let media_card = glass_section(
        "Visible video & audio",
        palette,
        vec![
            shell.render_toggle_row(
                "ex-audio",
                "Videos with sound",
                "Pause while a visible video player or browser plays audio.",
                "Reads Windows Core Audio (WASAPI) peak meters across all active render devices (checkAudioPlayback). Paused or muted videos still minimize; music apps and Discord never block.",
                shell.config.check_audio_playback,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_audio_playback;
                    this.commit_config_change(
                        if next {
                            "Videos with sound ON"
                        } else {
                            "Videos with sound OFF"
                        },
                        move |cfg| cfg.check_audio_playback = next,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-visible-audio",
                "Visible window required",
                "Ignore sound from minimized or hidden background apps.",
                "When ON (recommended, requireVisibleWindowForAudio), an app producing sound only pauses OLED protection if it currently has a visible, non-minimized window on screen.",
                shell.config.require_visible_window_for_audio,
                palette,
                |this, _win, cx| {
                    let next = !this.config.require_visible_window_for_audio;
                    this.commit_config_change(
                        if next {
                            "Visible window required ON"
                        } else {
                            "Visible window required OFF"
                        },
                        move |cfg| cfg.require_visible_window_for_audio = next,
                        cx,
                    );
                },
                cx,
            ),
        ],
    );

    // ── 3. Voice & video calls + Screen recording & sharing ─────────────────
    let calls_recording_card = glass_section(
        "Calls, recording & sharing",
        palette,
        vec![
            shell.render_toggle_row(
                "ex-webcam",
                "Active webcam",
                "Pause while a video call or camera app uses your webcam.",
                "Reads Windows' CapabilityAccessManager ConsentStore (checkWebcamActive) for active webcam calls like Zoom, Teams, or Meet. Apps in Never Block (such as Discord) are ignored.",
                shell.config.check_webcam_active,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_webcam_active;
                    this.commit_config_change(
                        if next {
                            "Active webcam ON"
                        } else {
                            "Active webcam OFF"
                        },
                        move |cfg| cfg.check_webcam_active = next,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-mic",
                "Active microphone",
                "Pause while a voice or video call uses your microphone.",
                "Detects active microphone usage via ConsentStore (checkMicrophoneActive) while ignoring always-on audio routers in Ignore Mic Apps and apps in Never Block.",
                shell.config.check_microphone_active,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_microphone_active;
                    this.commit_config_change(
                        if next {
                            "Active microphone ON"
                        } else {
                            "Active microphone OFF"
                        },
                        move |cfg| cfg.check_microphone_active = next,
                        cx,
                    );
                },
                cx,
            ),
            shell.render_toggle_row(
                "ex-rec",
                "Screen recording & sharing",
                "Pause while OBS or a screen-sharing banner is active.",
                "Checks your Recording Apps list (OBS Studio, Streamlabs, XSplit, Loom) and Screen Share Titles (checkScreenRecordingAndSharing) so live recordings stay uninterrupted.",
                shell.config.check_screen_recording_and_sharing,
                palette,
                |this, _win, cx| {
                    let next = !this.config.check_screen_recording_and_sharing;
                    this.commit_config_change(
                        if next {
                            "Screen recording & sharing ON"
                        } else {
                            "Screen recording & sharing OFF"
                        },
                        move |cfg| cfg.check_screen_recording_and_sharing = next,
                        cx,
                    );
                },
                cx,
            ),
        ],
    );

    // ── 4. Collapsed Advanced Signals Drawer ────────────────────────────────
    let mut best_idx = 1usize;
    let mut best_diff = f64::MAX;
    for (i, &val) in AUDIO_THRESHOLDS.iter().enumerate() {
        let diff = (shell.config.audio_peak_threshold - val).abs();
        if diff < best_diff {
            best_diff = diff;
            best_idx = i;
        }
    }

    let adv_enabled = usize::from(shell.config.check_presentation_mode)
        + usize::from(shell.config.check_display_required)
        + usize::from(shell.config.exempt_fullscreen_video_players_when_silent);
    let adv_summary = format!("{adv_enabled} optional · {} audio", AUDIO_LABELS[best_idx]);

    let adv_header = shell.render_expander_header(
        "expander-adv-signals",
        "Advanced signals",
        adv_summary,
        "Optional Windows presentation, power keep-awake, silent fullscreen video, and WASAPI peak sensitivity settings.",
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
        let divider = || {
            div()
                .mx(px(16.0))
                .h(px(1.0))
                .bg(p.border_subtle)
                .into_any_element()
        };

        adv_children.push(divider());
        adv_children.push(shell.render_toggle_row(
            "ex-pres",
            "Presentation mode",
            "Pause while Windows Presentation Mode is active.",
            "Optional (OFF by default): defers minimization when Windows reports QUNS_PRESENTATION_MODE (checkPresentationMode).",
            shell.config.check_presentation_mode,
            palette,
            |this, _win, cx| {
                let next = !this.config.check_presentation_mode;
                this.commit_config_change(
                    if next {
                        "Presentation mode ON"
                    } else {
                        "Presentation mode OFF"
                    },
                    move |cfg| cfg.check_presentation_mode = next,
                    cx,
                );
            },
            cx,
        ));

        adv_children.push(divider());
        adv_children.push(shell.render_toggle_row(
            "ex-dispreq",
            "Keep-awake requests",
            "Honor apps requesting the display to stay awake.",
            "Optional (OFF by default, checkDisplayRequired): some browsers and game launchers hold Windows' ES_DISPLAY_REQUIRED flag indefinitely even when idle.",
            shell.config.check_display_required,
            palette,
            |this, _win, cx| {
                let next = !this.config.check_display_required;
                this.commit_config_change(
                    if next {
                        "Keep-awake requests ON"
                    } else {
                        "Keep-awake requests OFF"
                    },
                    move |cfg| cfg.check_display_required = next,
                    cx,
                );
            },
            cx,
        ));

        adv_children.push(divider());
        adv_children.push(shell.render_toggle_row(
            "ex-silent-video",
            "Silent fullscreen video",
            "Keep fullscreen video players open even when muted.",
            "Optional (OFF by default, exemptFullscreenVideoPlayersWhenSilent): keeps apps in your Video Players list open while fullscreen even when paused or muted.",
            shell.config.exempt_fullscreen_video_players_when_silent,
            palette,
            |this, _win, cx| {
                let next = !this.config.exempt_fullscreen_video_players_when_silent;
                this.commit_config_change(
                    if next {
                        "Silent fullscreen video ON"
                    } else {
                        "Silent fullscreen video OFF"
                    },
                    move |cfg| cfg.exempt_fullscreen_video_players_when_silent = next,
                    cx,
                );
            },
            cx,
        ));

        adv_children.push(divider());

        let sens_options: &[(&str, &str)] = &[
            (
                "High (0.0005)",
                "Most sensitive (audioPeakThreshold = 0.0005) — catches quiet dialogue, though faint stream hiss may keep windows open.",
            ),
            (
                "Default (0.001)",
                "Recommended default (audioPeakThreshold = 0.001) — reliably detects video playback while ignoring paused or silent players.",
            ),
            (
                "Medium (0.005)",
                "Moderate threshold (audioPeakThreshold = 0.005) — requires clearly audible playback.",
            ),
            (
                "Low (0.02)",
                "Strict threshold (audioPeakThreshold = 0.02) — only louder playback pauses OLED auto-minimization.",
            ),
        ];

        let sens_title = "Audio sensitivity";
        let sens_sub = "Minimum volume level needed to count as active video.";
        let sens_tip = "Controls the Windows Core Audio (WASAPI) peak meter threshold (audioPeakThreshold). Default (0.001) catches quiet movie dialogue while ignoring silent streams.";

        adv_children.push(
            div()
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
                    OLEDProtectShell::on_component_hover,
                    |idx, _win, cx| {
                        let threshold = AUDIO_THRESHOLDS[idx];
                        let lbl = AUDIO_LABELS[idx];
                        OLEDProtectShell::with_shell(cx, |this, cx| {
                            this.commit_config_change(
                                format!("Audio sensitivity -> {lbl}"),
                                move |cfg| cfg.audio_peak_threshold = threshold,
                                cx,
                            );
                        });
                    },
                ))
                .into_any_element(),
        );
    }

    let adv_drawer = glass_card(palette, adv_children);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .font_family(tokens::FONT_DISPLAY)
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_primary)
                .child("Exemptions"),
        )
        .child(gaming_card)
        .child(media_card)
        .child(calls_recording_card)
        .child(adv_drawer)
        .into_any_element()
}
