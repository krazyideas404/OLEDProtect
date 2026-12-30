// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 4: Filters — Hierarchical collapsible filter editor with hover descriptions, equal-width
// capsule chips per group, and dependent parent -> child collapsing (Browser music tabs ->
// Recognized browsers).

use crate::components::glass_card::{
    disclosure_chevron, glass_section_with_meta, page_header, uniform_pill_width,
};
use crate::components::tooltip::{build_tooltip, build_tooltip_owned};
use crate::icons;
use crate::shell::{OLEDProtectShell, format_with_caret};
use crate::state::{ActiveInput, FilterField};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};

fn render_inline_add(
    shell: &OLEDProtectShell,
    field: FilterField,
    placeholder: &'static str,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let input_kind = ActiveInput::FilterAdd(field);
    let focused = shell.active_input == input_kind;
    let buf = shell.filter_input_for(field);
    let selected = focused && shell.input_selected_all && !buf.is_empty();
    let shown = if focused {
        format_with_caret(buf, shell.input_cursor)
    } else {
        buf.to_string()
    };

    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .flex_shrink_0()
        .child(
            div()
                .id(SharedString::from(format!("filter-inp-{}", field.slug())))
                .w(px(220.0))
                .h(tokens::BTN_COMPACT_H)
                .px(px(10.0))
                .rounded(tokens::RADIUS_CHIP)
                .bg(p.bg_card_recessed)
                .border_1()
                .border_color(if focused {
                    p.border_focus
                } else {
                    p.border_subtle
                })
                .flex()
                .items_center()
                .cursor_text()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.focus_input(input_kind, window, cx);
                }))
                .child(if buf.is_empty() && !focused {
                    div()
                        .text_xs()
                        .text_color(p.text_tertiary)
                        .truncate()
                        .child(placeholder)
                } else {
                    div()
                        .text_xs()
                        .text_color(p.text_primary)
                        .when(selected, |d| {
                            d.px(px(3.0)).rounded(px(3.0)).bg(p.accent_soft)
                        })
                        .truncate()
                        .child(shown)
                }),
        )
        .child(
            div()
                .id(SharedString::from(format!("filter-add-{}", field.slug())))
                .h(tokens::BTN_COMPACT_H)
                .px(px(11.0))
                .rounded(tokens::RADIUS_CHIP)
                .bg(p.bg_control)
                .border_1()
                .border_color(p.border_subtle)
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_primary)
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.commit_filter_entry(field, cx);
                }))
                .child("Add"),
        )
        .into_any_element()
}

/// Renders equal-width capsule pills sized to match the widest item in `field`.
fn render_equal_width_chips(
    shell: &OLEDProtectShell,
    field: FilterField,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let items = field.list(&shell.config);
    if items.is_empty() {
        return div()
            .text_xs()
            .text_color(p.text_tertiary)
            .child("None configured")
            .into_any_element();
    }

    let pill_w = uniform_pill_width(items, 42.0, 96.0, 224.0);
    let mut wrap = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_wrap();

    for (idx, val) in items.iter().enumerate() {
        let val_owned = val.clone();
        let remove_tip = format!("Remove '{val}' from {} (Ctrl+Z to undo).", field.label());
        wrap = wrap.child(
            div()
                .id(SharedString::from(format!(
                    "filter-chip-{}-{idx}",
                    field.slug()
                )))
                .w(pill_w)
                .h(tokens::PILL_FILTER_H)
                .pl(px(11.0))
                .pr(px(7.0))
                .rounded_full()
                .bg(p.bg_control)
                .border_1()
                .border_color(p.border_whisper)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .hover(move |s| s.border_color(p.border_subtle))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_primary)
                        .truncate()
                        .child(val.clone()),
                )
                .child(
                    div()
                        .id(SharedString::from(format!(
                            "filter-del-{}-{idx}",
                            field.slug()
                        )))
                        .w(px(16.0))
                        .h(px(16.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.danger_soft))
                        .tooltip(build_tooltip_owned(format!("Remove {val}"), remove_tip, p))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_filter_entry(field, val_owned.clone(), cx);
                        }))
                        .child(icons::icon(icons::IconKind::Close, 9.5, p.text_tertiary)),
                ),
        );
    }

    wrap.into_any_element()
}

fn render_nested_child_filter(
    shell: &OLEDProtectShell,
    field: FilterField,
    title: &'static str,
    placeholder: &'static str,
    tip_body: &'static str,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let expanded = shell.is_filter_expanded(field);
    let count = field.list(&shell.config).len();
    let count_label = format!("{count} item{}", if count == 1 { "" } else { "s" });

    div()
        .mx(px(16.0))
        .mb(px(14.0))
        .rounded(px(10.0))
        .bg(p.bg_card_recessed)
        .border_1()
        .border_color(p.border_whisper)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .id(SharedString::from(format!(
                    "filter-toggle-{}",
                    field.slug()
                )))
                .w_full()
                .px(px(14.0))
                .py(px(10.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_row_hover))
                .tooltip(build_tooltip(title, tip_body, p))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_filter_expanded(field, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .min_w_0()
                        .child(
                            div()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded_full()
                                .bg(p.live_accent)
                                .flex_shrink_0(),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_primary)
                                .truncate()
                                .child(title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_tertiary)
                                .whitespace_nowrap()
                                .child("Dependent"),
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
                                .text_xs()
                                .text_color(p.text_tertiary)
                                .whitespace_nowrap()
                                .child(count_label),
                        )
                        .child(disclosure_chevron(expanded, true, palette)),
                ),
        )
        .when(expanded, |d| {
            d.child(
                div()
                    .w_full()
                    .border_t_1()
                    .border_color(p.divider)
                    .px(px(14.0))
                    .py(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(render_inline_add(shell, field, placeholder, palette, cx))
                    .child(render_equal_width_chips(shell, field, palette, cx)),
            )
        })
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_collapsible_filter_row(
    shell: &OLEDProtectShell,
    field: FilterField,
    title: &'static str,
    summary_text: String,
    placeholder: &'static str,
    tip_body: &'static str,
    dependent_child: Option<AnyElement>,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let expanded = shell.is_filter_expanded(field);

    div()
        .w_full()
        .flex()
        .flex_col()
        .child(
            div()
                .id(SharedString::from(format!(
                    "filter-toggle-{}",
                    field.slug()
                )))
                .w_full()
                .px(px(16.0))
                .py(px(12.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(14.0))
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_row_hover))
                .tooltip(build_tooltip(title, tip_body, p))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_filter_expanded(field, cx);
                }))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_primary)
                        .truncate()
                        .child(title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .flex_shrink_0()
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_tertiary)
                                .whitespace_nowrap()
                                .child(summary_text),
                        )
                        .child(disclosure_chevron(expanded, false, palette)),
                ),
        )
        .when(expanded, |d| {
            d.child(
                div()
                    .w_full()
                    .px(px(16.0))
                    .pb(px(14.0))
                    .pt(px(2.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(render_inline_add(shell, field, placeholder, palette, cx))
                    .child(render_equal_width_chips(shell, field, palette, cx)),
            )
            .when_some(dependent_child, |parent, child| parent.child(child))
        })
        .into_any_element()
}

pub fn render_filters_page(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let any_open = shell.any_filter_expanded();
    let toggle_all_label = if any_open {
        "Collapse all"
    } else {
        "Expand all"
    };
    let toggle_all_tip = if any_open {
        "Collapse all filter groups and nested sub-filters."
    } else {
        "Expand all filter groups and nested sub-filters."
    };

    let header_action = div()
        .id("filters-toggle-all-btn")
        .h(tokens::BTN_REGULAR_H)
        .px(px(12.0))
        .rounded(tokens::RADIUS_CONTROL)
        .bg(p.bg_control)
        .border_1()
        .border_color(p.border_subtle)
        .flex()
        .items_center()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text_primary)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
        .tooltip(build_tooltip(toggle_all_label, toggle_all_tip, p))
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_all_filters_expanded(cx);
        }))
        .child(toggle_all_label)
        .into_any_element();

    let header = page_header("Filters", None, Some(header_action), palette);

    let mt = FilterField::MusicTabs.list(&shell.config).len();
    let br = FilterField::Browsers.list(&shell.config).len();
    let ss = FilterField::ScreenShare.list(&shell.config).len();
    let mr = FilterField::IgnoredMics.list(&shell.config).len();
    let vp = FilterField::VideoPlayers.list(&shell.config).len();

    let nested_browsers = render_nested_child_filter(
        shell,
        FilterField::Browsers,
        "Recognized browsers",
        "Add browser .exe…",
        "Web browsers inspected against the music tab titles above. Collapses automatically when Browser music tabs is collapsed.",
        palette,
        cx,
    );

    let browser_section = glass_section_with_meta(
        "Browser detection",
        Some(format!("{} items", mt + br)),
        palette,
        vec![render_collapsible_filter_row(
            shell,
            FilterField::MusicTabs,
            "Browser music tabs",
            format!(
                "{mt} tab{} · {br} browser{}",
                if mt == 1 { "" } else { "s" },
                if br == 1 { "" } else { "s" }
            ),
            "Add music site title…",
            "Browsers stay awake for videos with sound, but tabs matching a music site here let your OLED sleep. Collapsing this row also collapses Recognized browsers.",
            Some(nested_browsers),
            palette,
            cx,
        )],
    );

    let calls_sharing_section = glass_section_with_meta(
        "Calls & screen sharing",
        Some(format!("{} items", ss + mr)),
        palette,
        vec![
            render_collapsible_filter_row(
                shell,
                FilterField::ScreenShare,
                "Screen-share windows",
                format!("{ss} item{}", if ss == 1 { "" } else { "s" }),
                "Add window title…",
                "Window titles that pause idle sweeps while you are presenting or sharing your screen.",
                None,
                palette,
                cx,
            ),
            render_collapsible_filter_row(
                shell,
                FilterField::IgnoredMics,
                "Virtual mic routers",
                format!("{mr} item{}", if mr == 1 { "" } else { "s" }),
                "Add process name…",
                "Always-on audio routers (Krisp, NVIDIA Broadcast, WaveLink) ignored so they do not falsely trigger the microphone exemption.",
                None,
                palette,
                cx,
            ),
        ],
    );

    let video_section = glass_section_with_meta(
        "Video players",
        Some(format!("{vp} item{}", if vp == 1 { "" } else { "s" })),
        palette,
        vec![render_collapsible_filter_row(
            shell,
            FilterField::VideoPlayers,
            "Silent fullscreen video players",
            format!("{vp} item{}", if vp == 1 { "" } else { "s" }),
            "Add player .exe…",
            "Video players kept awake while fullscreen even if muted (only active when Silent fullscreen video is enabled under Exemptions).",
            None,
            palette,
            cx,
        )],
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .child(header)
        .child(browser_section)
        .child(calls_sharing_section)
        .child(video_section)
        .into_any_element()
}
