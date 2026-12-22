// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Shared non-truncated bottom Hover Inspector Dock used by both Settings and Setup Wizard.

use crate::state::HoverInfo;
use crate::theme::ThemePalette;
use crate::tokens::{INSPECTOR_DOCK_MIN_H, RADIUS_CHIP};
use gpui::{AnyElement, FontWeight, div, prelude::*, px};

/// Renders the persistent bottom inspector dock displaying full, non-truncated hover help.
pub fn render_inspector_dock(hover: &HoverInfo, palette: &ThemePalette) -> AnyElement {
    let p = *palette;

    div()
        .w_full()
        .min_h(INSPECTOR_DOCK_MIN_H)
        .bg(p.bg_inspector)
        .border_t_1()
        .border_color(p.border_subtle)
        .px(px(16.0))
        .py(px(8.0))
        .flex()
        .items_start()
        .gap(px(10.0))
        .flex_shrink_0()
        .child(
            div()
                .px(px(8.0))
                .py(px(2.0))
                .rounded(RADIUS_CHIP)
                .bg(p.info_soft)
                .border_1()
                .border_color(p.info_border)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.info)
                .flex_shrink_0()
                .child(hover.title.clone()),
        )
        // Deliberately NO `.truncate()` so every hover explanation reads cleanly without clipping.
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(p.text_secondary)
                .child(hover.body.clone()),
        )
        .into_any_element()
}
