// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 4: Live Telemetry — Calm editorial Pure #000000 OLED live monitor with unified Status Hero
// (countdown + 2px hairline progress + quiet inline signal metrics) and hairline-divided Activity
// Breakdown for active WASAPI audio streams and visible desktop windows.
// System preferences (Debug mode, Start with Windows, Tray icon, Uninstall) live in Settings Menu.

use crate::components::glass_card::{glass_card, hairline_divider, quiet_tag};
use crate::components::tooltip::{build_tooltip, build_tooltip_owned};
use crate::icons::{self, IconKind};
use crate::shell::{OLEDProtectShell, format_mm_ss};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px, relative};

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

    // ── 1. Quiet Protection Service Bar + Refresh ───────────────────────────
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

    let service_tip_title = "Protection service";
    let service_tip_body = if daemon_connected {
        format!(
            "Background Win32 tray daemon is active (PID {daemon_pid}) using 0 MB GPU VRAM. Live monitor reads shared memory ({}) lock-free in < 1 µs.",
            shell.profile.shm_mapping_name()
        )
    } else {
        format!(
            "Background tray daemon is not connected on {}. Live monitor is sampling locally until the tray daemon starts.",
            shell.profile.shm_mapping_name()
        )
    };
    let service_tip_hover = service_tip_body.clone();

    let service_status_label = if daemon_connected {
        "Service active · 0 MB GPU VRAM"
    } else {
        "Local monitor · Tray daemon offline"
    };

    let service_bar = div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .id("diag-service-status")
                .flex()
                .items_center()
                .gap(px(8.0))
                .tooltip(build_tooltip_owned(
                    service_tip_title.to_string(),
                    service_tip_body,
                    p,
                ))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(
                            service_tip_title.to_uppercase(),
                            service_tip_hover.clone(),
                            cx,
                        );
                    }
                }))
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded_full()
                        .bg(if daemon_connected {
                            p.accent
                        } else {
                            p.text_tertiary
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_secondary)
                        .child(service_status_label),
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
                    "Refresh telemetry",
                    "Re-scan live idle timer, visible windows, and active WASAPI audio sessions off-thread.",
                    p,
                ))
                .on_hover(cx.listener(|this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(
                            "REFRESH TELEMETRY",
                            "Re-scan live idle timer, visible windows, and active WASAPI audio sessions off-thread.",
                            cx,
                        );
                    }
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_telemetry_now(cx);
                }))
                .child(icons::icon(IconKind::Refresh, 13.0, p.text_secondary))
                .child("Refresh"),
        );

    // ── 2. Editorial Status Hero Panel ──────────────────────────────────────
    let idle = shell.effective_idle_secs();
    let os_idle = shell.effective_os_idle_secs();
    let phantoms = shell.effective_phantom_count();
    let timeout_u = shell.config.idle_timeout_seconds.max(10);
    let timeout_f = f64::from(timeout_u);
    let ratio = (idle / timeout_f).clamp(0.0, 1.0) as f32;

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

    let (state_eyebrow, state_headline, state_sub, state_dot_col, state_headline_col, progress_col) =
        if shell.local_paused {
            (
                "PROTECTION PAUSED",
                "Paused",
                "Manual 1-hour pause active — windows stay open until resumed.".to_string(),
                p.warning,
                p.warning,
                p.warning,
            )
        } else if shell.telemetry.report.exempt {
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
                first,
                p.warning,
                p.warning,
                p.warning,
            )
        } else {
            let sub = if audio_entries.len() == 1 {
                format!(
                    "Ready to protect · {} audio active (non-blocking)",
                    audio_entries[0].0
                )
            } else {
                "Watching for idle time · Ready to protect".to_string()
            };
            (
                "LIVE STATUS",
                "Guarding",
                sub,
                p.accent,
                p.text_primary,
                p.accent,
            )
        };

    let idle_footnote = if phantoms > 0 {
        format!("OS idle {os_idle:.0}s · {phantoms} phantom filtered")
    } else {
        format!("OS idle {os_idle:.0}s · Raw input clean")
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

    let hero_tip = "Tracks genuine human idle time via Win32 Raw Input (filtering 0-pixel USB/HID resets) and compares it against your Idle timer while respecting active exemptions.";
    let fg_tip = "Current active foreground window inspected for fullscreen gaming, video playback, and app exemption rules.";
    let audio_tip = "Active WASAPI render sessions reported by the background tray daemon over lock-free shared memory.";
    let win_tip = "Visible desktop windows currently eligible to be minimized once the idle timer completes (excluding Never Minimize rules).";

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
                .tooltip(build_tooltip("Live status", hero_tip, p))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover("LIVE STATUS", hero_tip, cx);
                    }
                }))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .justify_between()
                        .gap(px(20.0))
                        // Left: status dot + state headline + calm subtitle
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
                                        .gap(px(7.0))
                                        .child(
                                            div()
                                                .w(px(6.0))
                                                .h(px(6.0))
                                                .rounded_full()
                                                .bg(state_dot_col),
                                        )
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
                                        .font_family(tokens::FONT_DISPLAY)
                                        .text_xl()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(state_headline_col)
                                        .child(state_headline),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_secondary)
                                        .truncate()
                                        .child(state_sub),
                                ),
                        )
                        // Right: crisp tabular countdown + whisper footnote
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_end()
                                .gap(px(4.0))
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_baseline()
                                        .gap(px(5.0))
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
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_tertiary)
                                        .whitespace_nowrap()
                                        .child(idle_footnote),
                                ),
                        ),
                )
                // Delicate 2px hairline progress track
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
                                .bg(progress_col),
                        ),
                )
                .into_any_element(),
            hairline_divider(palette),
            // Quiet inline 3-column typographic summary strip (zero nested boxes)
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
                        .tooltip(build_tooltip("Foreground window", fg_tip, p))
                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                            if *hovered {
                                this.set_hover("FOREGROUND WINDOW", fg_tip, cx);
                            }
                        }))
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
                        .tooltip(build_tooltip("Active audio", audio_tip, p))
                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                            if *hovered {
                                this.set_hover("ACTIVE AUDIO", audio_tip, cx);
                            }
                        }))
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
                        .tooltip(build_tooltip("Open windows", win_tip, p))
                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                            if *hovered {
                                this.set_hover("OPEN WINDOWS", win_tip, cx);
                            }
                        }))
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

    // ── 3. Activity Breakdown: Active Audio Streams ─────────────────────────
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
                            .child("WASAPI audio probe unavailable — fallback mode active."),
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
                    .child("No active audio streams — idle countdown runs normally.")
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
                    "{name_owned} currently has an active WASAPI audio render session. Configure whether it pauses or allows OLED sleep under Apps & Rules."
                );
                let row_tip_hover = row_tip.clone();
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
                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                            if *hovered {
                                this.set_hover(
                                    name_owned.to_uppercase(),
                                    row_tip_hover.clone(),
                                    cx,
                                );
                            }
                        }))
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
            .gap(px(10.0))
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

    // ── 4. Activity Breakdown: Visible Windows ──────────────────────────────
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
                let title_str = if w.title.trim().is_empty() {
                    w.process_name.clone()
                } else {
                    w.title.clone()
                };
                let tip_title = proc_name.clone();
                let tip_body = format!(
                    "Visible desktop window owned by {proc_name} (\"{title_str}\"). Eligible to minimize on idle unless listed under Never Minimize."
                );
                let tip_hover = tip_body.clone();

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
                        .tooltip(build_tooltip_owned(tip_title.clone(), tip_body, p))
                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                            if *hovered {
                                this.set_hover(tip_title.to_uppercase(), tip_hover.clone(), cx);
                            }
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.text_primary)
                                        .truncate()
                                        .child(title_str),
                                )
                                .child(
                                    div()
                                        .font_family(tokens::FONT_MONO)
                                        .text_xs()
                                        .text_color(p.text_tertiary)
                                        .truncate()
                                        .child(proc_name),
                                ),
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
                                    d.child(quiet_tag("Foreground", p.accent, palette))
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
            .gap(px(10.0))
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
        .gap(px(18.0))
        .child(service_bar)
        .child(status_hero)
        .child(audio_section)
        .child(windows_section)
        .into_any_element()
}
