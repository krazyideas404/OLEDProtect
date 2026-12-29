// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Calm Windows 11 Pure #000000 OLED titlebar with strict sibling drag zones, a single quiet
// mode label, centered command search (Ctrl+K), Settings menu button, and native Snap Layouts
// caption controls. Every interactive control lives strictly OUTSIDE `WindowControlArea::Drag`.

use crate::components::tooltip::build_tooltip;
use crate::icons::{self, IconKind};
use crate::theme::ThemePalette;
use crate::tokens::{CAPTION_BTN_W, RADIUS_CHIP, TITLEBAR_BTN, TITLEBAR_H};
use gpui::{AnyElement, App, FontWeight, Window, WindowControlArea, div, prelude::*, px};

/// Renders the 42px Pure OLED titlebar with cleanly separated interactive and drag sibling zones.
#[allow(clippy::too_many_arguments)]
pub fn render_titlebar(
    window: &Window,
    palette: &ThemePalette,
    is_portable: bool,
    window_title: &'static str,
    rail_expanded: bool,
    search_value: &str,
    search_active: bool,
    search_cursor: usize,
    search_selected_all: bool,
    settings_open: bool,
    update_available: bool,
    always_on_top: bool,
    minimize_to_tray: bool,
    close_to_quit: bool,
    on_toggle_rail: impl Fn(&mut Window, &mut App) + 'static,
    on_toggle_settings: impl Fn(&mut Window, &mut App) + 'static,
    on_toggle_topmost: impl Fn(&mut Window, &mut App) + 'static,
    on_minimize: impl Fn(&mut Window, &mut App) + 'static,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
    on_focus_search: impl Fn(&mut Window, &mut App) + 'static,
    on_clear_search: impl Fn(&mut Window, &mut App) + 'static,
    on_hover: impl Fn(&'static str, &'static str, &mut Window, &mut App) + Copy + 'static,
) -> AnyElement {
    let p = *palette;
    let is_max = window.is_maximized();
    let has_query = !search_value.is_empty();
    let show_selection = search_active && search_selected_all && has_query;

    let rail_title = if rail_expanded {
        "Collapse sidebar"
    } else {
        "Expand sidebar"
    };
    let rail_body = "Toggle the left navigation sidebar between compact icon-only mode and expanded text labels.";
    let mode_title = "Portable mode";
    let mode_body = "Standalone portable build: settings live next to the executable and OLEDProtect never touches the Windows Registry, Start Menu, or Task Scheduler. Every change still saves instantly with Ctrl+Z undo.";
    let search_title = "Command search (Ctrl+K)";
    let search_body = "Click or press Ctrl+K to jump straight to any OLED setting, exemption, app rule, or diagnostic action.";
    let clear_title = "Clear search";
    let clear_body = "Clear the active search filter and return to your current tab.";
    let pinned_title = "Pinned on top";
    let pinned_body =
        "Always on top is enabled so this window stays above other apps. Click to unpin.";
    let settings_title = if settings_open {
        "Close settings menu (Ctrl+,)"
    } else {
        "Settings menu (Ctrl+,)"
    };
    let settings_body = "Window & tray controls, Windows integration, verified updates, opt-in Debug logs, and maintenance actions.";
    let min_title = if minimize_to_tray {
        "Minimize to tray"
    } else {
        "Minimize window"
    };
    let min_body = if minimize_to_tray {
        "Dismiss this window to the system tray (0 MB GPU VRAM, no taskbar button) while OLED protection stays active."
    } else {
        "Minimize the settings window to the Windows taskbar while OLED protection stays active."
    };
    let max_title = if is_max {
        "Restore window"
    } else {
        "Maximize window"
    };
    let max_body = "Toggle maximized view or hover for native Windows 11 Snap Layouts.";
    let close_title = if close_to_quit {
        "Quit OLEDProtect (Ctrl+Q)"
    } else {
        "Hide to tray (Ctrl+W)"
    };
    let close_body = if close_to_quit {
        "Close this window and stop the background tray daemon completely. You can switch Close (×) back to Hide to tray in Settings."
    } else {
        "Close this GPU settings window and free 100% of its VRAM. The 0 MB VRAM tray daemon keeps protecting your display."
    };

    let display_query = if search_value.is_empty() && !search_active {
        "Search settings".to_string()
    } else if search_active {
        crate::shell::format_with_caret(search_value, search_cursor)
    } else {
        search_value.to_string()
    };

    div()
        .h(TITLEBAR_H)
        .w_full()
        .bg(p.bg_titlebar)
        .border_b_1()
        .border_color(p.border_whisper)
        .flex()
        .items_center()
        .flex_shrink_0()
        // Left sibling 1: sidebar toggle (strictly outside Drag)
        .child(
            div()
                .pl(px(9.0))
                .pr(px(6.0))
                .h_full()
                .flex()
                .items_center()
                .flex_shrink_0()
                .child(
                    div()
                        .id("tb-rail-toggle")
                        .w(TITLEBAR_BTN)
                        .h(TITLEBAR_BTN)
                        .rounded(RADIUS_CHIP)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.bg_control_hover))
                        .tooltip(build_tooltip(rail_title, rail_body, p))
                        .on_hover(move |hovered, window, cx| {
                            if *hovered {
                                on_hover(rail_title, rail_body, window, cx);
                            }
                        })
                        .on_click(move |_, window, cx| on_toggle_rail(window, cx))
                        .child(icons::icon_sidebar_toggle(rail_expanded, p.text_secondary)),
                ),
        )
        // Left sibling 2: brand logo + OLEDProtect title + version (draggable, non-interactive)
        .child(
            div()
                .h_full()
                .pr(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_shrink_0()
                .window_control_area(WindowControlArea::Drag)
                .child(icons::brand_logo(20.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_primary)
                        .whitespace_nowrap()
                        .child(window_title),
                )
                .child(
                    div()
                        .font_family(crate::tokens::FONT_MONO)
                        .text_xs()
                        .text_color(p.text_tertiary)
                        .whitespace_nowrap()
                        .child(format!("v{}", oledprotect_core::profile::APP_VERSION)),
                ),
        )
        // Left sibling 3 (optional): single quiet mode label, strictly OUTSIDE Drag
        .when(is_portable, |d| {
            d.child(
                div()
                    .id("tb-mode-label")
                    .h(px(20.0))
                    .px(px(7.0))
                    .rounded(px(5.0))
                    .bg(p.bg_control)
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_tertiary)
                    .whitespace_nowrap()
                    .tooltip(build_tooltip(mode_title, mode_body, p))
                    .on_hover(move |hovered, window, cx| {
                        if *hovered {
                            on_hover(mode_title, mode_body, window, cx);
                        }
                    })
                    .child("Portable"),
            )
        })
        // Left flex_1 drag spacer
        .child(
            div()
                .flex_1()
                .h_full()
                .min_w(px(12.0))
                .window_control_area(WindowControlArea::Drag),
        )
        // Centered Command Search pill (strictly outside Drag)
        .child(
            div()
                .id("tb-command-search")
                .w(px(340.0))
                .h(px(28.0))
                .rounded(px(8.0))
                .bg(p.bg_surface_raised)
                .border_1()
                .border_color(if search_active {
                    p.border_focus
                } else {
                    p.border_whisper
                })
                .flex()
                .items_center()
                .justify_between()
                .flex_shrink_0()
                .hover(move |s| {
                    s.border_color(if search_active {
                        p.border_focus
                    } else {
                        p.border_subtle
                    })
                })
                .tooltip(build_tooltip(search_title, search_body, p))
                .on_hover(move |hovered, window, cx| {
                    if *hovered {
                        on_hover(search_title, search_body, window, cx);
                    }
                })
                .child(
                    div()
                        .id("tb-command-search-input")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .pl(px(10.0))
                        .pr(px(6.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .cursor_text()
                        .on_click(move |_, window, cx| on_focus_search(window, cx))
                        .child(icons::icon(
                            IconKind::Search,
                            14.0,
                            if search_active {
                                p.text_secondary
                            } else {
                                p.text_tertiary
                            },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(if search_value.is_empty() && !search_active {
                                    p.text_tertiary
                                } else {
                                    p.text_primary
                                })
                                .when(show_selection, |d| {
                                    d.px(px(4.0)).rounded(px(4.0)).bg(p.accent_soft)
                                })
                                .truncate()
                                .child(display_query),
                        ),
                )
                .when(has_query, |d| {
                    d.child(
                        div()
                            .id("tb-command-search-clear")
                            .mr(px(4.0))
                            .w(px(20.0))
                            .h(px(20.0))
                            .rounded(px(5.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .flex_shrink_0()
                            .hover(move |s| s.bg(p.bg_control_hover))
                            .tooltip(build_tooltip(clear_title, clear_body, p))
                            .on_hover(move |hovered, window, cx| {
                                if *hovered {
                                    on_hover(clear_title, clear_body, window, cx);
                                }
                            })
                            .on_click(move |_, window, cx| on_clear_search(window, cx))
                            .child(icons::icon(IconKind::Close, 12.0, p.text_secondary)),
                    )
                })
                .when(!has_query && !search_active, |d| {
                    d.child(
                        div()
                            .mr(px(5.0))
                            .h(px(18.0))
                            .px(px(6.0))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(p.border_whisper)
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(p.text_tertiary)
                            .whitespace_nowrap()
                            .child("Ctrl K"),
                    )
                }),
        )
        // Right flex_1 drag spacer
        .child(
            div()
                .flex_1()
                .h_full()
                .min_w(px(12.0))
                .window_control_area(WindowControlArea::Drag),
        )
        // Optional subtle Pinned on top pill (strictly outside Drag)
        .when(always_on_top, |d| {
            d.child(
                div()
                    .h_full()
                    .pr(px(6.0))
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("tb-pinned-pill")
                            .h(px(22.0))
                            .px(px(8.0))
                            .rounded_full()
                            .bg(p.accent_soft)
                            .border_1()
                            .border_color(p.accent_border)
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .cursor_pointer()
                            .hover(move |s| s.border_color(p.live_accent))
                            .tooltip(build_tooltip(pinned_title, pinned_body, p))
                            .on_hover(move |hovered, window, cx| {
                                if *hovered {
                                    on_hover(pinned_title, pinned_body, window, cx);
                                }
                            })
                            .on_click(move |_, window, cx| on_toggle_topmost(window, cx))
                            .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(p.live_accent))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.live_accent)
                                    .whitespace_nowrap()
                                    .child("Pinned on top"),
                            ),
                    ),
            )
        })
        // Settings menu button (strictly outside Drag, left of caption controls)
        .child(
            div()
                .h_full()
                .pr(px(6.0))
                .flex()
                .items_center()
                .flex_shrink_0()
                .child(
                    div()
                        .id("tb-settings-btn")
                        .relative()
                        .w(TITLEBAR_BTN)
                        .h(TITLEBAR_BTN)
                        .rounded(RADIUS_CHIP)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(settings_open, |d| d.bg(p.bg_control_hover))
                        .hover(move |s| s.bg(p.bg_control_hover))
                        .tooltip(build_tooltip(
                            if update_available {
                                "Settings · Update available"
                            } else {
                                settings_title
                            },
                            if update_available {
                                "A cryptographically verified OLEDProtect update is ready to install."
                            } else {
                                settings_body
                            },
                            p,
                        ))
                        .on_hover(move |hovered, window, cx| {
                            if *hovered {
                                on_hover(settings_title, settings_body, window, cx);
                            }
                        })
                        .on_click(move |_, window, cx| on_toggle_settings(window, cx))
                        .child(icons::icon(
                            IconKind::Settings,
                            16.0,
                            if settings_open {
                                p.text_primary
                            } else {
                                p.text_secondary
                            },
                        ))
                        .when(update_available, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top(px(3.0))
                                    .right(px(3.0))
                                    .w(px(7.0))
                                    .h(px(7.0))
                                    .rounded_full()
                                    .bg(p.live_accent)
                                    .border_1()
                                    .border_color(p.bg_titlebar),
                            )
                        }),
                ),
        )
        // Native 3 x 46px Windows 11 Snap Layouts caption controls
        .child(
            div()
                .h_full()
                .flex()
                .items_center()
                .flex_shrink_0()
                .child(
                    div()
                        .id("win-min")
                        .w(CAPTION_BTN_W)
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(!minimize_to_tray, |d| {
                            d.window_control_area(WindowControlArea::Min)
                        })
                        .hover(move |s| s.bg(p.bg_control_hover))
                        .tooltip(build_tooltip(min_title, min_body, p))
                        .on_hover(move |hovered, window, cx| {
                            if *hovered {
                                on_hover(min_title, min_body, window, cx);
                            }
                        })
                        .on_click(move |_, window, cx| on_minimize(window, cx))
                        .child(icons::caption_minimize(p.text_secondary)),
                )
                .child(
                    div()
                        .id("win-max")
                        .w(CAPTION_BTN_W)
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Max)
                        .hover(move |s| s.bg(p.bg_control_hover))
                        .tooltip(build_tooltip(max_title, max_body, p))
                        .on_hover(move |hovered, window, cx| {
                            if *hovered {
                                on_hover(max_title, max_body, window, cx);
                            }
                        })
                        .on_click(|_, window, _| window.zoom_window())
                        .child(icons::caption_maximize(is_max, p.text_secondary)),
                )
                .child(
                    div()
                        .id("win-close")
                        .w(CAPTION_BTN_W)
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(!close_to_quit, |d| {
                            d.window_control_area(WindowControlArea::Close)
                        })
                        .hover(move |s| s.bg(p.danger))
                        .tooltip(build_tooltip(close_title, close_body, p))
                        .on_hover(move |hovered, window, cx| {
                            if *hovered {
                                on_hover(close_title, close_body, window, cx);
                            }
                        })
                        .on_click(move |_, window, cx| on_close(window, cx))
                        .child(icons::icon(IconKind::Close, 14.0, p.text_secondary)),
                ),
        )
        .into_any_element()
}
