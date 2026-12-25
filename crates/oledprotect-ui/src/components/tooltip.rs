// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Pure #000000 OLED floating hover tooltip and cyan info badge components.

use crate::theme::ThemePalette;
use crate::tokens::RADIUS_CARD;
use gpui::{
    AnyElement, AnyView, App, Context, FontWeight, Hsla, SharedString, Window, div,
    linear_color_stop, linear_gradient, prelude::*, px,
};
use std::time::Duration;

const TOOLTIP_AUTO_DISMISS: Duration = Duration::from_secs(10);

/// Smoked-obsidian floating tooltip rendered near the pointer on hover and auto-dismissed after 10s.
pub struct HoverTooltipView {
    title: SharedString,
    body: SharedString,
    palette: ThemePalette,
    expired: bool,
}

impl HoverTooltipView {
    pub fn new(
        title: impl Into<SharedString>,
        body: impl Into<SharedString>,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOOLTIP_AUTO_DISMISS).await;
            let _ = this.update(cx, |view, cx| {
                view.expired = true;
                cx.notify();
            });
        })
        .detach();

        Self {
            title: title.into(),
            body: body.into(),
            palette,
            expired: false,
        }
    }
}

impl Render for HoverTooltipView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if self.expired {
            return div().w(px(0.0)).h(px(0.0));
        }

        let p = self.palette;

        div()
            .w(px(296.0))
            .bg(linear_gradient(
                180.0,
                linear_color_stop(Hsla::from(p.bg_tooltip_top), 0.0),
                linear_color_stop(Hsla::from(p.bg_tooltip_bottom), 1.0),
            ))
            .border_1()
            .border_color(p.border_strong)
            .rounded(RADIUS_CARD)
            .shadow(p.tooltip_shadows())
            .px(px(14.0))
            .py(px(10.0))
            .flex()
            .flex_col()
            .gap(px(5.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(p.live_accent)
                            .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .line_height(px(17.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(self.title.clone()),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .text_xs()
                    .line_height(px(17.0))
                    .text_color(p.text_secondary)
                    .child(self.body.clone()),
            )
    }
}

pub fn build_tooltip(
    title: &'static str,
    body: &'static str,
    palette: ThemePalette,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_window, cx| {
        cx.new(|cx| HoverTooltipView::new(title, body, palette, cx))
            .into()
    }
}

pub fn build_tooltip_owned(
    title: String,
    body: String,
    palette: ThemePalette,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_window, cx| {
        cx.new(|cx| HoverTooltipView::new(title.clone(), body.clone(), palette, cx))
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
