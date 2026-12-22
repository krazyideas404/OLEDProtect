// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Pure #000000 OLED floating hover tooltip and cyan info badge components.

use crate::theme::ThemePalette;
use crate::tokens::RADIUS_CARD;
use gpui::{
    AnyElement, AnyView, App, Context, FontWeight, Hsla, SharedString, Window, div,
    linear_color_stop, linear_gradient, prelude::*, px,
};

/// Smoked-obsidian floating tooltip rendered on hover over any interactive control.
pub struct HoverTooltipView {
    title: SharedString,
    body: SharedString,
    palette: ThemePalette,
}

impl HoverTooltipView {
    pub fn new(
        title: impl Into<SharedString>,
        body: impl Into<SharedString>,
        palette: ThemePalette,
    ) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            palette,
        }
    }
}

impl Render for HoverTooltipView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        div()
            .max_w(px(340.0))
            .bg(linear_gradient(
                180.0,
                linear_color_stop(Hsla::from(p.bg_tooltip_top), 0.0),
                linear_color_stop(Hsla::from(p.bg_tooltip_bottom), 1.0),
            ))
            .border_1()
            .border_color(p.border_strong)
            .rounded(RADIUS_CARD)
            .shadow(p.tooltip_shadows())
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(div().h(px(2.0)).w_full().bg(p.accent))
            .child(
                div()
                    .px(px(13.0))
                    .py(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .child(
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded_full()
                                    .bg(p.accent)
                                    .flex_shrink_0(),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(self.title.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(self.body.clone()),
                    ),
            )
    }
}

pub fn build_tooltip(
    title: &'static str,
    body: &'static str,
    palette: ThemePalette,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_window, cx| {
        cx.new(|_| HoverTooltipView::new(title, body, palette))
            .into()
    }
}

pub fn build_tooltip_owned(
    title: String,
    body: String,
    palette: ThemePalette,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_window, cx| {
        cx.new(|_| HoverTooltipView::new(title.clone(), body.clone(), palette))
            .into()
    }
}

/// Compact 16x16px cyan `?` info badge placed next to setting labels.
pub fn info_badge(palette: ThemePalette) -> AnyElement {
    div()
        .w(px(16.0))
        .h(px(16.0))
        .rounded_full()
        .bg(palette.info_soft)
        .border_1()
        .border_color(palette.info_border)
        .flex()
        .items_center()
        .justify_center()
        .text_color(palette.info)
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .flex_shrink_0()
        .child("?")
        .into_any_element()
}
