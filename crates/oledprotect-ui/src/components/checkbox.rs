// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Clean WinUI 3 / Pure OLED checkbox visual supporting interactive and locked-required states.

use crate::theme::ThemePalette;
use gpui::{AnyElement, FontWeight, div, prelude::*, px};

/// Renders an 18x18px WinUI 3 / OLED checkbox with emerald fill when checked and muted fill when locked.
pub fn render_checkbox(checked: bool, locked: bool, palette: &ThemePalette) -> AnyElement {
    let p = *palette;

    div()
        .w(px(18.0))
        .h(px(18.0))
        .rounded(px(5.0))
        .border_1()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .when(checked && !locked, |d| {
            d.bg(p.accent)
                .border_color(p.accent)
                .text_color(p.text_on_accent)
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .child("✓")
        })
        .when(checked && locked, |d| {
            d.bg(p.accent_soft)
                .border_color(p.accent_border)
                .text_color(p.accent)
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .child("✓")
        })
        .when(!checked && locked, |d| {
            d.bg(p.bg_control_disabled).border_color(p.border_hairline)
        })
        .when(!checked && !locked, |d| {
            d.bg(p.bg_control).border_color(p.border_strong)
        })
        .into_any_element()
}
