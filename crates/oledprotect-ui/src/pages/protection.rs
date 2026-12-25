// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 1: Protection — Calm Live OLED Guard Hero, unified Idle Timer card with inline compact
// presets (2m / 5m / 10m), Auto-Hide Taskbar toggle, and collapsed Timing advanced drawer.

use crate::components::glass_card::{glass_card, glass_section, hairline_divider, status_pill};
use crate::components::segmented::render_preset_pills;
use crate::components::slider::render_glass_slider;
use crate::components::tooltip::{build_tooltip, build_tooltip_owned, info_badge};
use crate::icons::{self, IconKind};
use crate::shell::{OLEDProtectShell, format_mm_ss};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, relative};
use oledprotect_core::platform;

const IDLE_PRESET_MINS: [u32; 3] = [2, 5, 10];

pub fn render_protection_page(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;

    // ── 1. Calm Live OLED Guard Hero Card ───────────────────────────────────
    let idle_secs = shell.effective_idle_secs();
    let timeout_u = shell.config.idle_timeout_seconds.max(10);
    let timeout_f = f64::from(timeout_u);
    let progress_ratio = (idle_secs / timeout_f).clamp(0.0, 1.0) as f32;
    let is_paused = shell.local_paused;
    let is_exempt = shell.telemetry.report.exempt;
    let paused_or_exempt = is_paused || is_exempt;

    let (hero_state_title, hero_state_sub, badge_label, badge_fg, badge_bg, badge_border) =
        if is_paused {
            (
                "Protection paused",
                "Windows stay open until you resume or the 1-hour pause ends.",
                "Paused",
                p.warning,
                p.warning_soft,
                p.warning_border,
            )
        } else if is_exempt {
            let reason = shell
                .telemetry
                .report
                .reasons
                .first()
                .map(String::as_str)
                .unwrap_or("Active media or session");
            (
                "Exemption active",
                reason,
                "Exempt",
                p.warning,
                p.warning_soft,
                p.warning_border,
            )
        } else {
            (
                "OLED protection active",
                "Watching for idle time before clearing static windows.",
                "Guarding",
                p.accent,
                p.accent_soft,
                p.accent_border,
            )
        };

    let phantoms = shell.effective_phantom_count();
    let raw_active = shell.telemetry.daemon_connected || platform::is_raw_input_tracker_active();
    let signal_note = if !raw_active {
        "OS idle timer".to_string()
    } else if phantoms > 0 {
        format!("{phantoms} jitter filtered")
    } else {
        "Raw input clean".to_string()
    };

    let hero_tip_title = "Live OLED Protection";
    let hero_tip_body = "Tracks genuine mouse and keyboard input via Win32 Raw Input (filtering phantom 0-pixel USB/HID resets) and sweeps eligible windows once your idle timer completes.";
    let pause_title = if is_paused {
        "Resume protection"
    } else {
        "Pause for 1 hour"
    };
    let pause_body = if is_paused {
        "Resume automatic OLED idle window minimization immediately."
    } else {
        "Temporarily pause idle window minimization for 1 hour across Settings and the background tray daemon."
    };
    let sweep_title = "Minimize now";
    let sweep_body = "Immediately minimize eligible open windows (respecting your Never Minimize list) and clear flashing taskbar alerts.";

    let win_count = shell.telemetry.report.visible_windows.len();
    let hero_card = div()
        .id("protection-hero-card")
        .w_full()
        .rounded(tokens::RADIUS_CARD)
        .bg(p.bg_surface)
        .border_1()
        .border_color(p.border_whisper)
        .p(px(20.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        .tooltip(build_tooltip(hero_tip_title, hero_tip_body, p))
        .on_hover(cx.listener(move |this, hovered, _, cx| {
            if *hovered {
                this.set_hover(hero_tip_title.to_uppercase(), hero_tip_body, cx);
            }
        }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(status_pill(badge_label, badge_fg, badge_bg, badge_border))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_tertiary)
                                        .whitespace_nowrap()
                                        .child(signal_note),
                                ),
                        )
                        .child(
                            div()
                                .font_family(tokens::FONT_DISPLAY)
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .child(hero_state_title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_secondary)
                                .truncate()
                                .child(hero_state_sub.to_string()),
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
                                .h(px(32.0))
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
                                .gap(px(7.0))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_paused { p.warning } else { p.text_primary })
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .hover(move |s| {
                                    s.bg(p.bg_control_hover).border_color(p.border_strong)
                                })
                                .tooltip(build_tooltip(pause_title, pause_body, p))
                                .on_hover(cx.listener(move |this, hovered, _, cx| {
                                    if *hovered {
                                        this.set_hover(pause_title.to_uppercase(), pause_body, cx);
                                    }
                                }))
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
                                .h(px(32.0))
                                .px(px(13.0))
                                .rounded(tokens::RADIUS_CONTROL)
                                .bg(p.accent)
                                .flex()
                                .items_center()
                                .gap(px(7.0))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_on_accent)
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.accent_hover))
                                .tooltip(build_tooltip(sweep_title, sweep_body, p))
                                .on_hover(cx.listener(move |this, hovered, _, cx| {
                                    if *hovered {
                                        this.set_hover(sweep_title.to_uppercase(), sweep_body, cx);
                                    }
                                }))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.trigger_sweep(cx);
                                }))
                                .child(icons::sweep_icon(p.text_on_accent))
                                .child("Minimize now"),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_xs().text_color(p.text_tertiary).child(format!(
                            "{win_count} open window{} · Taskbar {}",
                            if win_count == 1 { "" } else { "s" },
                            if shell.taskbar_auto_hide {
                                "auto-hidden"
                            } else {
                                "visible"
                            }
                        )))
                        .child(
                            div()
                                .font_family(tokens::FONT_MONO)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if paused_or_exempt {
                                    p.warning
                                } else {
                                    p.text_secondary
                                })
                                .child(format!(
                                    "{} / {}",
                                    format_mm_ss(idle_secs as u32),
                                    format_mm_ss(timeout_u)
                                )),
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
                                .bg(if paused_or_exempt {
                                    p.warning
                                } else {
                                    p.accent
                                }),
                        ),
                ),
        )
        .into_any_element();

    // ── 2. Cohesive Idle Timer Row (Inline Compact Presets + Precision Slider) ──
    let idle_mins = (f64::from(shell.config.idle_timeout_seconds) / 60.0)
        .round()
        .clamp(1.0, 120.0) as u32;
    let idle_ratio = ((idle_mins.min(60).saturating_sub(1)) as f32 / 59.0).clamp(0.0, 1.0);
    let selected_preset = IDLE_PRESET_MINS.iter().position(|&m| m == idle_mins);

    let idle_title = "Idle timer";
    let idle_sub = "Minimize open windows after this many minutes away.";
    let idle_tip = "How long your PC must have zero genuine mouse, keyboard, controller, or exempt media activity before OLEDProtect minimizes open windows to prevent static burn-in. Default: 5 minutes.";
    let idle_value_label = if idle_mins == 1 {
        "1 min".to_string()
    } else {
        format!("{idle_mins} min")
    };

    let idle_preset_options: &[(&str, &str)] = &[
        (
            "2m",
            "2 min — Fast burn-in protection; clears static windows after 2 minutes of inactivity.",
        ),
        (
            "5m",
            "5 min (Recommended) — Balanced OLED default; protects your display without interrupting short breaks.",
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
        .on_hover(cx.listener(move |this, hovered, _, cx| {
            if *hovered {
                this.set_hover(idle_title.to_uppercase(), idle_tip, cx);
            }
        }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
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
                                        .text_color(p.text_primary)
                                        .child(idle_title),
                                )
                                .child(info_badge(p)),
                        )
                        .child(div().text_xs().text_color(p.text_secondary).child(idle_sub)),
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
                            "Decrease Idle timer".to_string(),
                            idle_tip.to_string(),
                            p,
                        ))
                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                            if *hovered {
                                this.set_hover(idle_title.to_uppercase(), idle_tip, cx);
                            }
                        }))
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
                            "Increase Idle timer".to_string(),
                            idle_tip.to_string(),
                            p,
                        ))
                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                            if *hovered {
                                this.set_hover(idle_title.to_uppercase(), idle_tip, cx);
                            }
                        }))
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

    let taskbar_row = shell.render_toggle_row(
        "toggle-taskbar-autohide",
        "Auto-hide taskbar",
        "Hide the Windows taskbar when your pointer moves away.",
        "Hides static taskbar icons, Start button, and clock — the #1 source of OLED monitor burn-in. Installed mode backs up your original setting and restores it cleanly on uninstall.",
        shell.taskbar_auto_hide,
        palette,
        |this, _win, cx| {
            this.toggle_taskbar(cx);
        },
        cx,
    );

    let protection_section = glass_section(
        "Screen protection",
        palette,
        vec![idle_timer_row, taskbar_row],
    );

    // ── 3. Collapsed Timing Advanced Drawer ─────────────────────────────────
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
        format!("{poll}s poll · {cooldown}s cooldown"),
        "Fine-tune how often OLEDProtect checks idle sensors (pollIntervalSeconds) and how long it waits before re-sweeping a popup while away (recheckMinimizeCooldownSeconds).",
        shell.expand_timing,
        palette,
        |this, cx| {
            this.expand_timing = !this.expand_timing;
            cx.notify();
        },
        cx,
    );

    let mut timing_children: Vec<AnyElement> = vec![timing_header];
    if shell.expand_timing {
        timing_children.push(hairline_divider(palette));
        timing_children.push(shell.render_slider_row(
            "slider-poll-interval",
            "Check interval",
            "How often OLEDProtect checks idle time and exemptions.",
            "Controls how frequently the background daemon evaluates idle time, WASAPI audio, controllers, webcam, and microphone state (pollIntervalSeconds). Default: 5 seconds (~0% CPU).",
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
        timing_children.push(hairline_divider(palette));
        timing_children.push(shell.render_slider_row(
            "slider-remin-cooldown",
            "Re-minimize cooldown",
            "Wait before sweeping again if a popup appears while idle.",
            "After sweeping your desktop, OLEDProtect waits at least this many seconds before running another sweep if a notification or popup restores a window (recheckMinimizeCooldownSeconds). Default: 60 seconds.",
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

    let timing_drawer = glass_card(palette, timing_children);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .child(hero_card)
        .child(protection_section)
        .child(timing_drawer)
        .into_any_element()
}
