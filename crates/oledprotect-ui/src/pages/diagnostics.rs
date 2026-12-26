// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 6: Live Activity — Clean Pure #000000 OLED live monitor with smooth 30Hz interpolated
// Guarding hero (zero unnecessary explanation under Guarding), 3-column summary strip,
// active audio streams, and single-line visible windows (zero double naming; .exe on hover only).

use crate::components::glass_card::{glass_card, hairline_divider, quiet_tag};
use crate::components::tooltip::{build_tooltip, build_tooltip_owned};
use crate::icons::{self, IconKind};
use crate::shell::{OLEDProtectShell, format_mm_ss, render_live_dot};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{
    AnyElement, Context, FontWeight, Hsla, SharedString, div, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};

fn parse_audio_summary(summary: &str) -> Vec<(String, String)> {
    summary
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            let mut parts = trimmed.splitn(2, '\t');
            let name = parts.next()?.trim().to_string();
            let peak = parts.next().unwrap_or("").trim().to_string();
            if name.is_empty() {
                None
            } else {
                Some((name, peak))
            }
        })
        .collect()
}

pub fn render_diagnostics_page(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;

    // ── 1. Top Heading + Quiet Service Status + Refresh ─────────────────────
    let daemon_connected = shell.telemetry.daemon_connected;
    let daemon_pid = shell
        .telemetry
        .daemon_state
        .as_ref()
        .map(|s| s.daemon_pid)
        .unwrap_or(0);
    let audio_degraded = shell
        .telemetry
        .daemon_state
        .as_ref()
        .map(|s| s.audio_degraded)
        .unwrap_or(false)
        || shell.telemetry.report.audio_degraded;

    let service_tip_body = if daemon_connected {
        format!(
            "Background Win32 tray daemon is active (PID {daemon_pid}) using 0 MB GPU VRAM over lock-free shared memory."
        )
    } else {
        "Background tray daemon is offline. Live monitor is sampling locally.".to_string()
    };

    let top_header =
        div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .font_family(tokens::FONT_DISPLAY)
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("Live Activity"),
                    )
                    .child(
                        div()
                            .id("diag-service-status")
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .tooltip(build_tooltip_owned(
                                "Protection service".to_string(),
                                service_tip_body,
                                p,
                            ))
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(
                                if daemon_connected {
                                    p.live_accent
                                } else {
                                    p.text_tertiary
                                },
                            ))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_secondary)
                                    .child(if daemon_connected {
                                        "Service active"
                                    } else {
                                        "Local monitor"
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .id("diag-refresh-btn")
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded(tokens::RADIUS_CHIP)
                    .bg(p.bg_control)
                    .border_1()
                    .border_color(p.border_whisper)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_secondary)
                    .cursor_pointer()
                    .hover(move |s| {
                        s.bg(p.bg_control_hover)
                            .border_color(p.border_subtle)
                            .text_color(p.text_primary)
                    })
                    .tooltip(build_tooltip(
                        "Refresh",
                        "Re-scan live idle timer, visible windows, and active audio streams.",
                        p,
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_telemetry_now(cx);
                    }))
                    .child(icons::icon(IconKind::Refresh, 13.0, p.text_secondary))
                    .child("Refresh"),
            );

    // ── 2. Clean Status Hero Panel (Zero extra explanation under Guarding) ──
    let idle = shell.smooth_idle_secs();
    let timeout_u = shell.config.idle_timeout_seconds.max(10);
    let timeout_f = f64::from(timeout_u);
    let is_paused = shell.local_paused;
    let is_exempt = !is_paused && shell.telemetry.report.exempt;
    let paused_or_exempt = is_paused || is_exempt;
    let ratio = if is_paused {
        0.0
    } else {
        (idle / timeout_f).clamp(0.0, 1.0) as f32
    };
    let pulse_phase = shell.live_pulse_phase();

    let audio_entries: Vec<(String, String)> = if daemon_connected {
        shell
            .telemetry
            .daemon_state
            .as_ref()
            .map(|s| parse_audio_summary(&s.active_audio_summary))
            .unwrap_or_default()
    } else {
        shell
            .telemetry
            .running_tasks
            .iter()
            .filter(|t| t.is_playing_audio)
            .map(|t| (t.process_name.clone(), String::new()))
            .collect()
    };

    let (state_eyebrow, state_headline, state_detail, state_dot_col, state_headline_col) =
        if is_paused {
            (
                "PROTECTION PAUSED",
                "Paused",
                Some(shell.pause_remaining_label()),
                p.text_secondary,
                p.text_primary,
            )
        } else if is_exempt {
            let first = shell
                .telemetry
                .report
                .reasons
                .first()
                .cloned()
                .unwrap_or_else(|| "Active media or session".to_string());
            (
                "EXEMPTION ACTIVE",
                "Exempt",
                Some(first),
                p.warning,
                p.warning,
            )
        } else {
            // Minimalist: zero unnecessary explanation text under Guarding.
            (
                "LIVE STATUS",
                "Guarding",
                None,
                p.live_accent,
                p.text_primary,
            )
        };

    let fg_proc = shell
        .telemetry
        .report
        .foreground
        .as_ref()
        .map(|f| f.process_name.clone())
        .unwrap_or_else(|| "Desktop".to_string());
    let fg_fullscreen = shell
        .telemetry
        .report
        .foreground
        .as_ref()
        .is_some_and(|f| f.is_fullscreen);
    let fg_title_opt = shell
        .telemetry
        .report
        .foreground
        .as_ref()
        .map(|f| f.title.clone());

    let audio_summary_val = if audio_degraded {
        "Probe degraded".to_string()
    } else if audio_entries.is_empty() {
        "None".to_string()
    } else if audio_entries.len() == 1 {
        audio_entries[0].0.clone()
    } else {
        format!("{} active streams", audio_entries.len())
    };
    let audio_summary_col = if audio_degraded {
        p.warning
    } else if audio_entries.is_empty() {
        p.text_secondary
    } else {
        p.text_primary
    };

    let win_count = shell.telemetry.report.visible_windows.len();
    let win_summary_val = if win_count == 0 {
        "Desktop clear".to_string()
    } else if win_count == 1 {
        "1 eligible".to_string()
    } else {
        format!("{win_count} eligible")
    };

    let status_hero = glass_card(
        palette,
        vec![
            div()
                .id("diag-status-hero")
                .px(px(20.0))
                .py(px(20.0))
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .justify_between()
                        .gap(px(20.0))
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
                                        .gap(px(5.0))
                                        .child(render_live_dot(
                                            state_dot_col,
                                            6.5,
                                            !paused_or_exempt,
                                            pulse_phase,
                                        ))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(p.text_tertiary)
                                                .child(state_eyebrow),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_baseline()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .font_family(tokens::FONT_DISPLAY)
                                                .text_xl()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(state_headline_col)
                                                .child(state_headline),
                                        )
                                        .when_some(state_detail, |d, detail| {
                                            d.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(p.text_secondary)
                                                    .truncate()
                                                    .child(detail),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap(px(5.0))
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .font_family(tokens::FONT_MONO)
                                        .text_xl()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child(format_mm_ss(idle as u32)),
                                )
                                .child(
                                    div()
                                        .font_family(tokens::FONT_MONO)
                                        .text_xs()
                                        .text_color(p.text_tertiary)
                                        .child(format!("/ {}", format_mm_ss(timeout_u))),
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
                                .w(relative(ratio))
                                .rounded_full()
                                .when(is_exempt, |d| d.bg(p.warning))
                                .when(!paused_or_exempt, |d| {
                                    d.bg(linear_gradient(
                                        90.0,
                                        linear_color_stop(Hsla::from(p.live_bar_start), 0.0),
                                        linear_color_stop(Hsla::from(p.live_bar_end), 1.0),
                                    ))
                                }),
                        ),
                )
                .into_any_element(),
            hairline_divider(palette),
            div()
                .px(px(20.0))
                .py(px(14.0))
                .flex()
                .items_center()
                .gap(px(24.0))
                .child(
                    div()
                        .id("diag-metric-foreground")
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .tooltip(build_tooltip(
                            "Foreground window",
                            "Current active front window.",
                            p,
                        ))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_tertiary)
                                .child("FOREGROUND"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.text_primary)
                                        .truncate()
                                        .child(fg_proc.clone()),
                                )
                                .when(fg_fullscreen, |d| {
                                    d.child(quiet_tag("Fullscreen", p.warning, palette))
                                }),
                        ),
                )
                .child(div().w(px(1.0)).h(px(28.0)).bg(p.divider).flex_shrink_0())
                .child(
                    div()
                        .id("diag-metric-audio")
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .tooltip(build_tooltip(
                            "Active audio",
                            "Active Windows audio sessions currently playing sound.",
                            p,
                        ))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_tertiary)
                                .child("ACTIVE AUDIO"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(audio_summary_col)
                                .truncate()
                                .child(audio_summary_val),
                        ),
                )
                .child(div().w(px(1.0)).h(px(28.0)).bg(p.divider).flex_shrink_0())
                .child(
                    div()
                        .id("diag-metric-windows")
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .tooltip(build_tooltip(
                            "Open windows",
                            "Visible desktop windows eligible to minimize on idle.",
                            p,
                        ))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_tertiary)
                                .child("OPEN WINDOWS"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_primary)
                                .truncate()
                                .child(win_summary_val),
                        ),
                )
                .into_any_element(),
        ],
    );

    // ── 3. Audio Streams ────────────────────────────────────────────────────
    let audio_section = {
        let mut rows: Vec<AnyElement> = Vec::new();
        if audio_degraded {
            rows.push(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(p.warning))
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child("Audio probe unavailable — fallback mode active."),
                    )
                    .into_any_element(),
            );
        } else if audio_entries.is_empty() {
            rows.push(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .text_xs()
                    .text_color(p.text_tertiary)
                    .child("No active audio streams.")
                    .into_any_element(),
            );
        } else {
            let shown = audio_entries.len().min(8);
            for (idx, (name, peak)) in audio_entries.iter().take(shown).enumerate() {
                if idx > 0 {
                    rows.push(hairline_divider(palette));
                }
                let peak_str = peak.clone();
                let name_owned = name.clone();
                let row_tip = format!(
                    "Process: {name_owned}.exe · Active Windows audio session. Configure its rule under Apps & Rules."
                );
                rows.push(
                    div()
                        .id(SharedString::from(format!("diag-audio-row-{idx}")))
                        .px(px(16.0))
                        .py(px(10.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .hover(move |s| s.bg(p.bg_row_hover))
                        .tooltip(build_tooltip_owned(name_owned.clone(), row_tip, p))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(9.0))
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .w(px(5.0))
                                        .h(px(5.0))
                                        .rounded_full()
                                        .bg(p.info)
                                        .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.text_primary)
                                        .truncate()
                                        .child(name.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .flex_shrink_0()
                                .when(!peak_str.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .font_family(tokens::FONT_MONO)
                                            .text_xs()
                                            .text_color(p.text_tertiary)
                                            .child(peak_str),
                                    )
                                })
                                .child(quiet_tag("Audio", p.info, palette)),
                        )
                        .into_any_element(),
                );
            }
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .px(px(2.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_tertiary)
                            .child("AUDIO STREAMS"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_tertiary)
                            .child(format!("{} active", audio_entries.len())),
                    ),
            )
            .child(glass_card(palette, rows))
    };

    // ── 4. Visible Windows (Single-line only — ZERO double naming; .exe on hover!) ──
    let windows_section = {
        let mut rows: Vec<AnyElement> = Vec::new();
        if shell.telemetry.report.visible_windows.is_empty() {
            rows.push(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .text_xs()
                    .text_color(p.text_tertiary)
                    .child("Desktop is clear — no eligible open windows.")
                    .into_any_element(),
            );
        } else {
            let shown = shell.telemetry.report.visible_windows.len().min(10);
            for (idx, w) in shell
                .telemetry
                .report
                .visible_windows
                .iter()
                .take(shown)
                .enumerate()
            {
                if idx > 0 {
                    rows.push(hairline_divider(palette));
                }
                let is_fg = fg_proc.eq_ignore_ascii_case(&w.process_name)
                    && fg_title_opt.as_deref() == Some(w.title.as_str());
                let proc_name = w.process_name.clone();
                let display_name = if w.title.trim().is_empty() {
                    w.process_name.clone()
                } else {
                    w.title.clone()
                };
                let tip_body = format!(
                    "Process: {proc_name}.exe · Eligible to minimize on idle unless configured otherwise in Apps & Rules."
                );

                rows.push(
                    div()
                        .id(SharedString::from(format!("diag-window-row-{idx}")))
                        .px(px(16.0))
                        .py(px(10.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .hover(move |s| s.bg(p.bg_row_hover))
                        .tooltip(build_tooltip_owned(display_name.clone(), tip_body, p))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_primary)
                                .truncate()
                                .child(display_name),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .flex_shrink_0()
                                .when(is_fg && fg_fullscreen, |d| {
                                    d.child(quiet_tag("Fullscreen", p.warning, palette))
                                })
                                .when(is_fg && !fg_fullscreen, |d| {
                                    d.child(quiet_tag("Foreground", p.live_accent, palette))
                                })
                                .when(!is_fg, |d| {
                                    d.child(quiet_tag("Visible", p.text_tertiary, palette))
                                }),
                        )
                        .into_any_element(),
                );
            }

            if win_count > shown {
                rows.push(hairline_divider(palette));
                rows.push(
                    div()
                        .px(px(16.0))
                        .py(px(9.0))
                        .text_xs()
                        .text_color(p.text_tertiary)
                        .child(format!("… and {} more open windows", win_count - shown))
                        .into_any_element(),
                );
            }
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .px(px(2.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_tertiary)
                            .child("VISIBLE WINDOWS"),
                    )
                    .child(div().text_xs().text_color(p.text_tertiary).child(format!(
                        "{win_count} window{}",
                        if win_count == 1 { "" } else { "s" }
                    ))),
            )
            .child(glass_card(palette, rows))
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(top_header)
        .child(status_hero)
        .child(audio_section)
        .child(windows_section)
        .into_any_element()
}
