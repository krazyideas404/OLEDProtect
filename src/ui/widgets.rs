// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Reusable GPUI 0.3.0 UI widgets styled in the Apple Music x Discord x Spotify OLED aesthetic.

use crate::ui::theme::{self, c};
use gpui::{
    AnyElement, AnyView, App, Context, FontWeight, SharedString, Window, WindowControlArea, div,
    prelude::*, px,
};

/// Frosted dark floating tooltip view shown on hover over any setting, control, or nav item.
pub struct HoverTooltipView {
    title: SharedString,
    body: SharedString,
}

impl HoverTooltipView {
    pub fn new(title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
        }
    }
}

impl Render for HoverTooltipView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(340.))
            .bg(c(0x10141D))
            .border_1()
            .border_color(c(theme::BORDER_HIGHLIGHT))
            .rounded(px(10.))
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(div().h(px(2.)).w_full().bg(c(theme::ACCENT)))
            .child(
                div()
                    .px(px(13.))
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(
                                div()
                                    .w(px(6.))
                                    .h(px(6.))
                                    .rounded_full()
                                    .bg(c(theme::ACCENT))
                                    .flex_shrink_0(),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(theme::TEXT_PRIMARY))
                                    .child(self.title.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::TEXT_SECONDARY))
                            .child(self.body.clone()),
                    ),
            )
    }
}

pub fn build_tooltip(
    title: &'static str,
    body: &'static str,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_window, cx| cx.new(|_| HoverTooltipView::new(title, body)).into()
}

pub fn build_tooltip_owned(
    title: String,
    body: String,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_window, cx| {
        cx.new(|_| HoverTooltipView::new(title.clone(), body.clone()))
            .into()
    }
}

/// Custom pure-black OLED Windows titlebar supporting native Windows 11 Snap Layouts,
/// drag-to-move, double-click maximize, and custom window controls.
pub fn render_custom_titlebar(window: &Window) -> AnyElement {
    let is_max = window.is_maximized();
    let max_glyph = if is_max { "❐" } else { "□" };

    div()
        .h(px(34.))
        .w_full()
        .bg(c(theme::PURE_BLACK))
        .flex()
        .items_center()
        .justify_between()
        .pl(px(14.))
        .child(
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .gap(px(8.))
                .window_control_area(WindowControlArea::Drag)
                .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(c(theme::ACCENT)))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(theme::TEXT_SECONDARY))
                        .child("StillGuard  •  OLED Panel Protection"),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .h_full()
                .child(
                    div()
                        .id("win-min")
                        .w(px(44.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .text_color(c(theme::TEXT_SECONDARY))
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Min)
                        .hover(|s| s.bg(c(theme::SURFACE_HOVER)).text_color(c(theme::TEXT_PRIMARY)))
                        .on_click(|_, window, _| window.minimize_window())
                        .child("—"),
                )
                .child(
                    div()
                        .id("win-max")
                        .w(px(44.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .text_color(c(theme::TEXT_SECONDARY))
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Max)
                        .hover(|s| s.bg(c(theme::SURFACE_HOVER)).text_color(c(theme::TEXT_PRIMARY)))
                        .on_click(|_, window, _| window.zoom_window())
                        .child(max_glyph),
                )
                .child(
                    div()
                        .id("win-close")
                        .w(px(46.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_sm()
                        .text_color(c(theme::TEXT_SECONDARY))
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Close)
                        .hover(|s| s.bg(c(theme::DANGER)).text_color(c(theme::TEXT_PRIMARY)))
                        .on_click(|_, window, _| window.remove_window())
                        .child("×"),
                ),
        )
        .into_any_element()
}

/// Smooth pill toggle switch styled like Apple Music / Discord / Spotify settings.
pub fn render_toggle_switch(checked: bool) -> AnyElement {
    let track_bg = if checked {
        c(theme::ACCENT)
    } else {
        c(0x283042)
    };
    let border_col = if checked {
        c(theme::ACCENT)
    } else {
        c(theme::BORDER_HIGHLIGHT)
    };
    let knob_col = if checked {
        c(0xFFFFFF)
    } else {
        c(0xD0DAE8)
    };

    div()
        .w(px(46.))
        .h(px(24.))
        .rounded_full()
        .bg(track_bg)
        .border_1()
        .border_color(border_col)
        .px(px(3.))
        .flex()
        .items_center()
        .flex_shrink_0()
        .when(checked, |d| d.justify_end())
        .when(!checked, |d| d.justify_start())
        .child(
            div()
                .w(px(16.))
                .h(px(16.))
                .rounded_full()
                .bg(knob_col)
                .shadow_sm(),
        )
        .into_any_element()
}

/// Subtle Discord Blurple "?" hover info badge displayed beside every setting title.
pub fn render_info_badge() -> AnyElement {
    div()
        .w(px(16.))
        .h(px(16.))
        .rounded_full()
        .bg(c(theme::BLURPLE_SOFT))
        .border_1()
        .border_color(c(theme::BORDER_HIGHLIGHT))
        .flex()
        .items_center()
        .justify_center()
        .text_color(c(theme::BLURPLE))
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .flex_shrink_0()
        .child("?")
        .into_any_element()
}

/// Section label + rounded Discord/Apple group card container.
pub fn render_section_card(title: &str, rows: Vec<AnyElement>) -> AnyElement {
    let mut card = div()
        .w_full()
        .bg(c(theme::SURFACE))
        .border_1()
        .border_color(c(theme::BORDER))
        .rounded(px(13.))
        .py(px(5.))
        .flex()
        .flex_col();

    let total = rows.len();
    for (idx, row) in rows.into_iter().enumerate() {
        card = card.child(row);
        if idx + 1 < total {
            card = card.child(
                div()
                    .mx(px(18.))
                    .h(px(1.))
                    .bg(c(theme::BORDER_SUBTLE)),
            );
        }
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .pl(px(4.))
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(c(theme::TEXT_MUTED))
                .child(title.to_uppercase()),
        )
        .child(card)
        .into_any_element()
}

/// Custom rounded dark checkbox used inside the visual App & Keyword Picker.
pub fn render_checkbox(checked: bool) -> AnyElement {
    div()
        .w(px(18.))
        .h(px(18.))
        .rounded(px(5.))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .when(checked, |d| {
            d.bg(c(theme::ACCENT))
                .text_color(c(theme::PURE_BLACK))
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .child("✓")
        })
        .when(!checked, |d| {
            d.bg(c(theme::SURFACE_ELEVATED))
                .border_1()
                .border_color(c(theme::BORDER_HIGHLIGHT))
        })
        .into_any_element()
}
