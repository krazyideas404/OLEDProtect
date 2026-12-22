// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 3: Apps & Rules — 10-Category Master-Detail Split with Live Task Picker,
// native off-thread Browse .exe… dialog, clean conflict resolution, and manual fallback.

use crate::components::checkbox::render_checkbox;
use crate::components::glass_card::{glass_card, running_pill, status_pill};
use crate::components::tooltip::{build_tooltip, build_tooltip_owned, info_badge};
use crate::shell::{OLEDProtectShell, format_with_caret};
use crate::state::{ActiveInput, RuleCategory};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};
use oledprotect_core::config::clean_process_name;
use std::collections::HashSet;

struct RuleRowItem {
    value: String,
    running_title: Option<String>,
    has_audio: bool,
    is_running: bool,
}

fn cat_slug(cat: RuleCategory) -> &'static str {
    match cat {
        RuleCategory::NeverBlock => "never-block",
        RuleCategory::MusicApps => "music-apps",
        RuleCategory::RecordingApps => "recording-apps",
        RuleCategory::NeverMinimize => "never-minimize",
        RuleCategory::IgnoreMicApps => "ignore-mic",
        RuleCategory::ExemptForeground => "always-exempt",
        RuleCategory::Browsers => "browsers",
        RuleCategory::MusicBrowserTitles => "music-titles",
        RuleCategory::VideoPlayers => "video-players",
        RuleCategory::ScreenShareTitles => "screen-share",
    }
}

fn add_placeholder_for(cat: RuleCategory) -> &'static str {
    match cat {
        RuleCategory::NeverBlock => "Type .exe name (e.g. Discord)...",
        RuleCategory::MusicApps => "Type music app .exe (e.g. Spotify, Cider)...",
        RuleCategory::RecordingApps => "Type recording app .exe (e.g. obs64, Loom)...",
        RuleCategory::NeverMinimize => "Type .exe to keep visible during sweeps...",
        RuleCategory::IgnoreMicApps => "Type mic utility .exe (e.g. Krisp, WaveLink)...",
        RuleCategory::ExemptForeground => "Type .exe to always exempt when focused...",
        RuleCategory::Browsers => "Type browser .exe (e.g. chrome, zen)...",
        RuleCategory::MusicBrowserTitles => "Add music tab keyword (e.g. SoundCloud)...",
        RuleCategory::VideoPlayers => "Type video player .exe (e.g. vlc, mpv, Plex)...",
        RuleCategory::ScreenShareTitles => "Add screen-share window title keyword...",
    }
}

pub fn render_apps_rules_page(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let active_cat = shell.active_rule_cat;
    let is_proc_cat = active_cat.is_process_list();

    // ── Left Master Rail (10 Categories: APP RULES (6) + MEDIA & BROWSERS (4)) ──
    let mut master_rows: Vec<AnyElement> = Vec::new();

    let render_group_heading = |label: &'static str| -> AnyElement {
        div()
            .px(px(12.0))
            .pt(px(10.0))
            .pb(px(4.0))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.text_tertiary)
            .child(label)
            .into_any_element()
    };

    let render_cat_row = |cat: RuleCategory, cx: &mut Context<OLEDProtectShell>| -> AnyElement {
        let is_selected = cat == active_cat;
        let count = cat.list(&shell.config).len();
        let label = cat.label();
        let desc = cat.description();
        let row_id = SharedString::from(format!("master-cat-{}", cat_slug(cat)));

        div()
            .id(row_id)
            .mx(px(6.0))
            .my(px(1.5))
            .px(px(10.0))
            .h(px(34.0))
            .rounded(tokens::RADIUS_CONTROL)
            .border_1()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .cursor_pointer()
            .when(is_selected, |d| {
                d.bg(p.accent_soft).border_color(p.accent_border)
            })
            .when(!is_selected, |d| {
                d.border_color(p.transparent())
                    .hover(move |s| s.bg(p.bg_row_hover))
            })
            .tooltip(build_tooltip(label, desc, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(label.to_uppercase(), desc, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_rule_cat = cat;
                this.rule_filter.clear();
                this.input_selected_all = false;
                if !cat.is_process_list() {
                    this.task_picker_open = false;
                    if this.active_input == ActiveInput::TaskPickerFilter {
                        this.active_input = ActiveInput::None;
                    }
                }
                cx.notify();
            }))
            .child(
                div()
                    .text_xs()
                    .font_weight(if is_selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if is_selected {
                        p.text_primary
                    } else {
                        p.text_secondary
                    })
                    .truncate()
                    .child(label),
            )
            .child(
                div()
                    .px(px(7.0))
                    .py(px(1.0))
                    .rounded_full()
                    .bg(if is_selected {
                        p.accent_soft
                    } else {
                        p.bg_control
                    })
                    .border_1()
                    .border_color(if is_selected {
                        p.accent_border
                    } else {
                        p.border_subtle
                    })
                    .font_family(tokens::FONT_MONO)
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if is_selected {
                        p.accent
                    } else {
                        p.text_tertiary
                    })
                    .flex_shrink_0()
                    .child(count.to_string()),
            )
            .into_any_element()
    };

    master_rows.push(render_group_heading("APP RULES (6)"));
    for cat in RuleCategory::APP_GROUP {
        master_rows.push(render_cat_row(cat, cx));
    }
    master_rows.push(
        div()
            .mx(px(12.0))
            .my(px(4.0))
            .h(px(1.0))
            .bg(p.border_subtle)
            .into_any_element(),
    );
    master_rows.push(render_group_heading("MEDIA & BROWSERS (4)"));
    for cat in RuleCategory::MEDIA_GROUP {
        master_rows.push(render_cat_row(cat, cx));
    }
    master_rows.push(div().h(px(6.0)).into_any_element());

    let master_pane = div()
        .w(tokens::RULE_MASTER_W)
        .flex_shrink_0()
        .child(glass_card(palette, master_rows));

    // ── Right Detail Panel ──────────────────────────────────────────────────
    let selected_list = active_cat.list(&shell.config);
    let selected_set: HashSet<String> = selected_list
        .iter()
        .map(|s| {
            if is_proc_cat {
                clean_process_name(s).to_lowercase()
            } else {
                s.trim().to_lowercase()
            }
        })
        .collect();

    let cat_label = active_cat.label();
    let cat_desc = active_cat.description();
    let active_count = selected_list.len();

    // 1. Contextual category header card
    let callout = glass_card(
        palette,
        vec![
            div()
                .id("apps-detail-callout")
                .px(px(14.0))
                .py(px(12.0))
                .flex()
                .flex_col()
                .gap(px(5.0))
                .tooltip(build_tooltip(cat_label, cat_desc, p))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(cat_label.to_uppercase(), cat_desc, cx);
                    }
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(7.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child(cat_label),
                                )
                                .child(info_badge(p)),
                        )
                        .child(
                            div()
                                .px(px(9.0))
                                .py(px(2.0))
                                .rounded_full()
                                .bg(p.accent_soft)
                                .border_1()
                                .border_color(p.accent_border)
                                .font_family(tokens::FONT_MONO)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child(if active_count == 1 {
                                    "1 rule".to_string()
                                } else {
                                    format!("{active_count} rules")
                                }),
                        ),
                )
                .child(div().text_xs().text_color(p.text_secondary).child(cat_desc))
                .into_any_element(),
        ],
    );

    let mut detail_pane = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(callout);

    // 2. Process categories: Prominent Task Picker + Browse .exe… + Refresh action bar
    if is_proc_cat {
        let picker_open = shell.task_picker_open;
        let running_count = shell.telemetry.running_tasks.len();

        let pick_tip_title = "Pick running app";
        let pick_tip_body = "Browse currently running visible windows and audio apps and assign any app cleanly in one click. Conflicting rules move automatically with Ctrl+Z undo.";
        let browse_tip_title = "Browse .exe…";
        let browse_tip_body = "Open a native Windows file picker off-thread to select any .exe on disk and add it cleanly to this rule category.";
        let refresh_tip_title = "Refresh running apps";
        let refresh_tip_body = "Re-scan open windows and active audio sessions off-thread.";

        let action_bar = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .id("apps-btn-pick-running")
                    .h(px(34.0))
                    .px(px(13.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .border_1()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .flex_shrink_0()
                    .when(picker_open, |d| {
                        d.bg(p.accent)
                            .border_color(p.accent)
                            .text_color(p.text_on_accent)
                            .shadow(p.accent_glow_shadow())
                            .hover(move |s| s.bg(p.accent_hover))
                    })
                    .when(!picker_open, |d| {
                        d.bg(p.accent_soft)
                            .border_color(p.accent_border)
                            .text_color(p.accent)
                            .hover(move |s| s.bg(p.accent).text_color(p.text_on_accent))
                    })
                    .tooltip(build_tooltip(pick_tip_title, pick_tip_body, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(pick_tip_title.to_uppercase(), pick_tip_body, cx);
                        }
                    }))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.task_picker_open = !this.task_picker_open;
                        if this.task_picker_open {
                            this.active_input = ActiveInput::TaskPickerFilter;
                            this.input_cursor = this.task_picker_filter.len();
                            this.input_selected_all = false;
                            this.focus_handle.focus(window, cx);
                            this.refresh_telemetry_now(cx);
                        } else if this.active_input == ActiveInput::TaskPickerFilter {
                            this.active_input = ActiveInput::None;
                            this.input_cursor = 0;
                            this.input_selected_all = false;
                        }
                        cx.notify();
                    }))
                    .child(if picker_open {
                        format!("▾ Pick running app ({running_count})")
                    } else {
                        format!("▸ Pick running app ({running_count})")
                    }),
            )
            .child(
                div()
                    .id("apps-btn-browse-exe")
                    .h(px(34.0))
                    .px(px(12.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .bg(p.bg_control)
                    .border_1()
                    .border_color(p.border_strong)
                    .flex()
                    .items_center()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_primary)
                    .cursor_pointer()
                    .flex_shrink_0()
                    .hover(move |s| s.bg(p.bg_control_hover).border_color(p.accent_border))
                    .tooltip(build_tooltip(browse_tip_title, browse_tip_body, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(browse_tip_title.to_uppercase(), browse_tip_body, cx);
                        }
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.browse_exe_for_active_category(cx);
                    }))
                    .child("Browse .exe…"),
            )
            .child(
                div()
                    .id("apps-btn-refresh")
                    .h(px(34.0))
                    .px(px(11.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .bg(p.bg_control)
                    .border_1()
                    .border_color(p.border_hairline)
                    .flex()
                    .items_center()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_secondary)
                    .cursor_pointer()
                    .flex_shrink_0()
                    .hover(move |s| {
                        s.bg(p.bg_control_hover)
                            .border_color(p.border_strong)
                            .text_color(p.text_primary)
                    })
                    .tooltip(build_tooltip(refresh_tip_title, refresh_tip_body, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(refresh_tip_title.to_uppercase(), refresh_tip_body, cx);
                        }
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_telemetry_now(cx);
                    }))
                    .child("↻ Refresh"),
            );

        detail_pane = detail_pane.child(action_bar);

        // Live Task Picker drawer card
        if picker_open {
            detail_pane = detail_pane.child(render_task_picker_card(
                shell,
                active_cat,
                &selected_set,
                palette,
                cx,
            ));
        }
    }

    // 3. Filter bar + Selected chip + compact fallback Add bar
    let filter_focused = shell.active_input == ActiveInput::RuleFilter;
    let add_focused = shell.active_input == ActiveInput::RuleAdd;

    let filter_tip_title = "Filter list";
    let filter_tip_body =
        "Filter rules in this category. Supports cursor navigation and Ctrl+C/V/X/A/Backspace.";
    let selected_tip_title = "Selected only";
    let selected_tip_body =
        "Show only saved rules in this category, hiding unchecked running apps.";
    let add_input_title = if is_proc_cat {
        "Manual .exe fallback"
    } else {
        "Add title keyword"
    };
    let add_input_body = if is_proc_cat {
        "Type any process name (with or without .exe) and press Enter or click + Add. Conflicting categories move cleanly with Ctrl+Z undo."
    } else {
        "Type a window or browser tab title phrase and press Enter or click + Add. Saves automatically with Ctrl+Z undo."
    };

    let filter_and_add = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .id("apps-rule-filter-input")
                .flex_1()
                .min_w(px(120.0))
                .h(px(34.0))
                .px(px(11.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.bg_control)
                .border_1()
                .border_color(if filter_focused {
                    p.border_focus
                } else {
                    p.border_hairline
                })
                .flex()
                .items_center()
                .gap(px(7.0))
                .cursor_text()
                .tooltip(build_tooltip(filter_tip_title, filter_tip_body, p))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(filter_tip_title.to_uppercase(), filter_tip_body, cx);
                    }
                }))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.active_input = ActiveInput::RuleFilter;
                    this.input_cursor = this.rule_filter.len();
                    this.input_selected_all = false;
                    this.focus_handle.focus(window, cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .text_xs()
                        .text_color(if filter_focused {
                            p.accent
                        } else {
                            p.text_tertiary
                        })
                        .child("⌕"),
                )
                .child(if shell.rule_filter.is_empty() && !filter_focused {
                    div()
                        .text_xs()
                        .text_color(p.text_tertiary)
                        .truncate()
                        .child("Filter saved rules...")
                } else {
                    let selected =
                        filter_focused && shell.input_selected_all && !shell.rule_filter.is_empty();
                    div()
                        .text_xs()
                        .text_color(p.text_primary)
                        .when(selected, |d| {
                            d.px(px(4.0)).rounded(px(4.0)).bg(p.accent_soft)
                        })
                        .truncate()
                        .child(if filter_focused {
                            format_with_caret(&shell.rule_filter, shell.input_cursor)
                        } else {
                            shell.rule_filter.clone()
                        })
                }),
        )
        .when(is_proc_cat, |d| {
            d.child(
                div()
                    .id("apps-chip-selected")
                    .h(px(34.0))
                    .px(px(11.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .border_1()
                    .flex()
                    .items_center()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .flex_shrink_0()
                    .when(shell.selected_only, |inner| {
                        inner
                            .bg(p.accent_soft)
                            .border_color(p.accent_border)
                            .text_color(p.accent)
                    })
                    .when(!shell.selected_only, |inner| {
                        inner
                            .bg(p.bg_control)
                            .border_color(p.border_hairline)
                            .text_color(p.text_secondary)
                            .hover(move |s| s.bg(p.bg_control_hover).text_color(p.text_primary))
                    })
                    .tooltip(build_tooltip(selected_tip_title, selected_tip_body, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(
                                selected_tip_title.to_uppercase(),
                                selected_tip_body,
                                cx,
                            );
                        }
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selected_only = !this.selected_only;
                        cx.notify();
                    }))
                    .child("Selected"),
            )
        });

    let add_bar = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .id("apps-rule-add-input")
                .flex_1()
                .min_w(px(140.0))
                .h(px(34.0))
                .px(px(11.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.bg_control)
                .border_1()
                .border_color(if add_focused {
                    p.border_focus
                } else {
                    p.border_hairline
                })
                .flex()
                .items_center()
                .cursor_text()
                .tooltip(build_tooltip(add_input_title, add_input_body, p))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(add_input_title.to_uppercase(), add_input_body, cx);
                    }
                }))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.active_input = ActiveInput::RuleAdd;
                    this.input_cursor = this.rule_add_input.len();
                    this.input_selected_all = false;
                    this.focus_handle.focus(window, cx);
                    cx.notify();
                }))
                .child(if shell.rule_add_input.is_empty() && !add_focused {
                    div()
                        .text_xs()
                        .text_color(p.text_tertiary)
                        .truncate()
                        .child(add_placeholder_for(active_cat))
                } else {
                    let selected =
                        add_focused && shell.input_selected_all && !shell.rule_add_input.is_empty();
                    div()
                        .text_xs()
                        .text_color(p.text_primary)
                        .when(selected, |d| {
                            d.px(px(4.0)).rounded(px(4.0)).bg(p.accent_soft)
                        })
                        .truncate()
                        .child(if add_focused {
                            format_with_caret(&shell.rule_add_input, shell.input_cursor)
                        } else {
                            shell.rule_add_input.clone()
                        })
                }),
        )
        .child(
            div()
                .id("apps-rule-add-btn")
                .h(px(34.0))
                .px(px(14.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.accent)
                .border_1()
                .border_color(p.accent)
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_on_accent)
                .cursor_pointer()
                .flex_shrink_0()
                .hover(move |s| s.bg(p.accent_hover))
                .tooltip(build_tooltip(
                    "Add rule",
                    "Adds the typed process name or keyword to this category and saves automatically.",
                    p,
                ))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(
                            "ADD RULE",
                            "Adds the typed process name or keyword to this category and saves automatically.",
                            cx,
                        );
                    }
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.commit_custom_rule_entry(cx);
                }))
                .child("+ Add"),
        );

    // 4. Checklist rows
    let mut rows_data: Vec<RuleRowItem> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for entry in selected_list {
        let key = if is_proc_cat {
            clean_process_name(entry).to_lowercase()
        } else {
            entry.trim().to_lowercase()
        };
        if seen.insert(key) {
            let task = if is_proc_cat {
                shell.telemetry.running_tasks.iter().find(|t| {
                    clean_process_name(&t.process_name)
                        .eq_ignore_ascii_case(&clean_process_name(entry))
                })
            } else {
                None
            };
            rows_data.push(RuleRowItem {
                value: entry.clone(),
                running_title: task
                    .map(|t| t.display_title.clone())
                    .filter(|s| !s.is_empty()),
                has_audio: task.map(|t| t.is_playing_audio).unwrap_or(false),
                is_running: task.is_some(),
            });
        }
    }

    if is_proc_cat && !shell.selected_only {
        for task in &shell.telemetry.running_tasks {
            let cleaned = clean_process_name(&task.process_name);
            let key = cleaned.to_lowercase();
            if !key.is_empty() && seen.insert(key) {
                rows_data.push(RuleRowItem {
                    value: cleaned,
                    running_title: (!task.display_title.is_empty())
                        .then(|| task.display_title.clone()),
                    has_audio: task.is_playing_audio,
                    is_running: true,
                });
            }
        }
    }

    let filter_q = shell.rule_filter.trim().to_lowercase();
    let filtered: Vec<RuleRowItem> = rows_data
        .into_iter()
        .filter(|item| {
            let key = if is_proc_cat {
                clean_process_name(&item.value).to_lowercase()
            } else {
                item.value.trim().to_lowercase()
            };
            if shell.selected_only && !selected_set.contains(&key) {
                return false;
            }
            if filter_q.is_empty() {
                return true;
            }
            item.value.to_lowercase().contains(&filter_q)
                || item
                    .running_title
                    .as_deref()
                    .map(|t| t.to_lowercase().contains(&filter_q))
                    .unwrap_or(false)
        })
        .collect();

    let mut checklist_children: Vec<AnyElement> = Vec::new();
    if filtered.is_empty() {
        checklist_children.push(
            div()
                .px(px(16.0))
                .py(px(22.0))
                .text_xs()
                .text_color(p.text_tertiary)
                .child(if is_proc_cat {
                    "No rules match your filter. Use Pick running app, Browse .exe…, or type an app name above."
                } else {
                    "No keywords match your filter. Clear the filter or type a phrase above."
                })
                .into_any_element(),
        );
    } else {
        let total = filtered.len();
        for (idx, item) in filtered.into_iter().enumerate() {
            let key = if is_proc_cat {
                clean_process_name(&item.value).to_lowercase()
            } else {
                item.value.trim().to_lowercase()
            };
            let checked = selected_set.contains(&key);
            let val_click = item.value.clone();
            let row_id = SharedString::from(format!(
                "rule-item-{}-{idx}-{}",
                cat_slug(active_cat),
                item.value
            ));
            let row_tip_title = format!("{} · {}", item.value, cat_label);
            let row_tip_body = if checked {
                format!(
                    "Saved in {cat_label}. Click to remove '{}' (reversible with Ctrl+Z). {}",
                    item.value, cat_desc
                )
            } else {
                format!(
                    "Running now. Click to assign '{}' to {cat_label} cleanly (resolves conflicting categories automatically). {}",
                    item.value, cat_desc
                )
            };
            let hover_title = row_tip_title.to_uppercase();
            let hover_body = row_tip_body.clone();

            checklist_children.push(
                div()
                    .id(row_id)
                    .mx(px(6.0))
                    .my(px(1.5))
                    .px(px(10.0))
                    .h(px(38.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_row_hover))
                    .tooltip(build_tooltip_owned(row_tip_title, row_tip_body, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(hover_title.clone(), hover_body.clone(), cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_proc_cat && !checked {
                            this.assign_exe_to_active_category(&val_click, cx);
                        } else {
                            this.toggle_rule_item(val_click.clone(), cx);
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .min_w_0()
                            .flex_1()
                            .child(render_checkbox(checked, false, palette))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(if checked {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if checked {
                                        p.text_primary
                                    } else {
                                        p.text_secondary
                                    })
                                    .truncate()
                                    .child(item.value),
                            ),
                    )
                    .when(item.is_running, |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .flex_shrink_0()
                                .when_some(item.running_title, |inner, title| {
                                    inner.child(
                                        div()
                                            .max_w(px(150.0))
                                            .text_xs()
                                            .text_color(p.text_tertiary)
                                            .truncate()
                                            .child(title),
                                    )
                                })
                                .when(item.has_audio, |inner| {
                                    inner.child(status_pill(
                                        "Audio",
                                        p.info,
                                        p.info_soft,
                                        p.info_border,
                                    ))
                                })
                                .child(running_pill(palette)),
                        )
                    })
                    .into_any_element(),
            );

            if idx + 1 < total {
                checklist_children.push(
                    div()
                        .mx(px(14.0))
                        .h(px(1.0))
                        .bg(p.border_subtle)
                        .into_any_element(),
                );
            }
        }
    }

    let checklist_card = glass_card(palette, checklist_children);

    detail_pane = detail_pane
        .child(filter_and_add)
        .child(add_bar)
        .child(checklist_card);

    div()
        .w_full()
        .flex()
        .items_start()
        .gap(px(14.0))
        .child(master_pane)
        .child(detail_pane)
        .into_any_element()
}

fn render_task_picker_card(
    shell: &OLEDProtectShell,
    active_cat: RuleCategory,
    selected_set: &HashSet<String>,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let picker_focused = shell.active_input == ActiveInput::TaskPickerFilter;
    let query = shell.task_picker_filter.trim().to_lowercase();
    let cat_label = active_cat.label();
    let conflicts = active_cat.conflicting_categories();

    let filtered_tasks: Vec<_> = shell
        .telemetry
        .running_tasks
        .iter()
        .filter(|task| {
            if query.is_empty() {
                return true;
            }
            task.process_name.to_lowercase().contains(&query)
                || task.display_title.to_lowercase().contains(&query)
        })
        .collect();

    let search_tip_title = "Search running apps";
    let search_tip_body = "Type an app name, window title, or .exe name to filter live running apps. Click Assign or Move here to update rules cleanly.";

    let mut children: Vec<AnyElement> = vec![
        div()
            .px(px(14.0))
            .py(px(10.0))
            .bg(p.bg_card_recessed)
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .flex_shrink_0()
                            .child("TASK PICKER"),
                    )
                    .child(
                        div()
                            .id("task-picker-search-input")
                            .flex_1()
                            .min_w(px(120.0))
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(tokens::RADIUS_CONTROL)
                            .bg(p.bg_control)
                            .border_1()
                            .border_color(if picker_focused {
                                p.border_focus
                            } else {
                                p.border_hairline
                            })
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_text()
                            .tooltip(build_tooltip(search_tip_title, search_tip_body, p))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                if *hovered {
                                    this.set_hover(
                                        search_tip_title.to_uppercase(),
                                        search_tip_body,
                                        cx,
                                    );
                                }
                            }))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.active_input = ActiveInput::TaskPickerFilter;
                                this.input_cursor = this.task_picker_filter.len();
                                this.input_selected_all = false;
                                this.focus_handle.focus(window, cx);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(if picker_focused {
                                        p.accent
                                    } else {
                                        p.text_tertiary
                                    })
                                    .child("⌕"),
                            )
                            .child(if shell.task_picker_filter.is_empty() && !picker_focused {
                                div()
                                    .text_xs()
                                    .text_color(p.text_tertiary)
                                    .truncate()
                                    .child("Search running windows or audio apps...")
                            } else {
                                let selected = picker_focused
                                    && shell.input_selected_all
                                    && !shell.task_picker_filter.is_empty();
                                div()
                                    .text_xs()
                                    .text_color(p.text_primary)
                                    .when(selected, |d| {
                                        d.px(px(4.0)).rounded(px(4.0)).bg(p.accent_soft)
                                    })
                                    .truncate()
                                    .child(if picker_focused {
                                        format_with_caret(
                                            &shell.task_picker_filter,
                                            shell.input_cursor,
                                        )
                                    } else {
                                        shell.task_picker_filter.clone()
                                    })
                            }),
                    ),
            )
            .child(
                div()
                    .id("task-picker-close")
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded(tokens::RADIUS_CHIP)
                    .bg(p.bg_control)
                    .border_1()
                    .border_color(p.border_hairline)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .cursor_pointer()
                    .flex_shrink_0()
                    .hover(move |s| s.bg(p.bg_control_hover).text_color(p.text_primary))
                    .tooltip(build_tooltip(
                        "Close Task Picker",
                        "Hide the live running app picker.",
                        p,
                    ))
                    .on_hover(cx.listener(|this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(
                                "CLOSE TASK PICKER",
                                "Hide the live running app picker.",
                                cx,
                            );
                        }
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.task_picker_open = false;
                        if this.active_input == ActiveInput::TaskPickerFilter {
                            this.active_input = ActiveInput::None;
                        }
                        cx.notify();
                    }))
                    .child("×"),
            )
            .into_any_element(),
    ];

    if filtered_tasks.is_empty() {
        children.push(
            div()
                .px(px(14.0))
                .py(px(16.0))
                .text_xs()
                .text_color(p.text_tertiary)
                .child("No matching running apps found. Click Refresh or use Browse .exe… to pick any app from disk.")
                .into_any_element(),
        );
    } else {
        let max_shown = filtered_tasks.len().min(12);
        for (idx, task) in filtered_tasks.iter().take(max_shown).enumerate() {
            let cleaned = clean_process_name(&task.process_name);
            let normalized_exe = format!("{cleaned}.exe");
            let in_active = selected_set.contains(&cleaned.to_lowercase());
            let current_cats = RuleCategory::categories_containing(&shell.config, &cleaned);
            let other_cat = current_cats.iter().copied().find(|&c| c != active_cat);
            let will_move = current_cats.iter().any(|c| conflicts.contains(c));

            let title_display = if task.display_title.trim().is_empty() {
                cleaned.clone()
            } else {
                task.display_title.clone()
            };

            let exe_click = cleaned.clone();
            let row_tip_title = format!("{title_display} ({normalized_exe})");
            let row_tip_body = if in_active {
                format!("{normalized_exe} is already assigned to {cat_label}.")
            } else if will_move {
                let from_label = other_cat
                    .map(RuleCategory::label)
                    .unwrap_or("another category");
                format!(
                    "Click to move {normalized_exe} from {from_label} to {cat_label} cleanly (Ctrl+Z undo supported)."
                )
            } else {
                format!(
                    "Click to assign {normalized_exe} to {cat_label} automatically (Ctrl+Z undo supported)."
                )
            };
            let hover_t = row_tip_title.to_uppercase();
            let hover_b = row_tip_body.clone();

            let btn_label = if in_active {
                "✓ In list"
            } else if will_move {
                "Move here"
            } else {
                "+ Assign"
            };

            children.push(
                div()
                    .id(SharedString::from(format!("tp-row-{idx}-{cleaned}")))
                    .mx(px(6.0))
                    .my(px(1.5))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .hover(move |s| s.bg(p.bg_row_hover))
                    .tooltip(build_tooltip_owned(row_tip_title, row_tip_body, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(hover_t.clone(), hover_b.clone(), cx);
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(7.0))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .truncate()
                                            .child(title_display),
                                    )
                                    .child(
                                        div()
                                            .font_family(tokens::FONT_MONO)
                                            .text_xs()
                                            .text_color(p.text_tertiary)
                                            .flex_shrink_0()
                                            .child(normalized_exe),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .when(task.is_playing_audio, |d| {
                                        d.child(status_pill(
                                            "Audio",
                                            p.info,
                                            p.info_soft,
                                            p.info_border,
                                        ))
                                    })
                                    .when(task.is_visible, |d| {
                                        d.child(status_pill(
                                            "Visible",
                                            p.success,
                                            p.success_soft,
                                            p.success_border,
                                        ))
                                    })
                                    .when_some(other_cat, |d, oc| {
                                        d.child(status_pill(
                                            format!("In: {}", oc.label()),
                                            p.warning,
                                            p.warning_soft,
                                            p.warning_border,
                                        ))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("tp-assign-{idx}-{cleaned}")))
                            .h(px(26.0))
                            .px(px(10.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .border_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .flex_shrink_0()
                            .when(in_active, |d| {
                                d.bg(p.accent_soft)
                                    .border_color(p.accent_border)
                                    .text_color(p.accent)
                            })
                            .when(!in_active && will_move, |d| {
                                d.bg(p.warning_soft)
                                    .border_color(p.warning_border)
                                    .text_color(p.warning)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.warning).text_color(p.text_on_accent))
                            })
                            .when(!in_active && !will_move, |d| {
                                d.bg(p.bg_control)
                                    .border_color(p.border_strong)
                                    .text_color(p.text_primary)
                                    .cursor_pointer()
                                    .hover(move |s| {
                                        s.bg(p.accent)
                                            .border_color(p.accent)
                                            .text_color(p.text_on_accent)
                                    })
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !in_active {
                                    this.assign_exe_to_active_category(&exe_click, cx);
                                }
                            }))
                            .child(btn_label),
                    )
                    .into_any_element(),
            );

            if idx + 1 < max_shown {
                children.push(
                    div()
                        .mx(px(12.0))
                        .h(px(1.0))
                        .bg(p.border_subtle)
                        .into_any_element(),
                );
            }
        }
        if filtered_tasks.len() > max_shown {
            children.push(
                div()
                    .px(px(14.0))
                    .py(px(6.0))
                    .text_xs()
                    .text_color(p.text_tertiary)
                    .child(format!(
                        "Showing {max_shown} of {} running apps — type to narrow results.",
                        filtered_tasks.len()
                    ))
                    .into_any_element(),
            );
        }
    }

    glass_card(palette, children)
}
