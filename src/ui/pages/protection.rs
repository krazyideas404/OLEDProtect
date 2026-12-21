// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 1: Protection — Live OLED Guard Hero, Draggable Idle Timeout Slider + 5 Quick Presets,
// Taskbar Auto-Hide toggle, and collapsible WinUI 3 Background Sweep Timing expander.

use crate::platform;
use crate::ui::components::glass_card::{glass_card, glass_section, status_pill};
use crate::ui::components::segmented::render_segmented_bar;
use crate::ui::components::tooltip::{build_tooltip, info_badge};
use crate::ui::icons;
use crate::ui::shell::{StillGuardShell, format_mm_ss};
use crate::ui::theme::ThemePalette;
use crate::ui::tokens;
use gpui::{
    AnyElement, Context, FontWeight, Hsla, div, linear_color_stop, linear_gradient, prelude::*, px,
    relative,
};

const IDLE_PRESET_MINS: [u32; 5] = [2, 5, 10, 15, 30];

pub fn render_protection_page(
    shell: &StillGuardShell,
    palette: &ThemePalette,
    cx: &mut Context<StillGuardShell>,
) -> AnyElement {
    let p = *palette;

    // ── 1. Cider Live OLED Guard Hero Card ──────────────────────────────────
    let idle_secs = shell.effective_idle_secs();
    let timeout_u = shell.config.idle_timeout_seconds.max(10);
    let timeout_f = f64::from(timeout_u);
    let progress_ratio = (idle_secs / timeout_f).clamp(0.0, 1.0) as f32;
    let is_paused = shell.local_paused;
    let is_exempt = shell.telemetry.report.is_exempt_active;
    let paused_or_exempt = is_paused || is_exempt;

    let (hero_state_title, hero_state_sub, badge_label, badge_fg, badge_bg, badge_border) =
        if is_paused {
            (
                "OLED Guard Paused",
                "Auto-minimization is temporarily paused. Click Resume whenever you are ready.",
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
                "Smart Exemption Active",
                reason,
                "Exempt",
                p.warning,
                p.warning_soft,
                p.warning_border,
            )
        } else {
            (
                "OLED Panel Guard Active",
                "Counting genuine mouse & keyboard idle time before sweeping static windows off your OLED panel.",
                "Guarding",
                p.accent,
                p.accent_soft,
                p.accent_border,
            )
        };

    let phantoms = shell.effective_phantom_count();
    let raw_active = platform::is_raw_input_tracker_active();
    let raw_badge = if !raw_active {
        status_pill(
            "OS Idle Fallback",
            p.text_secondary,
            p.bg_control,
            p.border_subtle,
        )
    } else if phantoms > 0 {
        status_pill(
            format!("Raw Input · {phantoms} Filtered"),
            p.info,
            p.info_soft,
            p.info_border,
        )
    } else {
        status_pill("Raw Input Clean", p.success, p.success_soft, p.success_border)
    };

    let hero_tip_title = "Live OLED Guard Status";
    let hero_tip_body = "Tracks genuine human input via Win32 Raw Input (filtering phantom 0-pixel USB/HID resets) and sweeps eligible windows once your idle timeout completes.";
    let pause_title = if is_paused {
        "Resume OLED Protection"
    } else {
        "Pause Protection (1 Hour)"
    };
    let pause_body = if is_paused {
        "Re-enable automatic OLED idle protection immediately."
    } else {
        "Temporarily pause idle window minimization for 1 hour across Settings and the tray daemon."
    };
    let sweep_title = "Minimize All Now";
    let sweep_body = "Immediately run StillGuard's OLED desktop sweep (respecting your Never Minimize list) and dismiss flashing taskbar alerts.";

    let hero_card = div()
        .id("protection-hero-card")
        .w_full()
        .rounded(tokens::RADIUS_CARD)
        .bg(linear_gradient(
            135.0,
            linear_color_stop(p.hero_tint(paused_or_exempt), 0.0),
            linear_color_stop(Hsla::from(p.bg_card_bottom), 1.0),
        ))
        .border_1()
        .border_color(if paused_or_exempt {
            p.warning_border
        } else {
            p.accent_border
        })
        .shadow(p.card_shadows())
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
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
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(status_pill(
                                    badge_label,
                                    badge_fg,
                                    badge_bg,
                                    badge_border,
                                ))
                                .child(raw_badge),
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
                                .h(px(34.0))
                                .px(px(13.0))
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
                                    p.border_strong
                                })
                                .flex()
                                .items_center()
                                .gap(px(7.0))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if is_paused { p.warning } else { p.text_primary })
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.bg_control_hover))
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
                                .h(px(34.0))
                                .px(px(13.0))
                                .rounded(tokens::RADIUS_CONTROL)
                                .bg(p.accent)
                                .border_1()
                                .border_color(p.accent)
                                .shadow(p.accent_glow_shadow())
                                .flex()
                                .items_center()
                                .gap(px(7.0))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_on_accent)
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
                                .child("Minimize All Now"),
                        ),
                ),
        )
        // Live progress scrubber
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_tertiary)
                                .child(format!(
                                    "{} visible window{} · Taskbar {}",
                                    shell.telemetry.report.visible_windows.len(),
                                    if shell.telemetry.report.visible_windows.len() == 1 {
                                        ""
                                    } else {
                                        "s"
                                    },
                                    if shell.taskbar_auto_hide {
                                        "Auto-Hide ON"
                                    } else {
                                        "Visible"
                                    }
                                )),
                        )
                        .child(
                            div()
                                .font_family(tokens::FONT_MONO)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if paused_or_exempt { p.warning } else { p.accent })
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
                        .h(px(6.0))
                        .rounded_full()
                        .bg(p.slider_track)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(progress_ratio))
                                .rounded_full()
                                .bg(if paused_or_exempt { p.warning } else { p.accent }),
                        ),
                ),
        )
        .into_any_element();

    // ── 2. Idle Timeout Draggable Glass Slider + 5 Quick Presets + Taskbar ──
    let idle_mins = (f64::from(shell.config.idle_timeout_seconds) / 60.0)
        .round()
        .clamp(1.0, 120.0) as u32;
    let idle_ratio = ((idle_mins.min(60).saturating_sub(1)) as f32 / 59.0).clamp(0.0, 1.0);
    let selected_preset = IDLE_PRESET_MINS.iter().position(|&m| m == idle_mins);

    let idle_preset_options: &[(&str, &str)] = &[
        (
            "2m",
            "Aggressive OLED protection — sweeps static windows after 2 minutes of inactivity.",
        ),
        (
            "5m · Default",
            "Recommended OLED balance — protects your panel after 5 minutes away without interrupting brief pauses.",
        ),
        (
            "10m",
            "Relaxed protection — waits 10 minutes before minimizing open windows.",
        ),
        (
            "15m",
            "Extended reading timeout — waits 15 minutes before minimizing open windows.",
        ),
        (
            "30m",
            "Long timeout — waits 30 minutes of complete inactivity before sweeping.",
        ),
    ];

    let idle_slider_row = shell.render_slider_row(
        "slider-idle-timeout",
        "Idle Timeout",
        "Drag or click anywhere on the track to set how quickly static windows sweep off your OLED display.",
        "How long your PC must have zero mouse, keyboard, controller, or exempt media activity before StillGuard minimizes all open windows to prevent static OLED burn-in. Default: 5 minutes.",
        if idle_mins == 1 {
            "1 min".to_string()
        } else {
            format!("{idle_mins} min")
        },
        idle_ratio,
        shell.idle_slider_bounds.clone(),
        palette,
        |this, _win, cx| {
            let next = (this.config.idle_timeout_seconds / 60)
                .saturating_sub(1)
                .max(1);
            this.commit_config_change(
                format!("Idle Timeout -> {next} min"),
                move |cfg| cfg.idle_timeout_seconds = next * 60,
                None,
                cx,
            );
        },
        |this, _win, cx| {
            let next = ((this.config.idle_timeout_seconds / 60) + 1).min(120);
            this.commit_config_change(
                format!("Idle Timeout -> {next} min"),
                move |cfg| cfg.idle_timeout_seconds = next * 60,
                None,
                cx,
            );
        },
        |t, commit, _win, cx| {
            let mins = (1.0 + (t * 59.0)).round().clamp(1.0, 60.0) as u32;
            StillGuardShell::with_shell(cx, |this, cx| {
                if commit {
                    this.commit_config_change(
                        format!("Idle Timeout -> {mins} min"),
                        move |cfg| cfg.idle_timeout_seconds = mins * 60,
                        None,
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
        cx,
    );

    let presets_title = "Quick Idle Presets";
    let presets_tip = "One-click OLED burn-in timeout shortcuts. Changes save immediately and can be undone with Ctrl+Z.";

    let presets_row = div()
        .id("protection-presets-row")
        .mx(px(6.0))
        .my(px(2.0))
        .px(px(12.0))
        .py(px(10.0))
        .rounded(tokens::RADIUS_CONTROL)
        .flex()
        .flex_col()
        .gap(px(8.0))
        .hover(move |s| s.bg(p.bg_row_hover))
        .tooltip(build_tooltip(presets_title, presets_tip, p))
        .on_hover(cx.listener(move |this, hovered, _, cx| {
            if *hovered {
                this.set_hover(presets_title.to_uppercase(), presets_tip, cx);
            }
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_secondary)
                        .child(presets_title),
                )
                .child(info_badge(p)),
        )
        .child(render_segmented_bar(
            "seg-idle-presets",
            idle_preset_options,
            selected_preset,
            palette,
            StillGuardShell::on_component_hover,
            |idx, _win, cx| {
                let mins = IDLE_PRESET_MINS[idx];
                StillGuardShell::with_shell(cx, |this, cx| {
                    this.commit_config_change(
                        format!("Idle Timeout -> {mins} min"),
                        move |cfg| cfg.idle_timeout_seconds = mins * 60,
                        None,
                        cx,
                    );
                });
            },
        ))
        .into_any_element();

    let taskbar_row = shell.render_toggle_row(
        "toggle-taskbar-autohide",
        "Auto-Hide Windows Taskbar",
        "Automatically hides the Windows taskbar when your pointer leaves the screen edge.",
        "Eliminates the #1 cause of OLED monitor burn-in: static taskbar icons, Start button, and clock. Backed up automatically on install and restored cleanly on uninstall.",
        shell.taskbar_auto_hide,
        palette,
        |this, _win, cx| {
            this.toggle_taskbar(cx);
        },
        cx,
    );

    let protection_section = glass_section(
        "OLED Screen Protection",
        palette,
        vec![idle_slider_row, presets_row, taskbar_row],
    );

    // ── 3. Collapsible WinUI 3 Background Sweep Timing Expander ─────────────
    let poll = shell.config.poll_interval_seconds.clamp(1, 30);
    let cooldown = shell.config.recheck_minimize_cooldown_seconds.clamp(10, 300);
    let poll_ratio = ((poll.saturating_sub(1)) as f32 / 29.0).clamp(0.0, 1.0);
    let cooldown_ratio = ((cooldown.saturating_sub(10)) as f32 / 290.0).clamp(0.0, 1.0);

    let timing_header = shell.render_expander_header(
        "expander-timing-header",
        "Background Sweep Timing",
        format!("{poll}s poll · {cooldown}s cooldown"),
        "Fine-tune how often StillGuard polls idle sensors and how long it waits before sweeping again if a popup appears while you stay away.",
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
        timing_children.push(
            div()
                .mx(px(16.0))
                .h(px(1.0))
                .bg(p.border_subtle)
                .into_any_element(),
        );
        timing_children.push(shell.render_slider_row(
            "slider-poll-interval",
            "Background Check Interval",
            "How frequently StillGuard checks idle time, WASAPI audio playback, and controllers.",
            "Controls how often StillGuard evaluates idle time, WASAPI audio, controllers, webcam, and mic status. Default is 5 seconds — responsive while using ~0% CPU.",
            format!("{poll} sec"),
            poll_ratio,
            shell.poll_slider_bounds.clone(),
            palette,
            |this, _win, cx| {
                let next = this.config.poll_interval_seconds.saturating_sub(1).max(1);
                this.commit_config_change(
                    format!("Check Interval -> {next}s"),
                    move |cfg| cfg.poll_interval_seconds = next,
                    None,
                    cx,
                );
            },
            |this, _win, cx| {
                let next = (this.config.poll_interval_seconds + 1).min(30);
                this.commit_config_change(
                    format!("Check Interval -> {next}s"),
                    move |cfg| cfg.poll_interval_seconds = next,
                    None,
                    cx,
                );
            },
            |t, commit, _win, cx| {
                let secs = (1.0 + (t * 29.0)).round().clamp(1.0, 30.0) as u32;
                StillGuardShell::with_shell(cx, |this, cx| {
                    if commit {
                        this.commit_config_change(
                            format!("Check Interval -> {secs}s"),
                            move |cfg| cfg.poll_interval_seconds = secs,
                            None,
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
        timing_children.push(
            div()
                .mx(px(16.0))
                .h(px(1.0))
                .bg(p.border_subtle)
                .into_any_element(),
        );
        timing_children.push(shell.render_slider_row(
            "slider-remin-cooldown",
            "Re-Minimize Cooldown",
            "Minimum wait before sweeping again if a notification or popup restores a window while idle.",
            "After StillGuard minimizes your windows, it waits at least this many seconds before running another sweep if a popup appears while you stay away. Default: 60 seconds.",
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
                    format!("Re-Minimize Cooldown -> {next}s"),
                    move |cfg| cfg.recheck_minimize_cooldown_seconds = next,
                    None,
                    cx,
                );
            },
            |this, _win, cx| {
                let next = (this.config.recheck_minimize_cooldown_seconds + 10).min(300);
                this.commit_config_change(
                    format!("Re-Minimize Cooldown -> {next}s"),
                    move |cfg| cfg.recheck_minimize_cooldown_seconds = next,
                    None,
                    cx,
                );
            },
            |t, commit, _win, cx| {
                let raw = (10.0 + (t * 290.0)).round() as u32;
                let snapped = ((raw + 2) / 5 * 5).clamp(10, 300);
                StillGuardShell::with_shell(cx, |this, cx| {
                    if commit {
                        this.commit_config_change(
                            format!("Re-Minimize Cooldown -> {snapped}s"),
                            move |cfg| cfg.recheck_minimize_cooldown_seconds = snapped,
                            None,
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

    let timing_expander = glass_card(palette, timing_children);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(hero_card)
        .child(protection_section)
        .child(timing_expander)
        .into_any_element()
}
