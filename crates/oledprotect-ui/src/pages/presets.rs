// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 5: Presets — Pure rule preset manager using the unified Inset Grouped list grammar.
// Ships with a single deletable "Default" preset; save/apply/delete in one click (Ctrl+Z undo).

use crate::components::glass_card::{glass_section_with_meta, page_header};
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

    let save_action = div()
        .id("presets-save-current-btn")
        .h(tokens::BTN_REGULAR_H)
        .px(px(13.0))
        .rounded(tokens::RADIUS_CONTROL)
        .bg(p.cta_primary_bg)
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.cta_primary_text)
        .whitespace_nowrap()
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
        .child("Save current")
        .into_any_element();

    let header = page_header("Presets", None, Some(save_action), palette);

    let presets = &shell.config.presets;
    let section_meta = format!(
        "{} preset{}",
        presets.len(),
        if presets.len() == 1 { "" } else { "s" }
    );

    let body: AnyElement = if presets.is_empty() {
        glass_section_with_meta(
            "Saved presets",
            Some(section_meta),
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
        let active_id = shell.config.active_preset_id.as_deref();
        let mut rows: Vec<AnyElement> = Vec::with_capacity(presets.len());

        for preset in presets {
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
            let rules_label = format!(
                "· {total_rules} rule{}",
                if total_rules == 1 { "" } else { "s" }
            );
            let del_tip = format!("Delete preset '{preset_name}' (Ctrl+Z to undo).");
            let apply_tip =
                format!("Apply '{preset_name}' rules to Apps & Rules (Ctrl+Z to undo).");

            let action_control: AnyElement = if is_active {
                div()
                    .id(SharedString::from(format!("preset-apply-{}", preset.id)))
                    .w(tokens::PRESET_ACTION_W)
                    .h(tokens::BTN_COMPACT_H)
                    .rounded(tokens::RADIUS_CHIP)
                    .bg(p.accent_soft)
                    .border_1()
                    .border_color(p.accent_border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(5.0))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.live_accent)
                    .tooltip(build_tooltip_owned(
                        format!("{preset_name} is active"),
                        "Your Apps & Rules currently match this preset.".to_string(),
                        p,
                    ))
                    .child(icons::icon(IconKind::Check, 11.0, p.live_accent))
                    .child("Active")
                    .into_any_element()
            } else {
                div()
                    .id(SharedString::from(format!("preset-apply-{}", preset.id)))
                    .w(tokens::PRESET_ACTION_W)
                    .h(tokens::BTN_COMPACT_H)
                    .rounded(tokens::RADIUS_CHIP)
                    .bg(p.bg_control)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_primary)
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
                    .tooltip(build_tooltip_owned(
                        format!("Apply {preset_name}"),
                        apply_tip,
                        p,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_preset_by_id(&preset_id_apply, cx);
                    }))
                    .child("Apply")
                    .into_any_element()
            };

            let row = div()
                .id(SharedString::from(format!("preset-card-{}", preset.id)))
                .w_full()
                .px(px(16.0))
                .py(px(13.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(14.0))
                .hover(move |s| s.bg(p.bg_row_hover))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.text_primary)
                                        .truncate()
                                        .child(preset_name.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_tertiary)
                                        .whitespace_nowrap()
                                        .flex_shrink_0()
                                        .child(rules_label),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_secondary)
                                .truncate()
                                .child(summary),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_shrink_0()
                        .child(action_control)
                        .child(
                            div()
                                .id(SharedString::from(format!("preset-del-{}", preset.id)))
                                .w(tokens::BTN_COMPACT_H)
                                .h(tokens::BTN_COMPACT_H)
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
                                .child(icons::icon(IconKind::Close, 12.0, p.text_tertiary)),
                        ),
                )
                .into_any_element();

            rows.push(row);
        }

        glass_section_with_meta("Saved presets", Some(section_meta), palette, rows)
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .child(header)
        .child(body)
        .into_any_element()
}
