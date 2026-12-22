// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 4: Diagnostics — Protection service live pill, 3-tile activity & idle monitor,
// visible windows & audio list, Installed startup/uninstall or Portable status card,
// and collapsed opt-in Debug mode drawer (zero-create Open Debug Log).

use crate::components::glass_card::{glass_card, glass_section, status_pill};
use crate::components::segmented::render_segmented_bar;
use crate::components::tooltip::{build_tooltip, build_tooltip_owned, info_badge};
use crate::shell::{OLEDProtectShell, format_mm_ss};
use crate::state::ModalKind;
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{
    AnyElement, Context, FontWeight, Hsla, Rgba, div, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};
use oledprotect_core::{logger, platform};

const LOG_SIZE_KB: [u32; 5] = [128, 256, 512, 1024, 2048];
const LOG_SIZE_LABELS: [&str; 5] = ["128 KB", "256 KB", "512 KB", "1 MB", "2 MB"];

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

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

pub fn render_diagnostics_page(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;

    // ── 1. Protection Service Header Pill + Refresh ─────────────────────────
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
        .unwrap_or(false);

    let service_tip_title = "Protection service";
    let service_tip_body = if daemon_connected {
        format!(
            "Background Win32 tray daemon is active (PID {daemon_pid}) using 0 MB GPU VRAM. Settings reads live state from lock-free shared memory ({}) in < 1 µs.",
            shell.profile.shm_mapping_name()
        )
    } else {
        format!(
            "Background tray daemon is not connected on {}. Settings is monitoring locally until you start the tray daemon.",
            shell.profile.shm_mapping_name()
        )
    };
    let service_tip_hover = service_tip_body.clone();

    let service_header = div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .id("diag-service-pill")
                .flex()
                .items_center()
                .gap(px(10.0))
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
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_tertiary)
                        .child("PROTECTION SERVICE"),
                )
                .child(if daemon_connected {
                    status_pill(
                        "Active · 0 MB GPU",
                        p.success,
                        p.success_soft,
                        p.success_border,
                    )
                } else {
                    status_pill(
                        "Not running",
                        p.text_secondary,
                        p.bg_control,
                        p.border_subtle,
                    )
                }),
        )
        .child(
            div()
                .id("diag-refresh-btn")
                .h(px(30.0))
                .px(px(12.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.bg_control)
                .border_1()
                .border_color(p.border_hairline)
                .flex()
                .items_center()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_primary)
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
                .tooltip(build_tooltip(
                    "Refresh now",
                    "Re-scan live idle timer, visible windows, audio telemetry, and debug log state off-thread.",
                    p,
                ))
                .on_hover(cx.listener(|this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(
                            "REFRESH NOW",
                            "Re-scan live idle timer, visible windows, audio telemetry, and debug log state off-thread.",
                            cx,
                        );
                    }
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_telemetry_now(cx);
                }))
                .child("↻ Refresh"),
        );

    // ── 2. Live 3-Tile Activity & Idle Monitor ──────────────────────────────
    let idle = shell.effective_idle_secs();
    let os_idle = shell.effective_os_idle_secs();
    let phantoms = shell.effective_phantom_count();
    let timeout_u = shell.config.idle_timeout_seconds.max(10);
    let timeout_f = f64::from(timeout_u);
    let ratio = (idle / timeout_f).clamp(0.0, 1.0) as f32;

    let (exempt_val, exempt_sub, exempt_col) = if shell.local_paused {
        (
            "Paused".to_string(),
            "Manual 1h pause active".to_string(),
            p.warning,
        )
    } else if shell.telemetry.report.exempt {
        let first = shell
            .telemetry
            .report
            .reasons
            .first()
            .cloned()
            .unwrap_or_else(|| "Active session".to_string());
        ("Exempt".to_string(), first, p.warning)
    } else {
        (
            "Guarding".to_string(),
            "Ready to protect".to_string(),
            p.accent,
        )
    };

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
            .map(|t| (t.process_name.clone(), "active".to_string()))
            .collect()
    };

    let audio_degraded = audio_degraded || shell.telemetry.report.audio_degraded;

    let (audio_val, audio_sub, audio_col) = if audio_degraded {
        (
            "Degraded".to_string(),
            "WASAPI audio probe unavailable".to_string(),
            p.warning,
        )
    } else if audio_entries.is_empty() {
        (
            "None active".to_string(),
            "No audible render sessions".to_string(),
            p.success,
        )
    } else if audio_entries.len() == 1 {
        (
            audio_entries[0].0.clone(),
            "1 active audio stream".to_string(),
            p.info,
        )
    } else {
        (
            format!("{} streams", audio_entries.len()),
            audio_entries
                .iter()
                .take(2)
                .map(|(n, _)| n.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            p.info,
        )
    };

    let idle_sub = if phantoms > 0 {
        format!("{phantoms} phantom filtered · OS {os_idle:.0}s")
    } else {
        format!("0 phantoms · OS {os_idle:.0}s")
    };

    let render_tile = |id: &'static str,
                       eyebrow: &'static str,
                       value: String,
                       sub: String,
                       accent_col: Rgba,
                       tip: &'static str,
                       bar_ratio: Option<f32>,
                       cx: &mut Context<OLEDProtectShell>|
     -> AnyElement {
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .rounded(tokens::RADIUS_CARD)
            .bg(linear_gradient(
                180.0,
                linear_color_stop(Hsla::from(p.bg_card_top), 0.0),
                linear_color_stop(Hsla::from(p.bg_card_bottom), 1.0),
            ))
            .border_1()
            .border_color(p.border_hairline)
            .shadow(p.card_shadows())
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .tooltip(build_tooltip(eyebrow, tip, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(eyebrow.to_uppercase(), tip, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_tertiary)
                            .truncate()
                            .child(eyebrow.to_uppercase()),
                    )
                    .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(accent_col)),
            )
            .child(
                div()
                    .font_family(tokens::FONT_MONO)
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(accent_col)
                    .truncate()
                    .child(value),
            )
            .when_some(bar_ratio, |d, r| {
                d.child(
                    div()
                        .w_full()
                        .h(px(4.0))
                        .rounded_full()
                        .bg(p.slider_track)
                        .overflow_hidden()
                        .child(div().h_full().w(relative(r)).rounded_full().bg(accent_col)),
                )
            })
            .child(
                div()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .truncate()
                    .child(sub),
            )
            .into_any_element()
    };

    let telemetry_strip = div()
        .w_full()
        .flex()
        .items_stretch()
        .gap(px(10.0))
        .child(render_tile(
            "diag-tile-idle",
            "Idle time",
            format!("{} / {}", format_mm_ss(idle as u32), format_mm_ss(timeout_u)),
            idle_sub,
            p.accent,
            "Genuine human idle time tracked via Win32 Raw Input (filtering 0-pixel USB/HID resets and optical jitter) compared against your Idle timer.",
            Some(ratio),
            cx,
        ))
        .child(render_tile(
            "diag-tile-exemption",
            "Exemption",
            exempt_val,
            exempt_sub,
            exempt_col,
            "Reports whether OLEDProtect is actively guarding, manually paused, or deferring sweeps for a game, video, call, or recording.",
            None,
            cx,
        ))
        .child(render_tile(
            "diag-tile-audio",
            "Active audio",
            audio_val,
            audio_sub,
            audio_col,
            "Active WASAPI audio sessions reported by the background tray daemon over shared memory (or local telemetry when daemon is disconnected).",
            None,
            cx,
        ));

    // ── 3. Collapsible Visible Windows & Audio Sessions List ────────────────
    let win_count = shell.telemetry.report.visible_windows.len();
    let audio_count = audio_entries.len();
    let live_summary = format!(
        "{win_count} window{} · {audio_count} audio",
        if win_count == 1 { "" } else { "s" }
    );

    let live_header = shell.render_expander_header(
        "diag-live-lists-header",
        "Visible windows & audio",
        live_summary,
        "Inspect currently visible desktop windows eligible for OLED sweeps and active WASAPI audio sessions.",
        shell.expand_live_lists,
        palette,
        |this, cx| {
            this.expand_live_lists = !this.expand_live_lists;
            cx.notify();
        },
        cx,
    );

    let mut live_children: Vec<AnyElement> = vec![live_header];
    if shell.expand_live_lists {
        live_children.push(
            div()
                .mx(px(16.0))
                .h(px(1.0))
                .bg(p.border_subtle)
                .into_any_element(),
        );

        let fg_text = match &shell.telemetry.report.foreground {
            Some(fg) => format!(
                "{}{} — {}",
                fg.process_name,
                if fg.is_fullscreen {
                    " [Fullscreen]"
                } else {
                    ""
                },
                fg.title
            ),
            None => "Desktop / None".to_string(),
        };

        let mut list_body = div()
            .px(px(16.0))
            .py(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_tertiary)
                            .child("FOREGROUND"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .truncate()
                            .child(fg_text),
                    ),
            );

        if !audio_entries.is_empty() {
            let mut audio_col_box = div().flex().flex_col().gap(px(3.0)).child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.info)
                    .child("ACTIVE AUDIO SESSIONS"),
            );
            for (name, peak) in audio_entries.iter().take(6) {
                let line = if peak.is_empty() {
                    format!("• {name}")
                } else {
                    format!("• {name} ({peak})")
                };
                audio_col_box = audio_col_box.child(
                    div()
                        .text_xs()
                        .text_color(p.text_secondary)
                        .truncate()
                        .child(line),
                );
            }
            list_body = list_body.child(audio_col_box);
        }

        let mut win_box = div().flex().flex_col().gap(px(3.0)).child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_tertiary)
                .child(format!("VISIBLE WINDOWS ({win_count})")),
        );
        if shell.telemetry.report.visible_windows.is_empty() {
            win_box = win_box.child(
                div()
                    .text_xs()
                    .text_color(p.text_tertiary)
                    .child("Desktop is clear (no eligible open windows)."),
            );
        } else {
            for w in shell.telemetry.report.visible_windows.iter().take(8) {
                win_box = win_box.child(
                    div()
                        .text_xs()
                        .text_color(p.text_secondary)
                        .truncate()
                        .child(format!("• [{}]  {}", w.process_name, w.title)),
                );
            }
            if win_count > 8 {
                win_box = win_box.child(
                    div()
                        .text_xs()
                        .text_color(p.text_tertiary)
                        .child(format!("… and {} more", win_count - 8)),
                );
            }
        }

        live_children.push(list_body.child(win_box).into_any_element());
    }

    let live_drawer = glass_card(palette, live_children);

    // ── 4. OS Integration (Installed) OR Calm Portable Mode Card ────────────
    let tray_toggle_row = shell.render_toggle_row(
        "diag-tray-icon",
        "Show tray icon",
        "Keep OLEDProtect's monitor icon visible in the system tray.",
        "Displays OLEDProtect's 0 MB GPU VRAM tray icon for quick pause, sweep, and Settings access (showTrayIcon).",
        shell.config.show_tray_icon,
        palette,
        |this, _win, cx| {
            let next = !this.config.show_tray_icon;
            this.commit_config_change(
                if next {
                    "Show tray icon ON"
                } else {
                    "Show tray icon OFF"
                },
                move |cfg| cfg.show_tray_icon = next,
                cx,
            );
        },
        cx,
    );

    let os_section = if shell.profile.allow_os_integration() {
        let startup_sub = if shell.startup_busy {
            "Updating Windows logon task..."
        } else {
            "Launch OLEDProtect automatically when you sign in."
        };
        glass_section(
            "Windows integration",
            palette,
            vec![
                shell.render_toggle_row(
                    "diag-startup-toggle",
                    "Start with Windows",
                    startup_sub,
                    "Registers a clean per-user Windows Task Scheduler logon task (OLEDProtect_AutoStart) via native COM ITaskService — zero admin rights and zero HKLM or HKCU\\Run registry writes.",
                    shell.startup_enabled,
                    palette,
                    |this, _win, cx| {
                        this.toggle_startup(cx);
                    },
                    cx,
                ),
                tray_toggle_row,
                shell.render_action_row(
                    "diag-uninstall-action",
                    "Uninstall OLEDProtect",
                    "Stop protection, restore taskbar auto-hide, and remove installed files.",
                    "Uninstall OLEDProtect…",
                    "Opens a confirmation dialog before launching clean uninstall: removes OLEDProtect_AutoStart, restores your original taskbar auto-hide from backup_state.json, and deletes all installed files.",
                    false,
                    true,
                    palette,
                    |this, _win, cx| {
                        this.active_modal = Some(ModalKind::Uninstall);
                        cx.notify();
                    },
                    cx,
                ),
            ],
        )
    } else {
        let portable_tip = "OLEDProtect Portable stores optional config next to the executable in an isolated namespace and never writes to the Windows Registry, Task Scheduler, or Start Menu.";
        let portable_card_row = div()
            .id("diag-portable-card")
            .mx(px(6.0))
            .my(px(4.0))
            .px(px(12.0))
            .py(px(12.0))
            .rounded(tokens::RADIUS_CONTROL)
            .bg(p.badge_portable_bg)
            .border_1()
            .border_color(p.badge_portable_border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .tooltip(build_tooltip("Portable mode", portable_tip, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover("PORTABLE MODE", portable_tip, cx);
                }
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
                                    .text_color(p.badge_portable_text)
                                    .child("Portable mode"),
                            )
                            .child(info_badge(p)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child("Running standalone without changing Windows settings."),
                    ),
            )
            .child(status_pill(
                "Zero OS writes",
                p.badge_portable_text,
                p.bg_card_recessed,
                p.badge_portable_border,
            ))
            .into_any_element();

        glass_section(
            "Portable runtime",
            palette,
            vec![portable_card_row, tray_toggle_row],
        )
    };

    // ── 5. Collapsed Opt-In Debug Mode Drawer (Zero-Log Default) ────────────
    let mut best_log = 2usize;
    let mut best_diff = i64::MAX;
    for (i, &kb) in LOG_SIZE_KB.iter().enumerate() {
        let diff = (i64::from(shell.config.max_log_size_kb) - i64::from(kb)).abs();
        if diff < best_diff {
            best_diff = diff;
            best_log = i;
        }
    }

    let debug_active = logger::is_logging_active(shell.profile.debug_cli, shell.config.log_enabled);
    let debug_summary = if shell.profile.debug_cli {
        format!("ON (--debug) · {}", LOG_SIZE_LABELS[best_log])
    } else if shell.config.log_enabled {
        format!("ON · {}", LOG_SIZE_LABELS[best_log])
    } else {
        "OFF (zero logs)".to_string()
    };

    let debug_header = shell.render_expander_header(
        "expander-debug-header",
        "Debug mode",
        debug_summary,
        "Zero logs are written by default. Enable Debug mode here or pass --debug on the command line to record bounded rotating diagnostic logs.",
        shell.expand_debug,
        palette,
        |this, cx| {
            this.expand_debug = !this.expand_debug;
            cx.notify();
        },
        cx,
    );

    let mut debug_children: Vec<AnyElement> = vec![debug_header];
    if shell.expand_debug {
        let divider = || {
            div()
                .mx(px(16.0))
                .h(px(1.0))
                .bg(p.border_subtle)
                .into_any_element()
        };

        debug_children.push(divider());

        // --debug CLI info banner
        let cli_banner_tip = "Starting OLEDProtect.exe --debug (or OLEDProtect-Portable.exe --debug) enables diagnostic logging for that session even when Save debug logs is OFF.";
        debug_children.push(
            div()
                .id("diag-debug-cli-banner")
                .mx(px(12.0))
                .my(px(8.0))
                .px(px(12.0))
                .py(px(9.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.bg_card_recessed)
                .border_1()
                .border_color(if debug_active {
                    p.info_border
                } else {
                    p.border_hairline
                })
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .tooltip(build_tooltip("CLI --debug flag", cli_banner_tip, p))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover("CLI --DEBUG FLAG", cli_banner_tip, cx);
                    }
                }))
                .child(
                    div()
                        .text_xs()
                        .text_color(p.text_secondary)
                        .child("Tip: Start with --debug for one-session troubleshooting without leaving logging on."),
                )
                .when(shell.profile.debug_cli, |d| {
                    d.child(status_pill(
                        "--debug active",
                        p.info,
                        p.info_soft,
                        p.info_border,
                    ))
                })
                .into_any_element(),
        );

        debug_children.push(shell.render_toggle_row(
            "diag-log-enabled",
            "Save debug logs",
            "Record diagnostic sweeps and reloads to oledprotect-debug.log.",
            "Off by default (zero-log invariant). When enabled, writes bounded rotating logs to oledprotect-debug.log on a non-blocking background thread.",
            shell.config.log_enabled,
            palette,
            |this, _win, cx| {
                let next = !this.config.log_enabled;
                this.commit_config_change(
                    if next {
                        "Save debug logs ON"
                    } else {
                        "Save debug logs OFF"
                    },
                    move |cfg| cfg.log_enabled = next,
                    cx,
                );
            },
            cx,
        ));

        debug_children.push(divider());

        let log_opts: &[(&str, &str)] = &[
            ("128 KB", "Compact 128 KB cap before rotating to .old."),
            ("256 KB", "Small 256 KB cap before rotating to .old."),
            ("512 KB", "Default 512 KB cap before rotating to .old."),
            ("1 MB", "1024 KB troubleshooting log cap."),
            ("2 MB", "2048 KB extended troubleshooting log cap."),
        ];
        let size_title = "Max log size";
        let size_tip = "Maximum size of oledprotect-debug.log (maxLogSizeKB) before automatically rotating to .old. Default: 512 KB.";

        debug_children.push(
            div()
                .id("diag-log-size-row")
                .mx(px(6.0))
                .my(px(2.0))
                .px(px(12.0))
                .py(px(10.0))
                .rounded(tokens::RADIUS_CONTROL)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .hover(move |s| s.bg(p.bg_row_hover))
                .tooltip(build_tooltip(size_title, size_tip, p))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(size_title.to_uppercase(), size_tip, cx);
                    }
                }))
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
                                .child(size_title),
                        )
                        .child(info_badge(p)),
                )
                .child(render_segmented_bar(
                    "seg-max-log-size",
                    log_opts,
                    Some(best_log),
                    palette,
                    OLEDProtectShell::on_component_hover,
                    |idx, _win, cx| {
                        let kb = LOG_SIZE_KB[idx];
                        let lbl = LOG_SIZE_LABELS[idx];
                        OLEDProtectShell::with_shell(cx, |this, cx| {
                            this.commit_config_change(
                                format!("Max log size -> {lbl}"),
                                move |cfg| cfg.max_log_size_kb = kb,
                                cx,
                            );
                        });
                    },
                ))
                .into_any_element(),
        );

        debug_children.push(divider());

        // Zero-create Open Debug Log button + Open folder button
        let log_exists = shell.telemetry.debug_log_exists;
        let log_bytes = shell.telemetry.debug_log_bytes;
        let open_log_label = if log_exists {
            format!("Open Debug Log ({})", format_bytes(log_bytes))
        } else {
            "Open Debug Log".to_string()
        };
        let open_log_tip = if log_exists {
            format!(
                "Opens {} in Notepad.",
                shell.profile.debug_log_path.display()
            )
        } else {
            "No debug log file exists yet. Enable Save debug logs or launch with --debug to create one — OLEDProtect never creates empty log files.".to_string()
        };
        let open_log_hover = open_log_tip.clone();
        let open_dir_tip = format!(
            "Opens {} in Windows File Explorer.",
            shell.profile.data_dir.display()
        );
        let open_dir_hover = open_dir_tip.clone();

        let open_log_btn = div()
            .id("diag-open-debug-log-btn")
            .h(px(32.0))
            .px(px(13.0))
            .rounded(tokens::RADIUS_CONTROL)
            .border_1()
            .flex()
            .items_center()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .when(log_exists, |d| {
                d.bg(p.bg_control)
                    .border_color(p.border_hairline)
                    .text_color(p.text_primary)
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
            })
            .when(!log_exists, |d| {
                d.bg(p.bg_control_disabled)
                    .border_color(p.border_hairline)
                    .text_color(p.text_disabled)
            })
            .tooltip(build_tooltip_owned(
                "Open Debug Log".to_string(),
                open_log_tip,
                p,
            ))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover("OPEN DEBUG LOG", open_log_hover.clone(), cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.telemetry.debug_log_exists {
                    return;
                }
                let path = this.profile.debug_log_path.clone();
                cx.background_executor()
                    .spawn(async move {
                        // Strict zero-create guard: only open if file actually exists.
                        if path.exists() {
                            platform::open_file_in_notepad(&path);
                        }
                    })
                    .detach();
            }))
            .child(open_log_label);

        let open_folder_btn = div()
            .id("diag-open-folder-btn")
            .h(px(32.0))
            .px(px(13.0))
            .rounded(tokens::RADIUS_CONTROL)
            .bg(p.bg_control)
            .border_1()
            .border_color(p.border_hairline)
            .flex()
            .items_center()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.text_primary)
            .cursor_pointer()
            .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
            .tooltip(build_tooltip_owned(
                "Open folder".to_string(),
                open_dir_tip,
                p,
            ))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover("OPEN FOLDER", open_dir_hover.clone(), cx);
                }
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                let dir = this.profile.data_dir.clone();
                cx.background_executor()
                    .spawn(async move {
                        if dir.exists() {
                            platform::open_folder_in_explorer(&dir);
                        }
                    })
                    .detach();
            }))
            .child("Open folder");

        debug_children.push(
            div()
                .id("diag-debug-actions-row")
                .mx(px(6.0))
                .my(px(4.0))
                .px(px(12.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(open_log_btn)
                .child(open_folder_btn)
                .into_any_element(),
        );
    }

    let debug_drawer = glass_card(palette, debug_children);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(service_header)
        .child(telemetry_strip)
        .child(live_drawer)
        .child(os_section)
        .child(debug_drawer)
        .into_any_element()
}
