// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Interactive Liquid-Glass horizontal slider with click-to-seek and pointer-drag scrubbing.

use crate::ui::theme::ThemePalette;
use gpui::{
    AnyElement, App, Bounds, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Window, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use std::cell::Cell;
use std::rc::Rc;

/// Shared layout bounds & active drag flag persisted on the shell across re-renders so
/// pointer scrubbing stays accurate and commits cleanly once on release (inside or outside track).
#[derive(Default)]
pub struct SliderTrackState {
    pub bounds: Cell<Bounds<Pixels>>,
    pub dragging: Cell<bool>,
}

pub type SliderTrackBounds = Rc<SliderTrackState>;

pub fn new_slider_track_bounds() -> SliderTrackBounds {
    Rc::new(SliderTrackState::default())
}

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
/// The `on_ratio` callback receives `(ratio, commit, window, cx)` where `commit` is `false` on
/// mouse-down / live pointer scrubbing (preview only) and `true` exactly once on release
/// (`on_mouse_up` or `on_mouse_up_out`), ensuring a single disk write and clean single-step Undo.
pub fn render_glass_slider(
    id: &'static str,
    ratio: f32,
    track_state: SliderTrackBounds,
    palette: &ThemePalette,
    on_ratio: impl Fn(f32, bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let clamped = ratio.clamp(0.0, 1.0);
    let on_ratio = Rc::new(on_ratio);

    let state_prepaint = track_state.clone();
    let state_down = track_state.clone();
    let state_move = track_state.clone();
    let state_up = track_state.clone();
    let state_up_out = track_state;

    let cb_down = on_ratio.clone();
    let cb_move = on_ratio.clone();
    let cb_up = on_ratio.clone();
    let cb_up_out = on_ratio;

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
                state_down.dragging.set(true);
                if let Some(t) = compute_ratio(ev.position.x, state_down.bounds.get()) {
                    cb_down(t, false, window, cx);
                }
            },
        )
        .on_mouse_move(
            move |ev: &MouseMoveEvent, window: &mut Window, cx: &mut App| {
                if !state_move.dragging.get() || ev.pressed_button != Some(MouseButton::Left) {
                    return;
                }
                if let Some(t) = compute_ratio(ev.position.x, state_move.bounds.get()) {
                    cb_move(t, false, window, cx);
                }
            },
        )
        .on_mouse_up(
            MouseButton::Left,
            move |ev: &MouseUpEvent, window: &mut Window, cx: &mut App| {
                if state_up.dragging.replace(false)
                    && let Some(t) = compute_ratio(ev.position.x, state_up.bounds.get())
                {
                    cb_up(t, true, window, cx);
                }
            },
        )
        .on_mouse_up_out(
            MouseButton::Left,
            move |ev: &MouseUpEvent, window: &mut Window, cx: &mut App| {
                if state_up_out.dragging.replace(false)
                    && let Some(t) = compute_ratio(ev.position.x, state_up_out.bounds.get())
                {
                    cb_up_out(t, true, window, cx);
                }
            },
        )
        // Zero-cost prepaint bounds capture for accurate pointer-to-ratio mapping
        .child(
            canvas(
                move |bounds, _window, _cx| {
                    state_prepaint.bounds.set(bounds);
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
