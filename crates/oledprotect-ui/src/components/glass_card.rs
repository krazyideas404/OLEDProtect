// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Pure #000000 OLED obsidian glass card, grouped section container, and semantic status pills.

use crate::theme::ThemePalette;
use crate::tokens::RADIUS_CARD;
use gpui::{
    AnyElement, FontWeight, Hsla, Rgba, SharedString, div, linear_color_stop, linear_gradient,
    prelude::*, px,
};

/// Ultra-low-APL obsidian glass card with 1px top inset specular highlight.
pub fn glass_card(palette: &ThemePalette, children: Vec<AnyElement>) -> AnyElement {
    div()
        .w_full()
        .rounded(RADIUS_CARD)
        .bg(linear_gradient(
            180.0,
            linear_color_stop(Hsla::from(palette.bg_card_top), 0.0),
            linear_color_stop(Hsla::from(palette.bg_card_bottom), 1.0),
        ))
        .border_1()
        .border_color(palette.border_hairline)
        .shadow(palette.card_shadows())
        .overflow_hidden()
        .flex()
        .flex_col()
        .children(children)
        .into_any_element()
}

/// Uppercase eyebrow caption paired with a `glass_card` and subtle 1px row dividers.
pub fn glass_section(title: &str, palette: &ThemePalette, rows: Vec<AnyElement>) -> AnyElement {
    let total = rows.len();
    let mut card_children: Vec<AnyElement> = Vec::with_capacity(total.saturating_mul(2));

    for (idx, row) in rows.into_iter().enumerate() {
        card_children.push(row);
        if idx + 1 < total {
            card_children.push(
                div()
                    .mx(px(16.0))
                    .h(px(1.0))
                    .bg(palette.border_subtle)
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
                .pl(px(4.0))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.text_tertiary)
                .child(title.to_uppercase()),
        )
        .child(glass_card(palette, card_children))
        .into_any_element()
}

/// Frosted semantic pill badge with a crisp geometric status dot.
pub fn status_pill(
    label: impl Into<SharedString>,
    color: Rgba,
    bg: Rgba,
    border: Rgba,
) -> AnyElement {
    div()
        .px(px(8.0))
        .py(px(2.0))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .gap(px(5.0))
        .flex_shrink_0()
        .child(div().w(px(5.5)).h(px(5.5)).rounded_full().bg(color))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(label.into()),
        )
        .into_any_element()
}

/// Frosted green `Running` status pill for live processes and active daemon state.
pub fn running_pill(palette: &ThemePalette) -> AnyElement {
    status_pill(
        "Running",
        palette.success,
        palette.success_soft,
        palette.success_border,
    )
}
