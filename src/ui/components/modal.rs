// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Full-window smoked-obsidian Glass Confirmation Modal for destructive actions.

use crate::ui::components::tooltip::build_tooltip;
use crate::ui::theme::ThemePalette;
use crate::ui::tokens::{RADIUS_CONTROL, RADIUS_PANE};
use gpui::{
    AnyElement, App, FontWeight, Hsla, Window, div, linear_color_stop, linear_gradient, prelude::*,
    px,
};

/// Renders a centered smoked-obsidian glass confirmation modal over an occluding scrim.
#[allow(clippy::too_many_arguments)]
pub fn render_confirm_modal(
    title: &'static str,
    body: &'static str,
    confirm_label: &'static str,
    palette: &ThemePalette,
    on_cancel: impl Fn(&mut Window, &mut App) + 'static,
    on_confirm: impl Fn(&mut Window, &mut App) + 'static,
    on_hover: impl Fn(&'static str, &'static str, &mut Window, &mut App) + Copy + 'static,
) -> AnyElement {
    let p = *palette;
    let cancel_title = "Cancel";
    let cancel_body = "Dismiss this confirmation dialog without making any changes.";

    div()
        .id("confirm-modal-scrim")
        .absolute()
        .inset_0()
        .bg(p.bg_modal_scrim)
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .child(
            div()
                .w(px(400.0))
                .rounded(RADIUS_PANE)
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(Hsla::from(p.bg_floating_dock_top), 0.0),
                    linear_color_stop(Hsla::from(p.bg_floating_dock_bottom), 1.0),
                ))
                .border_1()
                .border_color(p.border_strong)
                .shadow(p.dock_shadows())
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(div().h(px(2.0)).w_full().bg(p.danger))
                .child(
                    div()
                        .p(px(22.0))
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .w(px(32.0))
                                        .h(px(32.0))
                                        .rounded(RADIUS_CONTROL)
                                        .bg(p.warning_soft)
                                        .border_1()
                                        .border_color(p.warning_border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(p.warning)
                                        .flex_shrink_0()
                                        .child("!"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_base()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child(title),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(p.text_secondary)
                                .child(body),
                        )
                        .child(
                            div()
                                .pt(px(6.0))
                                .flex()
                                .items_center()
                                .justify_end()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .id("confirm-modal-cancel")
                                        .h(px(34.0))
                                        .px(px(16.0))
                                        .rounded(RADIUS_CONTROL)
                                        .bg(p.bg_control)
                                        .border_1()
                                        .border_color(p.border_strong)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(p.bg_control_hover))
                                        .tooltip(build_tooltip(cancel_title, cancel_body, p))
                                        .on_hover(move |hovered, window, cx| {
                                            if *hovered {
                                                on_hover(cancel_title, cancel_body, window, cx);
                                            }
                                        })
                                        .on_click(move |_, window, cx| on_cancel(window, cx))
                                        .child("Cancel"),
                                )
                                .child(
                                    div()
                                        .id("confirm-modal-confirm")
                                        .h(px(34.0))
                                        .px(px(16.0))
                                        .rounded(RADIUS_CONTROL)
                                        .bg(p.danger)
                                        .border_1()
                                        .border_color(p.danger_border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_white)
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(p.danger_hover))
                                        .tooltip(build_tooltip(confirm_label, body, p))
                                        .on_hover(move |hovered, window, cx| {
                                            if *hovered {
                                                on_hover(confirm_label, body, window, cx);
                                            }
                                        })
                                        .on_click(move |_, window, cx| on_confirm(window, cx))
                                        .child(confirm_label),
                                ),
                        ),
                ),
        )
        .into_any_element()
}
