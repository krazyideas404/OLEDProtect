// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 5: Presets — Pure rule preset manager. Ships with a single deletable "Default" preset,
// lets users save/apply/delete presets in one click (Ctrl+Z undo), with zero factory reset clutter.

use crate::components::glass_card::glass_card;
use crate::components::tooltip::{build_tooltip, build_tooltip_owned};
use crate::icons::{self, IconKind};
use crate::shell::OLEDProtectShell;
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};
use oledprotect_core::config::RulePreset;

fn summarize_preset(preset: &RulePreset) -> String {
    let mut parts = Vec::new();
    if !preset.never_block_processes.is_empty() {
        parts.push(format!(
            "{} Never block",
            preset.never_block_processes.len()
        ));
    }
    if !preset.ignore_audio_from_processes.is_empty() {
        parts.push(format!(
            "{} Ignore audio",
            preset.ignore_audio_from_processes.len()
        ));
    }
    if !preset.capture_recording_processes.is_empty() {
        parts.push(format!(
            "{} Awake (running)",
            preset.capture_recording_processes.len()
        ));
    }
    if !preset.exempt_foreground_processes.is_empty() {
        parts.push(format!(
            "{} Awake (focused)",
            preset.exempt_foreground_processes.len()
        ));
    }
    if !preset.never_minimize_processes.is_empty() {
        parts.push(format!(
            "{} Never minimize",
            preset.never_minimize_processes.len()
        ));
    }
    if parts.is_empty() {
        "No app rules".to_string()
    } else {
        parts.join(" · ")
    }
}

pub fn render_presets_page(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;

    let header = div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .font_family(tokens::FONT_DISPLAY)
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_primary)
                .child("Presets"),
        )
        .child(
            div()
                .id("presets-save-current-btn")
                .h(px(32.0))
                .px(px(13.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.cta_primary_bg)
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.cta_primary_text)
                .cursor_pointer()
                .hover(move |s| s.bg(p.cta_primary_hover))
                .tooltip(build_tooltip(
                    "Save current",
                    "Save your current Apps & Rules and category tags as a reusable preset.",
                    p,
                ))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_save_preset_modal(window, cx);
                }))
                .child(icons::icon(IconKind::Plus, 13.0, p.cta_primary_text))
                .child("Save current"),
        );

    let presets = &shell.config.presets;
    let body: AnyElement = if presets.is_empty() {
        glass_card(
            palette,
            vec![
                div()
                    .px(px(20.0))
                    .py(px(28.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child("No saved presets"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_tertiary)
                            .child("Click + Save current to snapshot your current Apps & Rules."),
                    )
                    .into_any_element(),
            ],
        )
    } else {
        // 2-column paired grid rows
        let mut grid_rows = div().w_full().flex().flex_col().gap(px(10.0));
        let active_id = shell.config.active_preset_id.as_deref();

        for chunk in presets.chunks(2) {
            let mut row = div().w_full().flex().items_stretch().gap(px(10.0));
            for preset in chunk {
                let is_active = active_id == Some(preset.id.as_str());
                let preset_id_apply = preset.id.clone();
                let preset_id_del = preset.id.clone();
                let preset_name = preset.name.clone();
                let summary = summarize_preset(preset);
                let total_rules = preset.never_block_processes.len()
                    + preset.ignore_audio_from_processes.len()
                    + preset.capture_recording_processes.len()
                    + preset.exempt_foreground_processes.len()
                    + preset.never_minimize_processes.len();
                let del_tip = format!("Delete preset '{preset_name}' (Ctrl+Z to undo).");
                let apply_tip =
                    format!("Apply '{preset_name}' rules to Apps & Rules (Ctrl+Z to undo).");

                let card = div()
                    .id(SharedString::from(format!("preset-card-{}", preset.id)))
                    .flex_1()
                    .min_w_0()
                    .p(px(16.0))
                    .rounded(tokens::RADIUS_CARD)
                    .bg(p.bg_surface)
                    .border_1()
                    .border_color(if is_active {
                        p.accent_border
                    } else {
                        p.border_whisper
                    })
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.0))
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.text_primary)
                                                    .truncate()
                                                    .child(preset_name.clone()),
                                            )
                                            .when(is_active, |d| {
                                                d.child(
                                                    div()
                                                        .px(px(7.0))
                                                        .py(px(1.0))
                                                        .rounded(tokens::RADIUS_CHIP)
                                                        .bg(p.accent_soft)
                                                        .border_1()
                                                        .border_color(p.accent_border)
                                                        .text_xs()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(p.live_accent)
                                                        .child("Active"),
                                                )
                                            }),
                                    )
                                    .child(
                                        div().text_xs().text_color(p.text_secondary).child(summary),
                                    ),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("preset-del-{}", preset.id)))
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded(tokens::RADIUS_CHIP)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_shrink_0()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.danger_soft))
                                    .tooltip(build_tooltip_owned(
                                        format!("Delete {preset_name}"),
                                        del_tip,
                                        p,
                                    ))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.delete_preset_by_id(&preset_id_del, cx);
                                    }))
                                    .child(icons::icon(IconKind::Close, 13.0, p.text_tertiary)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .font_family(tokens::FONT_MONO)
                                    .text_xs()
                                    .text_color(p.text_tertiary)
                                    .child(format!(
                                        "{total_rules} rule{}",
                                        if total_rules == 1 { "" } else { "s" }
                                    )),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("preset-apply-{}", preset.id)))
                                    .h(px(28.0))
                                    .px(px(12.0))
                                    .rounded(tokens::RADIUS_CHIP)
                                    .border_1()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .cursor_pointer()
                                    .when(is_active, |d| {
                                        d.bg(p.accent_soft)
                                            .border_color(p.accent_border)
                                            .text_color(p.live_accent)
                                    })
                                    .when(!is_active, |d| {
                                        d.bg(p.bg_control)
                                            .border_color(p.border_strong)
                                            .text_color(p.text_primary)
                                            .hover(move |s| s.bg(p.bg_control_hover))
                                    })
                                    .tooltip(build_tooltip_owned(
                                        format!("Apply {preset_name}"),
                                        apply_tip,
                                        p,
                                    ))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.apply_preset_by_id(&preset_id_apply, cx);
                                    }))
                                    .child(if is_active { "Applied" } else { "Apply" }),
                            ),
                    );
                row = row.child(card);
            }
            if chunk.len() == 1 {
                row = row.child(div().flex_1().min_w_0());
            }
            grid_rows = grid_rows.child(row);
        }

        grid_rows.into_any_element()
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(header)
        .child(body)
        .into_any_element()
}
