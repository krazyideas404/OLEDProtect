// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// WinUI 3 Fluent 2 Pure OLED pill toggle switch component.

use crate::theme::ThemePalette;
use crate::tokens::{TOGGLE_H, TOGGLE_KNOB, TOGGLE_W};
use gpui::{AnyElement, div, prelude::*, px};

/// WinUI 3 Fluent 2 pill toggle switch with luminous emerald active glow.
pub fn render_toggle_switch(checked: bool, palette: &ThemePalette) -> AnyElement {
    let p = *palette;

    div()
        .w(TOGGLE_W)
        .h(TOGGLE_H)
        .rounded_full()
        .border_1()
        .px(px(2.5))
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
                        .w(TOGGLE_KNOB)
                        .h(TOGGLE_KNOB)
                        .rounded_full()
                        .bg(p.text_on_accent),
                )
        })
        .when(!checked, |d| {
            d.bg(p.toggle_off_track)
                .border_color(p.border_strong)
                .justify_start()
                .child(
                    div()
                        .w(TOGGLE_KNOB)
                        .h(TOGGLE_KNOB)
                        .rounded_full()
                        .bg(p.toggle_off_knob),
                )
        })
        .into_any_element()
}
