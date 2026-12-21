// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Crisp geometric monochrome UI icons rendered with GPUI primitives (zero emoji font fallback bugs).

use gpui::{AnyElement, Rgba, div, prelude::*, px};

/// Brand emerald glass emblem for the titlebar.
pub fn brand_emblem(accent: Rgba, accent_soft: Rgba, accent_border: Rgba) -> AnyElement {
    div()
        .w(px(18.0))
        .h(px(18.0))
        .rounded(px(5.0))
        .bg(accent_soft)
        .border_1()
        .border_color(accent_border)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(accent))
        .into_any_element()
}

/// Crisp geometric Minimize glyph (1px horizontal stroke).
pub fn caption_minimize(color: Rgba) -> AnyElement {
    div()
        .w(px(10.0))
        .h(px(1.5))
        .rounded_full()
        .bg(color)
        .into_any_element()
}

/// Crisp geometric Maximize / Restore glyph.
pub fn caption_maximize(maximized: bool, color: Rgba) -> AnyElement {
    if maximized {
        div()
            .relative()
            .w(px(11.0))
            .h(px(11.0))
            .child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .right(px(0.0))
                    .w(px(8.0))
                    .h(px(8.0))
                    .rounded(px(1.5))
                    .border_1()
                    .border_color(color),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(0.0))
                    .left(px(0.0))
                    .w(px(8.0))
                    .h(px(8.0))
                    .rounded(px(1.5))
                    .border_1()
                    .border_color(color),
            )
            .into_any_element()
    } else {
        div()
            .w(px(9.5))
            .h(px(9.5))
            .rounded(px(1.5))
            .border_1()
            .border_color(color)
            .into_any_element()
    }
}

/// Crisp geometric Pause (two vertical bars) or Play glyph.
pub fn pause_or_play_icon(is_paused: bool, color: Rgba) -> AnyElement {
    if is_paused {
        div()
            .text_xs()
            .text_color(color)
            .child("▶")
            .into_any_element()
    } else {
        div()
            .flex()
            .items_center()
            .gap(px(2.5))
            .child(div().w(px(2.0)).h(px(9.0)).rounded_full().bg(color))
            .child(div().w(px(2.0)).h(px(9.0)).rounded_full().bg(color))
            .into_any_element()
    }
}

/// Crisp geometric OLED Desktop Sweep icon (horizontal tray line + top indicator).
pub fn sweep_icon(color: Rgba) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(2.0))
        .child(div().w(px(6.0)).h(px(1.5)).rounded_full().bg(color))
        .child(div().w(px(10.0)).h(px(2.0)).rounded_full().bg(color))
        .into_any_element()
}

/// Monochrome geometric navigation icons for the 4 consolidated tabs.
pub fn nav_icon(idx: usize, color: Rgba) -> AnyElement {
    match idx {
        // 0: Protection (shield / concentric ring)
        0 => div()
            .w(px(14.0))
            .h(px(14.0))
            .rounded_full()
            .border_2()
            .border_color(color)
            .flex()
            .items_center()
            .justify_center()
            .child(div().w(px(4.5)).h(px(4.5)).rounded_full().bg(color))
            .into_any_element(),
        // 1: Exemptions (4-point diamond spark)
        1 => div()
            .w(px(13.0))
            .h(px(13.0))
            .rounded(px(3.0))
            .border_1()
            .border_color(color)
            .flex()
            .items_center()
            .justify_center()
            .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(color))
            .into_any_element(),
        // 2: Apps & Media (2x2 bento grid)
        2 => div()
            .w(px(13.0))
            .h(px(13.0))
            .flex()
            .flex_wrap()
            .gap(px(2.0))
            .child(div().w(px(5.0)).h(px(5.0)).rounded(px(1.5)).bg(color))
            .child(div().w(px(5.0)).h(px(5.0)).rounded(px(1.5)).border_1().border_color(color))
            .child(div().w(px(5.0)).h(px(5.0)).rounded(px(1.5)).border_1().border_color(color))
            .child(div().w(px(5.0)).h(px(5.0)).rounded(px(1.5)).bg(color))
            .into_any_element(),
        // 3: System & Live (3 ascending signal bars)
        _ => div()
            .h(px(13.0))
            .flex()
            .items_end()
            .gap(px(2.0))
            .child(div().w(px(2.5)).h(px(5.0)).rounded_full().bg(color))
            .child(div().w(px(2.5)).h(px(9.0)).rounded_full().bg(color))
            .child(div().w(px(2.5)).h(px(13.0)).rounded_full().bg(color))
            .into_any_element(),
    }
}
