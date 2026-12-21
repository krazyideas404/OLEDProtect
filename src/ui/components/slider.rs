// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Interactive Liquid-Glass horizontal slider with click-to-seek and pointer-drag scrubbing.

use crate::ui::theme::ThemePalette;
use gpui::{
    AnyElement, App, Bounds, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Window, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use std::cell::Cell;
use std::rc::Rc;

/// Shared layout bounds captured during prepaint so mouse positions map cleanly to `[0.0, 1.0]`.
pub type SliderTrackBounds = Rc<Cell<Bounds<Pixels>>>;

fn compute_ratio(x: Pixels, bounds: Bounds<Pixels>) -> Option<f32> {
    if bounds.size.width > px(1.0) {
        let ratio: f32 = ((x - bounds.origin.x) / bounds.size.width).clamp(0.0, 1.0);
        Some(ratio)
    } else {
        None
    }
}

/// Renders an interactive WinUI 3 / Liquid-Glass slider supporting click-to-seek and drag scrubbing.
///
/// The `on_ratio` callback receives `(ratio, commit, window, cx)` where `commit` is `true` on
/// mouse-down and mouse-up, and `false` during live pointer drag scrubbing.
pub fn render_glass_slider(
    id: &'static str,
    ratio: f32,
    bounds_cell: SliderTrackBounds,
    palette: &ThemePalette,
    on_ratio: impl Fn(f32, bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let clamped = ratio.clamp(0.0, 1.0);
    let on_ratio = Rc::new(on_ratio);

    let bounds_prepaint = bounds_cell.clone();
    let bounds_down = bounds_cell.clone();
    let bounds_move = bounds_cell.clone();
    let bounds_up = bounds_cell;

    let cb_down = on_ratio.clone();
    let cb_move = on_ratio.clone();
    let cb_up = on_ratio;

    div()
        .id(id)
        .relative()
        .h(px(28.0))
        .flex_1()
        .min_w(px(120.0))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            move |ev: &MouseDownEvent, window: &mut Window, cx: &mut App| {
                if let Some(t) = compute_ratio(ev.position.x, bounds_down.get()) {
                    cb_down(t, true, window, cx);
                }
            },
        )
        .on_mouse_move(
            move |ev: &MouseMoveEvent, window: &mut Window, cx: &mut App| {
                if ev.pressed_button != Some(MouseButton::Left) {
                    return;
                }
                if let Some(t) = compute_ratio(ev.position.x, bounds_move.get()) {
                    cb_move(t, false, window, cx);
                }
            },
        )
        .on_mouse_up(
            MouseButton::Left,
            move |ev: &MouseUpEvent, window: &mut Window, cx: &mut App| {
                if let Some(t) = compute_ratio(ev.position.x, bounds_up.get()) {
                    cb_up(t, true, window, cx);
                }
            },
        )
        // Zero-cost prepaint bounds capture for accurate pointer-to-ratio mapping
        .child(
            canvas(
                move |bounds, _window, _cx| {
                    bounds_prepaint.set(bounds);
                },
                |_bounds, _state, _window, _cx| {},
            )
            .absolute()
            .inset_0(),
        )
        // 6px recessed frosted groove with emerald-teal gradient fill
        .child(
            div()
                .absolute()
                .top(px(11.0))
                .left_0()
                .right_0()
                .h(px(6.0))
                .rounded_full()
                .bg(palette.slider_track)
                .border_1()
                .border_color(palette.border_subtle)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(clamped))
                        .rounded_full()
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(Hsla::from(palette.accent_teal), 0.0),
                            linear_color_stop(Hsla::from(palette.accent), 1.0),
                        )),
                ),
        )
        // WinUI 3 18x18px circular glass thumb with 8px emerald core
        .child(
            div()
                .absolute()
                .top(px(5.0))
                .left(relative(clamped))
                .ml(px(-9.0))
                .w(px(18.0))
                .h(px(18.0))
                .rounded_full()
                .bg(palette.slider_thumb_ring)
                .border_1()
                .border_color(palette.border_strong)
                .shadow(palette.accent_glow_shadow())
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(8.0))
                        .h(px(8.0))
                        .rounded_full()
                        .bg(palette.accent),
                ),
        )
        .into_any_element()
}
