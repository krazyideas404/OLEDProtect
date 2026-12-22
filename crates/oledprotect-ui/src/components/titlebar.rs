// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Transparent Windows 11 Pure #000000 OLED titlebar with strict sibling drag zones,
// optional Portable badge, centered command search, and native Snap Layouts caption controls.

use crate::components::tooltip::build_tooltip;
use crate::icons;
use crate::theme::ThemePalette;
use crate::tokens::{CAPTION_BTN_W, RADIUS_CHIP, TITLEBAR_H};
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
    on_toggle_rail: impl Fn(&mut Window, &mut App) + 'static,
    on_focus_search: impl Fn(&mut Window, &mut App) + 'static,
    on_clear_search: impl Fn(&mut Window, &mut App) + 'static,
    on_hover: impl Fn(&'static str, &'static str, &mut Window, &mut App) + Copy + 'static,
) -> AnyElement {
    let p = *palette;
    let is_max = window.is_maximized();
    let has_query = !search_value.is_empty();
    let show_selection = search_active && search_selected_all && has_query;

    let rail_title = if rail_expanded {
        "Collapse Navigation Rail"
    } else {
        "Expand Navigation Rail"
    };
    let rail_body =
        "Toggle the left navigation rail between compact icon-only mode and expanded text labels.";
    let portable_title = "Portable Mode";
    let portable_body = "Standalone portable build: stores settings next to the executable and never touches Windows Registry, Start Menu, or Task Scheduler.";
    let sync_title = "Instant Live Sync";
    let sync_body =
        "Every change saves immediately and syncs to the background tray daemon with Ctrl+Z undo.";
    let search_title = "Command Search (Ctrl+K)";
    let search_body = "Click or press Ctrl+K to jump straight to any OLED setting, exemption, app rule, or diagnostic action.";
    let clear_title = "Clear Search";
    let clear_body = "Clear the active search filter and return to your current tab.";
    let min_title = "Minimize Window";
    let min_body =
        "Minimize the settings window to the Windows taskbar while OLED protection stays active.";
    let max_title = if is_max {
        "Restore Window"
    } else {
        "Maximize Window"
    };
    let max_body = "Toggle maximized view or hover for native Windows 11 Snap Layouts.";
    let close_title = "Close Settings";
    let close_body = "Close this GPU settings window and free 100% of VRAM. The 0 MB VRAM tray daemon keeps running.";

    let display_query = if search_value.is_empty() && !search_active {
        "Search settings... (Ctrl+K)".to_string()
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
        .border_color(p.border_subtle)
        .flex()
        .items_center()
        .flex_shrink_0()
        // Left sibling 1: interactive mini-rail toggle button (strictly outside Drag)
        .child(
            div()
                .pl(px(10.0))
                .pr(px(8.0))
                .h_full()
                .flex()
                .items_center()
                .flex_shrink_0()
                .child(
                    div()
                        .id("tb-rail-toggle")
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded(RADIUS_CHIP)
                        .bg(p.bg_control)
                        .border_1()
                        .border_color(p.border_subtle)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .text_color(p.text_secondary)
                        .cursor_pointer()
                        .hover(move |s| {
                            s.bg(p.bg_control_hover)
                                .border_color(p.border_strong)
                                .text_color(p.text_primary)
                        })
                        .tooltip(build_tooltip(rail_title, rail_body, p))
                        .on_hover(move |hovered, window, cx| {
                            if *hovered {
                                on_hover(rail_title, rail_body, window, cx);
                            }
                        })
                        .on_click(move |_, window, cx| on_toggle_rail(window, cx))
                        .child(if rail_expanded { "◂" } else { "▸" }),
                ),
        )
        // Left sibling 2: brand emblem + OLEDProtect title (draggable)
        .child(
            div()
                .h_full()
                .pr(px(10.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_shrink_0()
                .window_control_area(WindowControlArea::Drag)
                .child(icons::brand_emblem(
                    p.accent,
                    p.accent_soft,
                    p.accent_border,
                ))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_primary)
                        .child(window_title),
                ),
        )
        // Left sibling 3 (optional): frosted sky-cyan Portable pill strictly OUTSIDE Drag
        .when(is_portable, |d| {
            d.child(
                div()
                    .id("tb-portable-badge")
                    .mr(px(6.0))
                    .h(px(22.0))
                    .px(px(8.0))
                    .rounded_full()
                    .bg(p.badge_portable_bg)
                    .border_1()
                    .border_color(p.badge_portable_border)
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .flex_shrink_0()
                    .tooltip(build_tooltip(portable_title, portable_body, p))
                    .on_hover(move |hovered, window, cx| {
                        if *hovered {
                            on_hover(portable_title, portable_body, window, cx);
                        }
                    })
                    .child(
                        div()
                            .w(px(5.0))
                            .h(px(5.0))
                            .rounded_full()
                            .bg(p.badge_portable_text),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.badge_portable_text)
                            .child("Portable"),
                    ),
            )
        })
        // Left sibling 4: Instant Live Sync emerald badge (strictly outside Drag)
        .child(
            div()
                .id("tb-live-sync-badge")
                .h(px(22.0))
                .px(px(8.0))
                .rounded_full()
                .bg(p.accent_soft)
                .border_1()
                .border_color(p.accent_border)
                .flex()
                .items_center()
                .gap(px(5.0))
                .flex_shrink_0()
                .tooltip(build_tooltip(sync_title, sync_body, p))
                .on_hover(move |hovered, window, cx| {
                    if *hovered {
                        on_hover(sync_title, sync_body, window, cx);
                    }
                })
                .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(p.accent))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.accent)
                        .child("Instant Live Sync"),
                ),
        )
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
                .w(px(320.0))
                .h(px(28.0))
                .rounded_full()
                .bg(p.bg_control)
                .border_1()
                .border_color(if search_active {
                    p.border_focus
                } else {
                    p.border_hairline
                })
                .flex()
                .items_center()
                .justify_between()
                .flex_shrink_0()
                .hover(move |s| {
                    s.bg(p.bg_control_hover).border_color(if search_active {
                        p.border_focus
                    } else {
                        p.border_strong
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
                        .pl(px(11.0))
                        .pr(if has_query { px(4.0) } else { px(11.0) })
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .cursor_text()
                        .on_click(move |_, window, cx| on_focus_search(window, cx))
                        .child(
                            div()
                                .text_xs()
                                .text_color(if search_active {
                                    p.accent
                                } else {
                                    p.text_tertiary
                                })
                                .flex_shrink_0()
                                .child("⌕"),
                        )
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
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .cursor_pointer()
                            .flex_shrink_0()
                            .hover(move |s| s.bg(p.bg_control_hover).text_color(p.text_primary))
                            .tooltip(build_tooltip(clear_title, clear_body, p))
                            .on_hover(move |hovered, window, cx| {
                                if *hovered {
                                    on_hover(clear_title, clear_body, window, cx);
                                }
                            })
                            .on_click(move |_, window, cx| on_clear_search(window, cx))
                            .child("×"),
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
                        .window_control_area(WindowControlArea::Min)
                        .hover(move |s| s.bg(p.bg_control_hover))
                        .tooltip(build_tooltip(min_title, min_body, p))
                        .on_hover(move |hovered, window, cx| {
                            if *hovered {
                                on_hover(min_title, min_body, window, cx);
                            }
                        })
                        .on_click(|_, window, _| window.minimize_window())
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
                        .text_sm()
                        .text_color(p.text_secondary)
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Close)
                        .hover(move |s| s.bg(p.danger).text_color(p.text_white))
                        .tooltip(build_tooltip(close_title, close_body, p))
                        .on_hover(move |hovered, window, cx| {
                            if *hovered {
                                on_hover(close_title, close_body, window, cx);
                            }
                        })
                        .on_click(|_, window, _| window.remove_window())
                        .child("×"),
                ),
        )
        .into_any_element()
}
