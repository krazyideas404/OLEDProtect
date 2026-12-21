// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 4: System & Live — 3-tile Live Diagnostics Strip, Exemptions/Foreground/Daemon IPC/Windows,
// Visual 3-card OLED Glass & Mica Surface Selector, Boot Startup & Confirmed Install/Uninstall,
// and System Tray + Collapsible Logging Expander.

use crate::config::{UiMaterial, append_log};
use crate::installer;
use crate::platform;
use crate::ui::components::glass_card::{glass_card, glass_section, status_pill};
use crate::ui::components::segmented::render_segmented_bar;
use crate::ui::components::tooltip::{build_tooltip, build_tooltip_owned, info_badge};
use crate::ui::shell::{StillGuardShell, format_mm_ss};
use crate::ui::state::ModalKind;
use crate::ui::theme::ThemePalette;
use crate::ui::tokens;
use gpui::{
    AnyElement, Context, FontWeight, Hsla, Rgba, SharedString, div, linear_color_stop,
    linear_gradient, prelude::*, px, relative,
};

const LOG_SIZE_KB: [u32; 5] = [128, 256, 512, 1024, 2048];
const LOG_SIZE_LABELS: [&str; 5] = ["128 KB", "256 KB", "512 KB", "1 MB", "2 MB"];

pub fn render_system_live_page(
    shell: &StillGuardShell,
    palette: &ThemePalette,
    cx: &mut Context<StillGuardShell>,
) -> AnyElement {
    let p = *palette;

    // ── 1. Top 3-Tile Live Diagnostics Telemetry Strip ──────────────────────
    let idle = shell.effective_idle_secs();
    let os_idle = shell.effective_os_idle_secs();
    let phantoms = shell.effective_phantom_count();
    let timeout_u = shell.config.idle_timeout_seconds.max(10);
    let timeout_f = f64::from(timeout_u);
    let ratio = (idle / timeout_f).clamp(0.0, 1.0) as f32;

    let (state_val, state_sub, state_col) = if shell.local_paused {
        ("Paused", "Manual 1h pause active", p.warning)
    } else if shell.telemetry.report.is_exempt_active {
        ("Exempt", "Live media/session active", p.warning)
    } else {
        ("Guarding", "Actively counting idle", p.accent)
    };

    let would_min = !shell.local_paused
        && !shell.telemetry.report.is_exempt_active
        && idle >= timeout_f
        && !shell.telemetry.report.visible_windows.is_empty();

    let raw_active = platform::is_raw_input_tracker_active();
    let (signal_val, signal_sub, signal_col) = if !raw_active {
        (
            "OS Fallback".to_string(),
            format!("GetLastInputInfo · {os_idle:.0}s"),
            p.text_secondary,
        )
    } else if idle >= 3.0 && os_idle < 1.5 {
        (
            format!("{phantoms} Filtered"),
            format!("Blocking OS resets (OS={os_idle:.1}s)"),
            p.accent,
        )
    } else if phantoms > 0 {
        (
            format!("{phantoms} Filtered"),
            format!("Raw Input · OS={os_idle:.0}s"),
            p.info,
        )
    } else {
        (
            "Raw Clean".to_string(),
            format!("0 phantoms · OS={os_idle:.0}s"),
            p.success,
        )
    };

    let render_tile = |id: &'static str,
                       eyebrow: &'static str,
                       value: String,
                       sub: String,
                       accent_col: Rgba,
                       tip: &'static str,
                       bar_ratio: Option<f32>,
                       cx: &mut Context<StillGuardShell>|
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
                        .child(
                            div()
                                .h_full()
                                .w(relative(r))
                                .rounded_full()
                                .bg(accent_col),
                        ),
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
            "tile-protection-state",
            "Protection State",
            state_val.to_string(),
            state_sub.to_string(),
            state_col,
            "Reports whether StillGuard is actively counting down idle time, paused manually, or holding back due to an active smart exemption.",
            None,
            cx,
        ))
        .child(render_tile(
            "tile-idle-countdown",
            "Idle Countdown",
            format!("{} / {}", format_mm_ss(idle as u32), format_mm_ss(timeout_u)),
            if would_min {
                "Ready to sweep now".to_string()
            } else {
                format!("{} visible window(s)", shell.telemetry.report.visible_windows.len())
            },
            p.accent,
            "Live elapsed genuine idle time compared against your configured Idle Timeout. Auto-refreshes every 1 second off the UI thread.",
            Some(ratio),
            cx,
        ))
        .child(render_tile(
            "tile-signal-filter",
            "Idle Signal Filter",
            signal_val,
            signal_sub,
            signal_col,
            "StillGuard uses Win32 Raw Input (WM_INPUT) to track real mouse moves (>= 4 px), clicks, and keystrokes while ignoring phantom 0-pixel HID spam and optical micro-jitter.",
            None,
            cx,
        ));

    // ── 2. Live Runtime Details + Daemon IPC + Visible App Windows ──────────
    let metric_row = |id: &'static str,
                      label: &'static str,
                      value: String,
                      value_col: Rgba,
                      explanation: &'static str,
                      cx: &mut Context<StillGuardShell>|
     -> AnyElement {
        div()
            .id(id)
            .mx(px(6.0))
            .my(px(2.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(tokens::RADIUS_CONTROL)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(14.0))
            .hover(move |s| s.bg(p.bg_row_hover))
            .tooltip(build_tooltip(label, explanation, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(label.to_uppercase(), explanation, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(label),
                    )
                    .child(info_badge(p)),
            )
            .child(
                div()
                    .min_w_0()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(value_col)
                    .truncate()
                    .child(value),
            )
            .into_any_element()
    };

    let exempt_text = if shell.telemetry.report.reasons.is_empty() {
        "None — ready to protect on idle".to_string()
    } else {
        shell.telemetry.report.reasons.join(", ")
    };

    let fg_text = match &shell.telemetry.report.foreground {
        Some(fg) => format!(
            "{}{} — {}",
            fg.process_name,
            if fg.is_fullscreen { " [Fullscreen]" } else { "" },
            fg.title
        ),
        None => "Desktop / None".to_string(),
    };

    let (daemon_text, daemon_col) = if shell.telemetry.daemon_connected {
        let pid = shell
            .telemetry
            .daemon_state
            .as_ref()
            .map(|s| s.daemon_pid)
            .unwrap_or(0);
        (
            format!("Connected · PID {pid} · 0.0 MB GPU VRAM"),
            p.success,
        )
    } else {
        (
            "Tray daemon not running (0.0 MB GPU VRAM when active)".to_string(),
            p.text_secondary,
        )
    };

    let win_count = shell.telemetry.report.visible_windows.len();
    let mut win_list = div()
        .id("live-visible-windows")
        .mx(px(6.0))
        .my(px(2.0))
        .px(px(12.0))
        .py(px(10.0))
        .rounded(tokens::RADIUS_CONTROL)
        .flex()
        .flex_col()
        .gap(px(5.0))
        .hover(move |s| s.bg(p.bg_row_hover))
        .tooltip(build_tooltip(
            "Visible Application Windows",
            "Windows currently open on your desktop that StillGuard will minimize when idle (excluding apps in Never Minimize).",
            p,
        ))
        .on_hover(cx.listener(|this, hovered, _, cx| {
            if *hovered {
                this.set_hover(
                    "VISIBLE APPLICATION WINDOWS",
                    "Windows currently open on your desktop that StillGuard will minimize when idle (excluding apps in Never Minimize).",
                    cx,
                );
            }
        }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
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
                                .child(format!("Visible App Windows ({win_count})")),
                        )
                        .child(info_badge(p)),
                )
                .child(status_pill(
                    if win_count == 0 {
                        "Desktop Clear"
                    } else {
                        "Monitored"
                    },
                    if win_count == 0 {
                        p.success
                    } else {
                        p.info
                    },
                    if win_count == 0 {
                        p.success_soft
                    } else {
                        p.info_soft
                    },
                    if win_count == 0 {
                        p.success_border
                    } else {
                        p.info_border
                    },
                )),
        );

    if shell.telemetry.report.visible_windows.is_empty() {
        win_list = win_list.child(
            div()
                .text_xs()
                .text_color(p.text_tertiary)
                .child("Desktop is currently clear (no eligible visible application windows)."),
        );
    } else {
        for w in shell.telemetry.report.visible_windows.iter().take(6) {
            win_list = win_list.child(
                div()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .truncate()
                    .child(format!("• [{}]  {}", w.process_name, w.title)),
            );
        }
        if win_count > 6 {
            win_list = win_list.child(
                div()
                    .text_xs()
                    .text_color(p.text_tertiary)
                    .child(format!("… and {} more visible window(s)", win_count - 6)),
            );
        }
    }

    let diagnostics_section = glass_section(
        "Live Diagnostics & Daemon Telemetry (1s Off-Thread Poll)",
        palette,
        vec![
            metric_row(
                "live-exemptions",
                "Active Exemptions",
                exempt_text,
                if shell.telemetry.report.reasons.is_empty() {
                    p.success
                } else {
                    p.warning
                },
                "Live WASAPI audio streams, Direct3D fullscreen games, webcam/mic calls, or capture apps currently keeping your screen awake.",
                cx,
            ),
            metric_row(
                "live-foreground",
                "Foreground Window",
                fg_text,
                p.text_secondary,
                "Currently focused application window and whether it covers the full OLED display.",
                cx,
            ),
            metric_row(
                "live-daemon-ipc",
                "Background Tray Daemon IPC",
                daemon_text,
                daemon_col,
                "StillGuard's default tray daemon is pure Win32 with 0.0 MB GPU VRAM. Settings communicates over atomic runtime_state.json and Win32 PostMessageW.",
                cx,
            ),
            win_list.into_any_element(),
            shell.render_action_row(
                "live-refresh-now",
                "Refresh Diagnostics Snapshot",
                "Re-scan active audio sessions, visible windows, and daemon IPC immediately off-thread.",
                "↻ Refresh Now",
                "Triggers an immediate background scan without stalling the 120 FPS Settings UI.",
                false,
                false,
                palette,
                |this, _win, cx| {
                    this.refresh_telemetry_now(cx);
                },
                cx,
            ),
        ],
    );

    // ── 3. Visual 3-Card OLED Glass & Mica Translucency Selector ────────────
    let materials: [(UiMaterial, &'static str, &'static str, &'static str); 3] = [
        (
            UiMaterial::Mica,
            "OLED Mica-Glass",
            "Pure #000000 stage with smoked Win11 MicaAlt backdrop (Default).",
            "Combines true zero-nit black OLED content surfaces with whisper-soft Windows 11 MicaAlt desktop tinting and specular glass highlights.",
        ),
        (
            UiMaterial::Glass,
            "Liquid Acrylic",
            "Frosted smoked obsidian with deeper Apple Liquid Glass translucency.",
            "Uses Windows 11 DWM Blurred acrylic compositing behind smoked obsidian surfaces for rich frosted depth while keeping text high-contrast.",
        ),
        (
            UiMaterial::Oled,
            "Pure #000000",
            "True 0-nit opaque OLED black everywhere with zero translucency.",
            "Disables DWM transparency completely so every background pixel stays at pure 0-nit #000000 black for maximum OLED contrast and efficiency.",
        ),
    ];

    let mut mat_row = div().w_full().flex().items_stretch().gap(px(10.0));
    for (mat, name, desc, tip) in materials {
        let is_active = shell.config.ui_material == mat;
        let preview = ThemePalette::for_material(mat, true);
        let card_id = SharedString::from(format!("material-card-{}", mat.short_label()));

        mat_row = mat_row.child(
            div()
                .id(card_id)
                .flex_1()
                .min_w_0()
                .rounded(tokens::RADIUS_CARD)
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(Hsla::from(p.bg_card_top), 0.0),
                    linear_color_stop(Hsla::from(p.bg_card_bottom), 1.0),
                ))
                .border_1()
                .border_color(if is_active {
                    p.accent_border
                } else {
                    p.border_hairline
                })
                .shadow(if is_active {
                    p.active_card_shadows()
                } else {
                    p.card_shadows()
                })
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(9.0))
                .cursor_pointer()
                .hover(move |s| s.border_color(p.border_strong))
                .tooltip(build_tooltip(name, tip, p))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(name.to_uppercase(), tip, cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.commit_config_change(
                        format!("Surface Material -> {name}"),
                        move |cfg| cfg.ui_material = mat,
                        Some(window),
                        cx,
                    );
                }))
                // Miniature surface swatch (100% ThemePalette tokens, zero raw hex!)
                .child(
                    div()
                        .w_full()
                        .h(px(42.0))
                        .rounded(tokens::RADIUS_CONTROL)
                        .bg(preview.bg_window)
                        .border_1()
                        .border_color(preview.border_hairline)
                        .p(px(6.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w(px(16.0))
                                .h_full()
                                .rounded(px(4.0))
                                .bg(preview.bg_rail)
                                .border_1()
                                .border_color(preview.border_subtle),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h_full()
                                .rounded(px(4.0))
                                .bg(linear_gradient(
                                    180.0,
                                    linear_color_stop(Hsla::from(preview.bg_card_top), 0.0),
                                    linear_color_stop(Hsla::from(preview.bg_card_bottom), 1.0),
                                ))
                                .border_1()
                                .border_color(preview.border_specular_top)
                                .flex()
                                .items_center()
                                .px(px(8.0))
                                .child(
                                    div()
                                        .w(px(28.0))
                                        .h(px(4.0))
                                        .rounded_full()
                                        .bg(preview.accent),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .truncate()
                                .child(name),
                        )
                        .when(is_active, |d| {
                            d.child(
                                div()
                                    .px(px(7.0))
                                    .py(px(1.0))
                                    .rounded_full()
                                    .bg(p.accent_soft)
                                    .border_1()
                                    .border_color(p.accent_border)
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.accent)
                                    .child("Active"),
                            )
                        }),
                )
                .child(div().text_xs().text_color(p.text_secondary).child(desc)),
        );
    }

    let motion_ms = tokens::motion_duration(tokens::DUR_HOVER_MS, shell.reduced_motion).as_millis();
    let material_section = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(4.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_tertiary)
                        .child("OLED GLASS & MICA TRANSLUCENCY"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .when(motion_ms == 0, |d| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_tertiary)
                                    .child("Reduced Motion Active"),
                            )
                        })
                        .when(!shell.transparency_enabled, |d| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(p.warning)
                                    .child("Windows Transparency Effects is OFF — using Pure #000000"),
                            )
                        }),
                ),
        )
        .child(mat_row);

    // ── 4. Windows Boot Startup & Clean Installation ────────────────────────
    let install_loc = installer::install_dir().display().to_string();
    let install_sub = if shell.telemetry.is_installed {
        format!("Installed cleanly at {install_loc} (registered in Windows Settings -> Apps).")
    } else {
        format!("Running portable. Install cleanly to {install_loc} with Start Menu shortcuts & zero-leftover uninstall.")
    };

    let startup_sub = if shell.startup_busy {
        "Updating per-user Windows Task Scheduler logon task (StillGuard_AutoStart)..."
    } else {
        "Launch StillGuard automatically in the system tray at Windows logon (no admin, zero HKCU\\Run clutter)."
    };

    let install_btn_label = if shell.install_busy {
        "Working..."
    } else if shell.telemetry.is_installed {
        "Repair Install"
    } else {
        "Install Cleanly"
    };

    let startup_section = glass_section(
        "Windows Boot Startup & Clean Installation",
        palette,
        vec![
            shell.render_toggle_row(
                "sys-startup-toggle",
                "Start StillGuard with Windows",
                startup_sub,
                "Registers a clean per-user Windows Task Scheduler logon task (StillGuard_AutoStart) off-thread with zero admin rights and zero HKLM or HKCU\\Run registry writes.",
                shell.startup_enabled,
                palette,
                |this, _win, cx| {
                    this.toggle_startup(cx);
                },
                cx,
            ),
            shell.render_action_row(
                "sys-install-action",
                if shell.telemetry.is_installed {
                    "Reinstall / Repair Native Installation"
                } else {
                    "Install as Native Windows App"
                },
                install_sub,
                install_btn_label,
                "Copies StillGuard.exe to %LOCALAPPDATA%\\Programs\\StillGuard (no UAC needed), backs up taskbar state, creates Start Menu shortcuts, and registers a single isolated per-user Installed Apps entry.",
                true,
                false,
                palette,
                |this, _win, cx| {
                    this.run_install_off_thread(cx);
                },
                cx,
            ),
            shell.render_action_row(
                "sys-uninstall-action",
                "Cleanly Uninstall StillGuard",
                "Opens confirmation before stopping StillGuard, removing startup task, restoring taskbar auto-hide, and deleting all files.",
                "Uninstall…",
                "Requires confirmation modal first. Performs a 100% zero-leftover uninstall and restores your original Windows taskbar auto-hide state from backup_state.json.",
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
    );

    // ── 5. System Tray + Collapsible Activity Logging Expander ──────────────
    let tray_section = glass_section(
        "System Tray",
        palette,
        vec![shell.render_toggle_row(
            "sys-tray-icon",
            "Show System Tray Icon",
            "Display StillGuard's dark-teal OLED monitor icon in the Windows notification area.",
            "Shows StillGuard's 0.0 MB VRAM system tray icon for quick pause, taskbar toggle, startup toggle, and Settings access.",
            shell.config.show_tray_icon,
            palette,
            |this, _win, cx| {
                let next = !this.config.show_tray_icon;
                this.commit_config_change(
                    if next {
                        "Show Tray Icon ON"
                    } else {
                        "Show Tray Icon OFF"
                    },
                    move |cfg| cfg.show_tray_icon = next,
                    None,
                    cx,
                );
            },
            cx,
        )],
    );

    let mut best_log = 2usize;
    let mut best_diff = i64::MAX;
    for (i, &kb) in LOG_SIZE_KB.iter().enumerate() {
        let diff = (i64::from(shell.config.max_log_size_kb) - i64::from(kb)).abs();
        if diff < best_diff {
            best_diff = diff;
            best_log = i;
        }
    }

    let log_opts: &[(&str, &str)] = &[
        ("128 KB", "Compact log cap (128 KB) before automatic rotation."),
        ("256 KB", "Small log cap (256 KB) before automatic rotation."),
        (
            "512 KB · Default",
            "Recommended default (512 KB) — retains weeks of lightweight status logs.",
        ),
        ("1 MB", "Larger log history (1024 KB) before automatic rotation."),
        (
            "2 MB",
            "Extended troubleshooting history (2048 KB) before automatic rotation.",
        ),
    ];

    let log_summary = if shell.config.log_enabled {
        format!("ON · {}", LOG_SIZE_LABELS[best_log])
    } else {
        "OFF".to_string()
    };

    let log_header = shell.render_expander_header(
        "expander-logging-header",
        "Activity Logging & Files",
        log_summary,
        "Configure rotating oled_protect.log recording, adjust the maxLogSizeKB cap, or open the log and app folder.",
        shell.expand_logging,
        palette,
        |this, cx| {
            this.expand_logging = !this.expand_logging;
            cx.notify();
        },
        cx,
    );

    let mut log_children: Vec<AnyElement> = vec![log_header];
    if shell.expand_logging {
        log_children.push(
            div()
                .mx(px(16.0))
                .h(px(1.0))
                .bg(p.border_subtle)
                .into_any_element(),
        );
        log_children.push(shell.render_toggle_row(
            "sys-log-enabled",
            "Enable Activity Logging",
            "Record lightweight minimization, pause, and config reload events to oled_protect.log.",
            "Writes timestamped status lines to oled_protect.log and automatically rotates when reaching maxLogSizeKB.",
            shell.config.log_enabled,
            palette,
            |this, _win, cx| {
                let next = !this.config.log_enabled;
                this.commit_config_change(
                    if next {
                        "Activity Logging ON"
                    } else {
                        "Activity Logging OFF"
                    },
                    move |cfg| cfg.log_enabled = next,
                    None,
                    cx,
                );
            },
            cx,
        ));
        log_children.push(
            div()
                .mx(px(16.0))
                .h(px(1.0))
                .bg(p.border_subtle)
                .into_any_element(),
        );

        let size_title = "Maximum Log File Size (maxLogSizeKB)";
        let size_tip = "Automatically archives oled_protect.log to oled_protect.log.old once the chosen KB limit is reached. Default: 512 KB.";
        log_children.push(
            div()
                .id("sys-log-size-row")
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
                    StillGuardShell::on_component_hover,
                    |idx, _win, cx| {
                        let kb = LOG_SIZE_KB[idx];
                        let lbl = LOG_SIZE_LABELS[idx];
                        StillGuardShell::with_shell(cx, |this, cx| {
                            this.commit_config_change(
                                format!("Max Log Size -> {lbl}"),
                                move |cfg| cfg.max_log_size_kb = kb,
                                None,
                                cx,
                            );
                        });
                    },
                ))
                .into_any_element(),
        );
        log_children.push(
            div()
                .mx(px(16.0))
                .h(px(1.0))
                .bg(p.border_subtle)
                .into_any_element(),
        );

        let open_log_tip = "Opens oled_protect.log in Notepad so you can review recent auto-minimize sweeps and config reloads.";
        let open_dir_tip = format!(
            "Opens {} in Windows File Explorer.",
            shell.app_dir.display()
        );
        log_children.push(
            div()
                .id("sys-log-actions-row")
                .mx(px(6.0))
                .my(px(4.0))
                .px(px(12.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .id("sys-open-log-btn")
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
                        .hover(move |s| {
                            s.bg(p.bg_control_hover).border_color(p.border_strong)
                        })
                        .tooltip(build_tooltip("Open Activity Log", open_log_tip, p))
                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                            if *hovered {
                                this.set_hover("OPEN ACTIVITY LOG", open_log_tip, cx);
                            }
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let path = this.log_path();
                            let cfg = this.config.clone();
                            cx.background_executor()
                                .spawn(async move {
                                    if !path.exists() {
                                        append_log(
                                            &path,
                                            &cfg,
                                            "INFO",
                                            "Activity log opened from StillGuard Settings.",
                                        );
                                    }
                                    platform::open_file_in_notepad(&path);
                                })
                                .detach();
                        }))
                        .child("Open Activity Log"),
                )
                .child(
                    div()
                        .id("sys-open-folder-btn")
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
                        .hover(move |s| {
                            s.bg(p.bg_control_hover).border_color(p.border_strong)
                        })
                        .tooltip(build_tooltip_owned(
                            "Open StillGuard Folder".to_string(),
                            open_dir_tip.clone(),
                            p,
                        ))
                        .on_hover(cx.listener(move |this, hovered, _, cx| {
                            if *hovered {
                                this.set_hover(
                                    "OPEN STILLGUARD FOLDER",
                                    open_dir_tip.clone(),
                                    cx,
                                );
                            }
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let dir = this.app_dir.clone();
                            cx.background_executor()
                                .spawn(async move {
                                    platform::open_folder_in_explorer(&dir);
                                })
                                .detach();
                        }))
                        .child("Open App Folder"),
                )
                .into_any_element(),
        );
    }

    let logging_expander = glass_card(palette, log_children);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(telemetry_strip)
        .child(diagnostics_section)
        .child(material_section)
        .child(startup_section)
        .child(tray_section)
        .child(logging_expander)
        .into_any_element()
}
