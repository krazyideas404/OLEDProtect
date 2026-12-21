// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// WinUI 3 Fluent 2 OLED pill toggle switch and rounded visual-picker checkbox.

use crate::ui::theme::ThemePalette;
use gpui::{AnyElement, FontWeight, div, prelude::*, px};

/// WinUI 3 Fluent 2 `44x22px` pill toggle switch with luminous emerald active glow.
pub fn render_toggle_switch(checked: bool, palette: &ThemePalette) -> AnyElement {
    let p = *palette;

    div()
        .w(px(44.0))
        .h(px(22.0))
        .rounded_full()
        .border_1()
        .px(px(3.0))
        .flex()
        .items_center()
        .flex_shrink_0()
        .when(checked, |d| {
            d.bg(p.accent)
                .border_color(p.accent)
                .shadow(p.accent_glow_shadow())
                .justify_end()
                .child(
                    div()
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded_full()
                        .bg(p.text_on_accent),
                )
        })
        .when(!checked, |d| {
            d.bg(p.toggle_off_track)
                .border_color(p.toggle_off_border)
                .justify_start()
                .child(
                    div()
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded_full()
                        .bg(p.toggle_off_knob),
                )
        })
        .into_any_element()
}

/// Compact `18x18px` rounded-5 checkbox for the visual Apps & Media picker.
pub fn render_checkbox(checked: bool, palette: &ThemePalette) -> AnyElement {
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
        .when(checked, |d| {
            d.bg(p.accent)
                .border_color(p.accent)
                .text_color(p.text_on_accent)
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .child("✓")
        })
        .when(!checked, |d| {
            d.bg(p.bg_control).border_color(p.border_strong)
        })
        .into_any_element()
}
