// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Recessed Liquid-Glass segmented selector with dual hover tooltips and inspector hooks.

use crate::ui::components::tooltip::build_tooltip;
use crate::ui::theme::ThemePalette;
use crate::ui::tokens::RADIUS_CONTROL;
use gpui::{AnyElement, App, FontWeight, SharedString, Window, div, prelude::*, px};

/// Renders a recessed segmented pill bar where each option provides dual hover explanations.
pub fn render_segmented_bar(
    id: &'static str,
    options: &[(&'static str, &'static str)],
    selected: Option<usize>,
    palette: &ThemePalette,
    on_hover: impl Fn(&'static str, &'static str, &mut Window, &mut App) + Copy + 'static,
    on_pick: impl Fn(usize, &mut Window, &mut App) + Copy + 'static,
) -> AnyElement {
    let p = *palette;

    let mut track = div()
        .id(id)
        .w_full()
        .rounded(px(10.0))
        .p(px(3.0))
        .bg(p.bg_segment_track)
        .border_1()
        .border_color(p.border_subtle)
        .flex()
        .items_center()
        .gap(px(3.0));

    for (idx, &(label, explanation)) in options.iter().enumerate() {
        let is_active = selected == Some(idx);
        let seg_id = SharedString::from(format!("{id}-{idx}"));

        track = track.child(
            div()
                .id(seg_id)
                .flex_1()
                .min_w_0()
                .h(px(30.0))
                .px(px(10.0))
                .rounded(RADIUS_CONTROL)
                .border_1()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .cursor_pointer()
                .when(is_active, |d| {
                    d.bg(p.bg_segment_active)
                        .border_color(p.accent_border)
                        .text_color(p.accent)
                        .font_weight(FontWeight::SEMIBOLD)
                        .shadow(p.accent_glow_shadow())
                })
                .when(!is_active, |d| {
                    d.border_color(p.transparent())
                        .text_color(p.text_secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(move |s| s.bg(p.bg_row_hover).text_color(p.text_primary))
                })
                .tooltip(build_tooltip(label, explanation, p))
                .on_hover(move |hovered, window, cx| {
                    if *hovered {
                        on_hover(label, explanation, window, cx);
                    }
                })
                .on_click(move |_, window, cx| {
                    on_pick(idx, window, cx);
                })
                .child(div().truncate().child(label)),
        );
    }

    track.into_any_element()
}
