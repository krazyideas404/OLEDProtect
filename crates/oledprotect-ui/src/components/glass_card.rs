// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Pure #000000 OLED whisper-subtle obsidian card, grouped section container, hairline dividers,
// quiet tags, and calm semantic status pills.

use crate::theme::ThemePalette;
use crate::tokens::RADIUS_CARD;
use gpui::{AnyElement, FontWeight, Rgba, SharedString, div, prelude::*, px};

/// Flat whisper-subtle obsidian card (`bg_surface`) with an ultra-thin low-alpha hairline rim.
/// No gradients, no glow: calm, editorial, ultra-low APL.
pub fn glass_card(palette: &ThemePalette, children: Vec<AnyElement>) -> AnyElement {
    div()
        .w_full()
        .rounded(RADIUS_CARD)
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_whisper)
        .overflow_hidden()
        .flex()
        .flex_col()
        .children(children)
        .into_any_element()
}

/// Ultra-thin inset hairline divider used between rows inside a card.
pub fn hairline_divider(palette: &ThemePalette) -> AnyElement {
    div()
        .mx(px(16.0))
        .h(px(1.0))
        .bg(palette.divider)
        .into_any_element()
}

/// Quiet small-caps eyebrow caption paired with a `glass_card` and hairline row dividers.
pub fn glass_section(title: &str, palette: &ThemePalette, rows: Vec<AnyElement>) -> AnyElement {
    let total = rows.len();
    let mut card_children: Vec<AnyElement> = Vec::with_capacity(total.saturating_mul(2));

    for (idx, row) in rows.into_iter().enumerate() {
        card_children.push(row);
        if idx + 1 < total {
            card_children.push(hairline_divider(palette));
        }
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .pl(px(2.0))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.text_tertiary)
                .child(title.to_uppercase()),
        )
        .child(glass_card(palette, card_children))
        .into_any_element()
}

/// Calm semantic pill: tiny status dot + label on a whisper fill with a hairline rim.
pub fn status_pill(
    label: impl Into<SharedString>,
    color: Rgba,
    bg: Rgba,
    border: Rgba,
) -> AnyElement {
    div()
        .h(px(22.0))
        .px(px(9.0))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .gap(px(6.0))
        .flex_shrink_0()
        .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(color))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .whitespace_nowrap()
                .child(label.into()),
        )
        .into_any_element()
}

/// Quiet, borderless micro-tag (e.g. `Audio`, `Visible`, `Fullscreen`) for list rows.
pub fn quiet_tag(
    label: impl Into<SharedString>,
    color: Rgba,
    palette: &ThemePalette,
) -> AnyElement {
    div()
        .h(px(18.0))
        .px(px(7.0))
        .rounded(px(5.0))
        .bg(palette.bg_control)
        .flex()
        .items_center()
        .flex_shrink_0()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .whitespace_nowrap()
        .child(label.into())
        .into_any_element()
}

/// Calm green `Running` status pill for live processes and active daemon state.
pub fn running_pill(palette: &ThemePalette) -> AnyElement {
    status_pill(
        "Running",
        palette.success,
        palette.success_soft,
        palette.success_border,
    )
}
