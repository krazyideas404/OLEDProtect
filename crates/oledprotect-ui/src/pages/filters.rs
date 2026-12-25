// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 4: Filters — Dedicated zero-overlap editor for helper filters:
// Browser music tabs + Recognized browsers, Screen-share windows, Virtual mic routers,
// and Silent fullscreen video players.

use crate::components::glass_card::{glass_card, hairline_divider};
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
    width: f32,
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
                .w(px(width))
                .h(px(28.0))
                .px(px(10.0))
                .rounded(tokens::RADIUS_CHIP)
                .bg(p.bg_surface_raised)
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
                .h(px(28.0))
                .px(px(11.0))
                .rounded(tokens::RADIUS_CHIP)
                .bg(p.bg_control)
                .border_1()
                .border_color(p.border_strong)
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_primary)
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_control_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.commit_filter_entry(field, cx);
                }))
                .child("Add"),
        )
        .into_any_element()
}

fn render_chips(
    shell: &OLEDProtectShell,
    field: FilterField,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let items = field.list(&shell.config);
    let mut wrap = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(6.0))
        .flex_wrap();

    if items.is_empty() {
        return div()
            .text_xs()
            .text_color(p.text_tertiary)
            .child("None configured")
            .into_any_element();
    }

    for (idx, val) in items.iter().enumerate() {
        let val_owned = val.clone();
        let remove_tip = format!("Remove '{val}' from {} (Ctrl+Z to undo).", field.label());
        wrap = wrap.child(
            div()
                .id(SharedString::from(format!(
                    "filter-chip-{}-{idx}",
                    field.slug()
                )))
                .h(px(26.0))
                .pl(px(10.0))
                .pr(px(6.0))
                .rounded(tokens::RADIUS_CHIP)
                .bg(p.bg_surface_raised)
                .border_1()
                .border_color(p.border_subtle)
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(p.text_primary)
                        .whitespace_nowrap()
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
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.danger_soft))
                        .tooltip(build_tooltip_owned(format!("Remove {val}"), remove_tip, p))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_filter_entry(field, val_owned.clone(), cx);
                        }))
                        .child(icons::icon(icons::IconKind::Close, 10.0, p.text_tertiary)),
                ),
        );
    }

    wrap.into_any_element()
}

fn render_single_filter_card(
    shell: &OLEDProtectShell,
    field: FilterField,
    title: &'static str,
    placeholder: &'static str,
    tip_body: &'static str,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let count = field.list(&shell.config).len();

    glass_card(
        palette,
        vec![
            div()
                .id(SharedString::from(format!("filter-card-{}", field.slug())))
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .tooltip(build_tooltip(title, tip_body, p))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .font_family(tokens::FONT_MONO)
                                        .text_xs()
                                        .text_color(p.text_tertiary)
                                        .child(count.to_string()),
                                ),
                        )
                        .child(render_inline_add(
                            shell,
                            field,
                            placeholder,
                            180.0,
                            palette,
                            cx,
                        )),
                )
                .child(render_chips(shell, field, palette, cx))
                .into_any_element(),
        ],
    )
}

pub fn render_filters_page(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let music_count = FilterField::MusicTabs.list(&shell.config).len();

    // Card 1: Browser music tabs + Recognized browsers (paired cleanly inside one card)
    let browser_music_card = glass_card(
        palette,
        vec![
            div()
                .id("filter-card-music-tabs")
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .tooltip(build_tooltip(
                    "Browser music tabs",
                    "Browsers stay awake automatically for videos with sound. If the browser tab title matches a music site here, it lets your OLED sleep instead.",
                    p,
                ))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child("Browser music tabs"),
                                )
                                .child(
                                    div()
                                        .font_family(tokens::FONT_MONO)
                                        .text_xs()
                                        .text_color(p.text_tertiary)
                                        .child(music_count.to_string()),
                                ),
                        )
                        .child(render_inline_add(
                            shell,
                            FilterField::MusicTabs,
                            "Add music site title…",
                            180.0,
                            palette,
                            cx,
                        )),
                )
                .child(render_chips(shell, FilterField::MusicTabs, palette, cx))
                .into_any_element(),
            hairline_divider(palette),
            div()
                .id("filter-card-browsers")
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .tooltip(build_tooltip(
                    "Recognized browsers",
                    "Web browsers inspected against the music tab titles above.",
                    p,
                ))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .flex_wrap()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_secondary)
                                .child("Recognized browsers"),
                        )
                        .child(render_inline_add(
                            shell,
                            FilterField::Browsers,
                            "Add browser .exe…",
                            152.0,
                            palette,
                            cx,
                        )),
                )
                .child(render_chips(shell, FilterField::Browsers, palette, cx))
                .into_any_element(),
        ],
    );

    let screen_share_card = render_single_filter_card(
        shell,
        FilterField::ScreenShare,
        "Screen-share windows",
        "Add window title…",
        "Window titles that pause idle sweeps while you are presenting or sharing your screen.",
        palette,
        cx,
    );

    let mic_routers_card = render_single_filter_card(
        shell,
        FilterField::IgnoredMics,
        "Virtual mic routers",
        "Add process name…",
        "Always-on audio routers (Krisp, NVIDIA Broadcast, WaveLink) ignored so they don't falsely trigger the microphone exemption.",
        palette,
        cx,
    );

    let video_players_card = render_single_filter_card(
        shell,
        FilterField::VideoPlayers,
        "Silent fullscreen video players",
        "Add player .exe…",
        "Video players kept awake while fullscreen even if muted (only active when Silent fullscreen video is enabled under Exemptions).",
        palette,
        cx,
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .font_family(tokens::FONT_DISPLAY)
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_primary)
                .child("Filters"),
        )
        .child(browser_music_card)
        .child(screen_share_card)
        .child(mic_routers_card)
        .child(video_players_card)
        .into_any_element()
}
