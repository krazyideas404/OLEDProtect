// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Calm Pure OLED segmented selector + compact inline preset pills, both with 100% dual hover
// explanations (floating HoverTooltipView + bottom InspectorDock hooks).

use crate::components::tooltip::build_tooltip;
use crate::theme::ThemePalette;
use crate::tokens::{PRESET_PILL_H, RADIUS_CONTROL, SEGMENTED_H};
use gpui::{AnyElement, App, FontWeight, SharedString, Window, div, prelude::*, px};

/// Renders a full-width recessed segmented bar where each option provides dual hover explanations.
/// The active segment uses a calm raised neutral surface (no neon fill, no glow).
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
        .bg(p.bg_card_recessed)
        .border_1()
        .border_color(p.border_whisper)
        .flex()
        .items_center()
        .gap(px(2.0));

    for (idx, &(label, explanation)) in options.iter().enumerate() {
        let is_active = selected == Some(idx);
        let seg_id = SharedString::from(format!("{id}-{idx}"));

        track = track.child(
            div()
                .id(seg_id)
                .flex_1()
                .min_w_0()
                .h(SEGMENTED_H)
                .px(px(10.0))
                .rounded(RADIUS_CONTROL)
                .border_1()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .cursor_pointer()
                .when(is_active, |d| {
                    d.bg(p.bg_control_hover)
                        .border_color(p.border_subtle)
                        .text_color(p.text_primary)
                        .font_weight(FontWeight::SEMIBOLD)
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

/// Renders a compact, auto-width inline preset pill group (e.g. `2m · 5m · 10m`) designed to sit
/// right-aligned in a card header row. Total width stays ~140-165px for three short labels.
/// The active pill gets a calm neutral raised surface with a tiny accent underline dot.
pub fn render_preset_pills(
    id: &'static str,
    options: &[(&'static str, &'static str)],
    selected: Option<usize>,
    palette: &ThemePalette,
    on_hover: impl Fn(&'static str, &'static str, &mut Window, &mut App) + Copy + 'static,
    on_pick: impl Fn(usize, &mut Window, &mut App) + Copy + 'static,
) -> AnyElement {
    let p = *palette;

    let mut group = div()
        .id(id)
        .flex_shrink_0()
        .p(px(2.0))
        .rounded_full()
        .bg(p.bg_card_recessed)
        .border_1()
        .border_color(p.border_whisper)
        .flex()
        .items_center()
        .gap(px(2.0));

    for (idx, &(label, explanation)) in options.iter().enumerate() {
        let is_active = selected == Some(idx);
        let pill_id = SharedString::from(format!("{id}-{idx}"));

        group = group.child(
            div()
                .id(pill_id)
                .h(PRESET_PILL_H)
                .min_w(px(44.0))
                .px(px(10.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.0))
                .text_xs()
                .whitespace_nowrap()
                .cursor_pointer()
                .when(is_active, |d| {
                    d.bg(p.bg_control_hover)
                        .text_color(p.text_primary)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(div().w(px(4.0)).h(px(4.0)).rounded_full().bg(p.accent))
                })
                .when(!is_active, |d| {
                    d.text_color(p.text_secondary)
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
                .child(label),
        );
    }

    group.into_any_element()
}
