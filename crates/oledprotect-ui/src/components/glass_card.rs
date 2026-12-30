// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Pure #000000 OLED whisper-subtle obsidian card, grouped section container, hairline dividers,
// quiet tags, and calm semantic status pills.

use crate::icons::{self, IconKind};
use crate::theme::ThemePalette;
use crate::tokens::{FONT_DISPLAY, PAGE_HEADER_MIN_H, RADIUS_CARD, RADIUS_CHIP};
use gpui::{AnyElement, FontWeight, Pixels, Rgba, SharedString, div, prelude::*, px};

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

/// Shared 36px-minimum page header used identically across every tab (`Protection`, `Exemptions`,
/// `Apps & Rules`, `Filters`, `Presets`, `Live Activity`). Wraps cleanly at narrow window widths.
pub fn page_header(
    title: &'static str,
    leading_extra: Option<AnyElement>,
    trailing_actions: Option<AnyElement>,
    palette: &ThemePalette,
) -> AnyElement {
    div()
        .w_full()
        .min_h(PAGE_HEADER_MIN_H)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .flex_wrap()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .min_w_0()
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary)
                        .whitespace_nowrap()
                        .child(title),
                )
                .when_some(leading_extra, |d, extra| d.child(extra)),
        )
        .when_some(trailing_actions, |d, actions| d.child(actions))
        .into_any_element()
}

/// Quiet uppercase eyebrow caption with optional right-aligned sans-serif count, paired with a
/// `glass_card` and inset hairline row dividers.
pub fn glass_section_with_meta(
    title: &str,
    trailing_meta: Option<String>,
    palette: &ThemePalette,
    rows: Vec<AnyElement>,
) -> AnyElement {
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
        .gap(px(8.0))
        .child(
            div()
                .w_full()
                .px(px(4.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_tertiary)
                        .child(title.to_uppercase()),
                )
                .when_some(trailing_meta, |d, meta| {
                    d.child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(palette.text_tertiary)
                            .whitespace_nowrap()
                            .child(meta),
                    )
                }),
        )
        .child(glass_card(palette, card_children))
        .into_any_element()
}

/// Quiet uppercase eyebrow caption paired with a `glass_card` and hairline row dividers.
pub fn glass_section(title: &str, palette: &ThemePalette, rows: Vec<AnyElement>) -> AnyElement {
    glass_section_with_meta(title, None, palette, rows)
}

/// Crisp bordered disclosure chevron badge used uniformly on collapsible sections (`Timing`,
/// `Advanced signals`, and collapsible `Filters` parent/child rows).
pub fn disclosure_chevron(expanded: bool, compact: bool, palette: &ThemePalette) -> AnyElement {
    let box_sz = if compact { 22.0 } else { 24.0 };
    let icon_sz = if compact { 11.0 } else { 12.0 };
    let icon_kind = if expanded {
        IconKind::ChevronDown
    } else {
        IconKind::ChevronRight
    };
    let icon_col = if expanded {
        palette.text_primary
    } else {
        palette.text_secondary
    };

    div()
        .w(px(box_sz))
        .h(px(box_sz))
        .rounded(RADIUS_CHIP)
        .bg(palette.bg_control)
        .border_1()
        .border_color(palette.border_whisper)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .child(icons::icon(icon_kind, icon_sz, icon_col))
        .into_any_element()
}

/// Estimates an optically uniform pixel width for every pill in a group so all pills match the
/// widest label in that group (clamped cleanly to `[min_px, max_px]` with ellipsis overflow).
pub fn uniform_pill_width<S: AsRef<str>>(
    items: &[S],
    extra_px: f32,
    min_px: f32,
    max_px: f32,
) -> Pixels {
    let mut max_text_px = 0.0_f32;
    for item in items {
        let mut w = 0.0_f32;
        for ch in item.as_ref().chars() {
            w += match ch {
                'i' | 'l' | 'I' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' | ' ' => 3.6,
                'f' | 'j' | 'r' | 't' | '(' | ')' | '-' => 4.8,
                'm' | 'w' | 'M' | 'W' => 9.6,
                c if c.is_ascii_uppercase() => 7.8,
                _ => 6.8,
            };
        }
        if w > max_text_px {
            max_text_px = w;
        }
    }
    px((max_text_px + extra_px).ceil().clamp(min_px, max_px))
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

/// Quiet capsule micro-tag (e.g. `Audio`, `Visible`, `Fullscreen`) for list rows.
pub fn quiet_tag(
    label: impl Into<SharedString>,
    color: Rgba,
    palette: &ThemePalette,
) -> AnyElement {
    div()
        .h(px(22.0))
        .min_w(px(72.0))
        .px(px(9.0))
        .rounded_full()
        .bg(palette.bg_control)
        .border_1()
        .border_color(palette.border_whisper)
        .flex()
        .items_center()
        .justify_center()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_pill_width_matches_widest_item_and_clamps() {
        let short = ["Chat", "Music"];
        let with_long = ["Chat", "Music", "Streaming"];
        let w_short = uniform_pill_width(&short, 24.0, 68.0, 140.0);
        let w_long = uniform_pill_width(&with_long, 24.0, 68.0, 140.0);
        assert!(w_long > w_short, "widest label should expand group width");

        let huge = ["ThisIsAnExtremelyLongCustomFilterEntryNameThatExceedsMax"];
        let w_clamped = uniform_pill_width(&huge, 40.0, 92.0, 224.0);
        assert_eq!(w_clamped, px(224.0));

        let empty: [&str; 0] = [];
        assert_eq!(uniform_pill_width(&empty, 24.0, 68.0, 140.0), px(68.0));
    }
}
