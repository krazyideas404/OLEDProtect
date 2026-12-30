// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 1: Protection — Minimal OLED Guard Hero, unified Idle Timer card with 2m/5m/10m presets,
// Auto-Hide Taskbar toggle, and collapsed Timing drawer (all explanations strictly on 10s hover).

use crate::components::glass_card::{glass_section, page_header};
use crate::components::segmented::render_preset_pills;
use crate::components::slider::render_glass_slider;
use crate::components::toggle::render_toggle_switch;
use crate::components::tooltip::{build_tooltip, build_tooltip_owned};
use crate::icons::{self, IconKind};
use crate::shell::{OLEDProtectShell, format_mm_ss, render_live_dot};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{
    AnyElement, Context, FontWeight, Hsla, div, linear_color_stop, linear_gradient, prelude::*, px,
    relative,
};

const IDLE_PRESET_MINS: [u32; 3] = [2, 5, 10];

pub fn render_protection_page(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;

    // ── 1. Minimal Live Guarding Hero Card ──────────────────────────────────
    let gp = shell.guard_progress();
    let is_paused = shell.local_paused;
    let is_exempt = !is_paused && shell.telemetry.report.exempt;
    let is_protected = !is_paused && !is_exempt && shell.is_idle_protected();
    let is_standby = !is_paused && !is_exempt && !is_protected && gp.in_buffer;
    let is_actively_guarding = !is_paused && !is_exempt && !is_protected && !is_standby;
    let progress_ratio = if is_paused || is_standby {
        0.0
    } else if is_protected {
        1.0
    } else {
        gp.ratio
    };

    let (state_label, dot_col, readout) = if is_paused {
        (
            "Paused".to_string(),
            p.text_secondary,
            shell.pause_remaining_label(),
        )
    } else if is_exempt {
        let reason = shell
            .telemetry
            .report
            .reasons
            .first()
            .cloned()
            .unwrap_or_else(|| "Active session".to_string());
        (
            format!("Exempt · {reason}"),
            p.warning,
            format!(
                "{} / {}",
                format_mm_ss(gp.elapsed_secs),
                format_mm_ss(gp.target_secs)
            ),
        )
    } else if is_protected {
        (
            "Protected".to_string(),
            p.live_accent,
            "Desktop clear".to_string(),
        )
    } else if is_standby {
        (
            "Standby".to_string(),
            p.text_secondary,
            format!("{}m buffer", gp.buffer_mins),
        )
    } else {
        (
            "Guarding".to_string(),
            p.live_accent,
            format!(
                "{} / {}",
                format_mm_ss(gp.elapsed_secs),
                format_mm_ss(gp.target_secs)
            ),
        )
    };
    let pulse_phase = shell.live_pulse_phase();

    let hero_tip_title = "OLED Protection";
    let hero_tip_body = "Stays completely asleep during your activity buffer after mouse or keyboard input (zero audio or background polling). Starts the guarding countdown automatically once the buffer finishes.";
    let pause_title = if is_paused {
        "Resume protection"
    } else {
        "Pause for 1 hour"
    };
    let pause_body = if is_paused {
        "Resume automatic OLED idle window minimization immediately."
    } else {
        "Temporarily pause idle window minimization for 1 hour."
    };
    let sweep_title = "Minimize now";
    let sweep_body = "Immediately minimize eligible open windows (respecting your Never minimize rules) and clear flashing taskbar alerts.";

    let hero_card = div()
        .id("protection-hero-card")
        .w_full()
        .rounded(tokens::RADIUS_CARD)
        .bg(p.bg_surface)
        .border_1()
        .border_color(p.border_whisper)
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .tooltip(build_tooltip(hero_tip_title, hero_tip_body, p))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .min_w_0()
                        .child(render_live_dot(
                            dot_col,
                            8.0,
                            is_actively_guarding,
                            pulse_phase,
                        ))
                        .child(
                            div()
                                .font_family(tokens::FONT_DISPLAY)
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if is_exempt { p.warning } else { p.text_primary })
                                .truncate()
                                .child(state_label),
                        )
                        .child(
                            div()
                                .font_family(tokens::FONT_MONO)
                                .text_xs()
                                .text_color(p.text_secondary)
                                .whitespace_nowrap()
                                .child(readout),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_shrink_0()
                        .child(
                            div()
                                .id("hero-pause-cta")
                                .h(px(30.0))
                                .px(px(12.0))
                                .rounded(tokens::RADIUS_CONTROL)
                                .bg(if is_paused {
                                    p.warning_soft
                                } else {
                                    p.bg_control
                                })
                                .border_1()
                                .border_color(if is_paused {
                                    p.warning_border
                                } else {
                                    p.border_subtle
                                })
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_paused { p.warning } else { p.text_primary })
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .hover(move |s| {
                                    s.bg(p.bg_control_hover).border_color(p.border_strong)
                                })
                                .tooltip(build_tooltip(pause_title, pause_body, p))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_pause(cx);
                                }))
                                .child(icons::pause_or_play_icon(
                                    is_paused,
                                    if is_paused { p.warning } else { p.text_primary },
                                ))
                                .child(if is_paused { "Resume" } else { "Pause 1h" }),
                        )
                        .child(
                            div()
                                .id("hero-sweep-cta")
                                .h(px(30.0))
                                .px(px(12.0))
                                .rounded(tokens::RADIUS_CONTROL)
                                .bg(p.cta_primary_bg)
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.cta_primary_text)
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.cta_primary_hover))
                                .tooltip(build_tooltip(sweep_title, sweep_body, p))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.trigger_sweep(cx);
                                }))
                                .child(icons::sweep_icon(p.cta_primary_text))
                                .child("Minimize now"),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .h(tokens::HAIRLINE_PROGRESS_H)
                .rounded_full()
                .bg(p.slider_track)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(progress_ratio))
                        .rounded_full()
                        .when(is_exempt, |d| d.bg(p.warning))
                        .when(is_actively_guarding || is_protected, |d| {
                            d.bg(linear_gradient(
                                90.0,
                                linear_color_stop(Hsla::from(p.live_bar_start), 0.0),
                                linear_color_stop(Hsla::from(p.live_bar_end), 1.0),
                            ))
                        }),
                ),
        )
        .into_any_element();

    // ── 2. Screen Protection Card (Minimal on screen, explanations strictly on hover) ──
    let idle_mins = (f64::from(shell.config.idle_timeout_seconds) / 60.0)
        .round()
        .clamp(1.0, 120.0) as u32;
    let idle_ratio = ((idle_mins.min(60).saturating_sub(1)) as f32 / 59.0).clamp(0.0, 1.0);
    let selected_preset = IDLE_PRESET_MINS.iter().position(|&m| m == idle_mins);

    let idle_title = "Idle timer";
    let idle_tip = "Minimize open windows after this many minutes with no genuine mouse, keyboard, controller, or exempt media activity. Default: 5 minutes.";
    let idle_value_label = if idle_mins == 1 {
        "1 min".to_string()
    } else {
        format!("{idle_mins} min")
    };

    let idle_preset_options: &[(&str, &str)] = &[
        (
            "2m",
            "2 min — Faster OLED protection; clears static windows after 2 minutes of inactivity.",
        ),
        (
            "5m",
            "5 min (Recommended) — Balanced default; protects your display without interrupting short breaks.",
        ),
        (
            "10m",
            "10 min — Relaxed timer; waits 10 minutes before minimizing open windows.",
        ),
    ];

    let idle_timer_row = div()
        .id("slider-idle-timeout-row")
        .mx(px(6.0))
        .my(px(4.0))
        .px(px(12.0))
        .py(px(12.0))
        .rounded(tokens::RADIUS_CONTROL)
        .flex()
        .flex_col()
        .gap(px(12.0))
        .hover(move |s| s.bg(p.bg_row_hover))
        .tooltip(build_tooltip(idle_title, idle_tip, p))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_primary)
                        .child(idle_title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .flex_shrink_0()
                        .child(render_preset_pills(
                            "seg-idle-presets",
                            idle_preset_options,
                            selected_preset,
                            palette,
                            OLEDProtectShell::on_component_hover,
                            |idx, _win, cx| {
                                let mins = IDLE_PRESET_MINS[idx];
                                OLEDProtectShell::with_shell(cx, |this, cx| {
                                    this.commit_config_change(
                                        format!("Idle timer -> {mins} min"),
                                        move |cfg| cfg.idle_timeout_seconds = mins * 60,
                                        cx,
                                    );
                                });
                            },
                        ))
                        .child(
                            div()
                                .min_w(px(58.0))
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(tokens::RADIUS_CHIP)
                                .bg(p.bg_card_recessed)
                                .border_1()
                                .border_color(p.border_whisper)
                                .flex()
                                .items_center()
                                .justify_center()
                                .font_family(tokens::FONT_MONO)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .whitespace_nowrap()
                                .child(idle_value_label),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .id("slider-idle-timeout-dec")
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded(tokens::RADIUS_CHIP)
                        .bg(p.bg_control)
                        .border_1()
                        .border_color(p.border_whisper)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_subtle))
                        .tooltip(build_tooltip_owned(
                            "Decrease idle timer".to_string(),
                            idle_tip.to_string(),
                            p,
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = (this.config.idle_timeout_seconds / 60)
                                .saturating_sub(1)
                                .max(1);
                            this.commit_config_change(
                                format!("Idle timer -> {next} min"),
                                move |cfg| cfg.idle_timeout_seconds = next * 60,
                                cx,
                            );
                        }))
                        .child(icons::icon(IconKind::Minus, 13.0, p.text_secondary)),
                )
                .child(render_glass_slider(
                    "slider-idle-timeout",
                    idle_ratio,
                    shell.idle_slider_bounds.clone(),
                    palette,
                    |t, commit, _win, cx| {
                        let mins = (1.0 + (t * 59.0)).round().clamp(1.0, 60.0) as u32;
                        OLEDProtectShell::with_shell(cx, |this, cx| {
                            if commit {
                                this.commit_config_change(
                                    format!("Idle timer -> {mins} min"),
                                    move |cfg| cfg.idle_timeout_seconds = mins * 60,
                                    cx,
                                );
                            } else {
                                this.preview_config_change(
                                    move |cfg| cfg.idle_timeout_seconds = mins * 60,
                                    cx,
                                );
                            }
                        });
                    },
                ))
                .child(
                    div()
                        .id("slider-idle-timeout-inc")
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded(tokens::RADIUS_CHIP)
                        .bg(p.bg_control)
                        .border_1()
                        .border_color(p.border_whisper)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_subtle))
                        .tooltip(build_tooltip_owned(
                            "Increase idle timer".to_string(),
                            idle_tip.to_string(),
                            p,
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = ((this.config.idle_timeout_seconds / 60) + 1).min(120);
                            this.commit_config_change(
                                format!("Idle timer -> {next} min"),
                                move |cfg| cfg.idle_timeout_seconds = next * 60,
                                cx,
                            );
                        }))
                        .child(icons::icon(IconKind::Plus, 13.0, p.text_secondary)),
                ),
        )
        .into_any_element();

    let taskbar_tip = "Hides static Windows taskbar icons, Start button, and clock when your pointer moves away. Installed mode backs up your original setting and restores it cleanly on uninstall.";
    let taskbar_row = div()
        .id("toggle-taskbar-autohide")
        .mx(px(6.0))
        .my(px(2.0))
        .px(px(12.0))
        .py(px(12.0))
        .rounded(tokens::RADIUS_CONTROL)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.0))
        .cursor_pointer()
        .hover(move |s| s.bg(p.bg_row_hover))
        .tooltip(build_tooltip("Auto-hide taskbar", taskbar_tip, p))
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_taskbar(cx);
        }))
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_primary)
                .child("Auto-hide taskbar"),
        )
        .child(render_toggle_switch(shell.taskbar_auto_hide, palette))
        .into_any_element();

    let protection_section = glass_section(
        "Screen protection",
        palette,
        vec![idle_timer_row, taskbar_row],
    );

    // ── 3. Collapsed Timing Advanced Drawer ─────────────────────────────────
    let buffer_mins = (shell.config.activity_buffer_seconds / 60).min(30);
    let buffer_ratio = (buffer_mins as f32 / 30.0).clamp(0.0, 1.0);
    let buffer_value_label = if buffer_mins == 0 {
        "Off".to_string()
    } else if buffer_mins == 1 {
        "1 min".to_string()
    } else {
        format!("{buffer_mins} min")
    };
    let buffer_short = if buffer_mins == 0 {
        "Off".to_string()
    } else {
        format!("{buffer_mins}m")
    };

    let idle_tb_mins = (shell.config.idle_taskbar_check_seconds / 60).clamp(1, 60);
    let idle_tb_ratio = ((idle_tb_mins.saturating_sub(1)) as f32 / 59.0).clamp(0.0, 1.0);
    let idle_tb_value_label = if idle_tb_mins == 1 {
        "1 min".to_string()
    } else {
        format!("{idle_tb_mins} min")
    };

    let poll = shell.config.poll_interval_seconds.clamp(1, 30);
    let cooldown = shell
        .config
        .recheck_minimize_cooldown_seconds
        .clamp(10, 300);
    let poll_ratio = ((poll.saturating_sub(1)) as f32 / 29.0).clamp(0.0, 1.0);
    let cooldown_ratio = ((cooldown.saturating_sub(10)) as f32 / 290.0).clamp(0.0, 1.0);

    let timing_header = shell.render_expander_header(
        "expander-timing-header",
        "Timing",
        format!("{buffer_short} buffer · {idle_tb_mins}m check · {poll}s poll"),
        "Configure the quiet activity buffer, periodic idle taskbar orange-alert cleanup, check interval, and re-minimize cooldown.",
        shell.expand_timing,
        palette,
        |this, cx| {
            this.expand_timing = !this.expand_timing;
            cx.notify();
        },
        cx,
    );

    let mut timing_rows: Vec<AnyElement> = vec![timing_header];
    if shell.expand_timing {
        timing_rows.push(shell.render_compact_slider_row(
            "slider-activity-buffer",
            "Activity buffer",
            "Quiet wait after active mouse, keyboard, or controller use before starting the guarding countdown. Audio interfaces and exemptions are not checked during this buffer. Default: 10 minutes.",
            buffer_value_label,
            buffer_ratio,
            shell.buffer_slider_bounds.clone(),
            palette,
            |this, _win, cx| {
                let next = (this.config.activity_buffer_seconds / 60).saturating_sub(1);
                let label = if next == 0 {
                    "Activity buffer -> Off".to_string()
                } else {
                    format!("Activity buffer -> {next} min")
                };
                this.commit_config_change(
                    label,
                    move |cfg| cfg.activity_buffer_seconds = next * 60,
                    cx,
                );
            },
            |this, _win, cx| {
                let next = ((this.config.activity_buffer_seconds / 60) + 1).min(30);
                this.commit_config_change(
                    format!("Activity buffer -> {next} min"),
                    move |cfg| cfg.activity_buffer_seconds = next * 60,
                    cx,
                );
            },
            |t, commit, _win, cx| {
                let mins = (t * 30.0).round().clamp(0.0, 30.0) as u32;
                OLEDProtectShell::with_shell(cx, |this, cx| {
                    if commit {
                        let label = if mins == 0 {
                            "Activity buffer -> Off".to_string()
                        } else {
                            format!("Activity buffer -> {mins} min")
                        };
                        this.commit_config_change(
                            label,
                            move |cfg| cfg.activity_buffer_seconds = mins * 60,
                            cx,
                        );
                    } else {
                        this.preview_config_change(
                            move |cfg| cfg.activity_buffer_seconds = mins * 60,
                            cx,
                        );
                    }
                });
            },
            cx,
        ));
        timing_rows.push(shell.render_compact_slider_row(
            "slider-idle-taskbar-check",
            "Idle taskbar check",
            "While idle-protected, check once every interval for flashing orange taskbar alerts (such as Steam or Discord messages) and re-hide the taskbar cleanly. Default: 15 minutes.",
            idle_tb_value_label,
            idle_tb_ratio,
            shell.idle_tb_slider_bounds.clone(),
            palette,
            |this, _win, cx| {
                let next = (this.config.idle_taskbar_check_seconds / 60)
                    .saturating_sub(1)
                    .max(1);
                this.commit_config_change(
                    format!("Idle taskbar check -> {next} min"),
                    move |cfg| cfg.idle_taskbar_check_seconds = next * 60,
                    cx,
                );
            },
            |this, _win, cx| {
                let next = ((this.config.idle_taskbar_check_seconds / 60) + 1).min(60);
                this.commit_config_change(
                    format!("Idle taskbar check -> {next} min"),
                    move |cfg| cfg.idle_taskbar_check_seconds = next * 60,
                    cx,
                );
            },
            |t, commit, _win, cx| {
                let mins = (1.0 + (t * 59.0)).round().clamp(1.0, 60.0) as u32;
                OLEDProtectShell::with_shell(cx, |this, cx| {
                    if commit {
                        this.commit_config_change(
                            format!("Idle taskbar check -> {mins} min"),
                            move |cfg| cfg.idle_taskbar_check_seconds = mins * 60,
                            cx,
                        );
                    } else {
                        this.preview_config_change(
                            move |cfg| cfg.idle_taskbar_check_seconds = mins * 60,
                            cx,
                        );
                    }
                });
            },
            cx,
        ));
        timing_rows.push(shell.render_compact_slider_row(
            "slider-poll-interval",
            "Check interval",
            "How often the background daemon checks idle time once past the buffer. Audio interfaces are only checked once the countdown completes. Default: 5 seconds (~0% CPU).",
            format!("{poll} sec"),
            poll_ratio,
            shell.poll_slider_bounds.clone(),
            palette,
            |this, _win, cx| {
                let next = this.config.poll_interval_seconds.saturating_sub(1).max(1);
                this.commit_config_change(
                    format!("Check interval -> {next}s"),
                    move |cfg| cfg.poll_interval_seconds = next,
                    cx,
                );
            },
            |this, _win, cx| {
                let next = (this.config.poll_interval_seconds + 1).min(30);
                this.commit_config_change(
                    format!("Check interval -> {next}s"),
                    move |cfg| cfg.poll_interval_seconds = next,
                    cx,
                );
            },
            |t, commit, _win, cx| {
                let secs = (1.0 + (t * 29.0)).round().clamp(1.0, 30.0) as u32;
                OLEDProtectShell::with_shell(cx, |this, cx| {
                    if commit {
                        this.commit_config_change(
                            format!("Check interval -> {secs}s"),
                            move |cfg| cfg.poll_interval_seconds = secs,
                            cx,
                        );
                    } else {
                        this.preview_config_change(
                            move |cfg| cfg.poll_interval_seconds = secs,
                            cx,
                        );
                    }
                });
            },
            cx,
        ));
        timing_rows.push(shell.render_compact_slider_row(
            "slider-remin-cooldown",
            "Re-minimize cooldown",
            "Minimum wait before running another sweep if a popup restores a window while you remain idle. Default: 60 seconds.",
            format!("{cooldown} sec"),
            cooldown_ratio,
            shell.cooldown_slider_bounds.clone(),
            palette,
            |this, _win, cx| {
                let next = this
                    .config
                    .recheck_minimize_cooldown_seconds
                    .saturating_sub(10)
                    .max(10);
                this.commit_config_change(
                    format!("Re-minimize cooldown -> {next}s"),
                    move |cfg| cfg.recheck_minimize_cooldown_seconds = next,
                    cx,
                );
            },
            |this, _win, cx| {
                let next = (this.config.recheck_minimize_cooldown_seconds + 10).min(300);
                this.commit_config_change(
                    format!("Re-minimize cooldown -> {next}s"),
                    move |cfg| cfg.recheck_minimize_cooldown_seconds = next,
                    cx,
                );
            },
            |t, commit, _win, cx| {
                let raw = (10.0 + (t * 290.0)).round() as u32;
                let snapped = ((raw + 2) / 5 * 5).clamp(10, 300);
                OLEDProtectShell::with_shell(cx, |this, cx| {
                    if commit {
                        this.commit_config_change(
                            format!("Re-minimize cooldown -> {snapped}s"),
                            move |cfg| cfg.recheck_minimize_cooldown_seconds = snapped,
                            cx,
                        );
                    } else {
                        this.preview_config_change(
                            move |cfg| cfg.recheck_minimize_cooldown_seconds = snapped,
                            cx,
                        );
                    }
                });
            },
            cx,
        ));
    }

    let timing_drawer = glass_section("Advanced", palette, timing_rows);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .child(page_header("Protection", None, None, palette))
        .child(hero_card)
        .child(protection_section)
        .child(timing_drawer)
        .into_any_element()
}
