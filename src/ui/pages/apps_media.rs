// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 3: Unified Apps & Media — 10-Category Master-Detail Split (6 App Rules + 4 Media & Browsers)
// with live running-process discovery, instant filter chips, custom entry add, and 100% dual hover.

use crate::ui::components::glass_card::{glass_card, running_pill};
use crate::ui::components::toggle::render_checkbox;
use crate::ui::components::tooltip::{build_tooltip, build_tooltip_owned, info_badge};
use crate::ui::shell::StillGuardShell;
use crate::ui::state::{ActiveInput, RuleCategory};
use crate::ui::theme::ThemePalette;
use crate::ui::tokens;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};
use std::collections::HashSet;

struct PickerRow {
    value: String,
    running_title: Option<String>,
    is_running: bool,
}

fn add_placeholder_for(cat: RuleCategory) -> &'static str {
    match cat {
        RuleCategory::NeverBlock => "Add app that never blocks (e.g. Discord)...",
        RuleCategory::MusicApps => "Add music player process (e.g. Spotify, foobar2000)...",
        RuleCategory::Recording => "Add capture studio process (e.g. obs64, Loom)...",
        RuleCategory::NeverMinimize => "Add app to keep visible during sweeps...",
        RuleCategory::MicUtilities => "Add mic utility process (e.g. Krisp, WaveLink)...",
        RuleCategory::FocusedExempt => "Add foreground-exempt app process...",
        RuleCategory::MusicTabs => "Add music browser title keyword (e.g. SoundCloud)...",
        RuleCategory::Browsers => "Add browser process name (e.g. chrome, zen)...",
        RuleCategory::VideoPlayers => "Add video player process (e.g. vlc, mpv, Plex)...",
        RuleCategory::ScreenShare => "Add screen-share window title phrase...",
    }
}

pub fn render_apps_media_page(
    shell: &StillGuardShell,
    palette: &ThemePalette,
    cx: &mut Context<StillGuardShell>,
) -> AnyElement {
    let p = *palette;
    let active_cat = shell.active_rule_cat;
    let is_proc_cat = active_cat.is_process_list();

    // ── Left Master List (10 Categories: APP RULES (6) + MEDIA & BROWSERS (4)) ──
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

    let render_cat_row = |cat: RuleCategory, cx: &mut Context<StillGuardShell>| -> AnyElement {
        let is_selected = cat == active_cat;
        let count = cat.list(&shell.config).len();
        let label = cat.label();
        let explanation = cat.explanation();
        let row_id = SharedString::from(format!("master-cat-{}", cat.id()));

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
            .tooltip(build_tooltip(label, explanation, p))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if *hovered {
                    this.set_hover(label.to_uppercase(), explanation, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_rule_cat = cat;
                this.rule_filter.clear();
                this.input_selected_all = false;
                if !cat.is_process_list() {
                    this.running_only = false;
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
        .w(tokens::MASTER_LIST_W)
        .flex_shrink_0()
        .child(glass_card(palette, master_rows));

    // ── Right Detail Pane ───────────────────────────────────────────────────
    let selected_list = active_cat.list(&shell.config);
    let selected_set: HashSet<String> = selected_list.iter().map(|s| s.to_lowercase()).collect();

    let mut rows_data: Vec<PickerRow> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for entry in selected_list {
        let low = entry.to_lowercase();
        if seen.insert(low) {
            let run_title = if is_proc_cat {
                shell
                    .telemetry
                    .running_apps
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(entry))
                    .map(|(_, v)| v.clone())
            } else {
                None
            };
            rows_data.push(PickerRow {
                value: entry.clone(),
                is_running: run_title.is_some(),
                running_title: run_title,
            });
        }
    }

    if is_proc_cat && !shell.selected_only {
        for (proc_name, win_title) in &shell.telemetry.running_apps {
            let low = proc_name.to_lowercase();
            if seen.insert(low) {
                rows_data.push(PickerRow {
                    value: proc_name.clone(),
                    is_running: true,
                    running_title: Some(win_title.clone()),
                });
            }
        }
    }

    let filter_q = shell.rule_filter.trim().to_lowercase();
    let filtered: Vec<PickerRow> = rows_data
        .into_iter()
        .filter(|item| {
            if shell.selected_only && !selected_set.contains(&item.value.to_lowercase()) {
                return false;
            }
            if is_proc_cat && shell.running_only && !item.is_running {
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

    let cat_label = active_cat.label();
    let cat_explanation = active_cat.explanation();
    let active_count = selected_list.len();

    // Contextual explanation callout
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
                .tooltip(build_tooltip(cat_label, cat_explanation, p))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(cat_label.to_uppercase(), cat_explanation, cx);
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
                                    "1 active".to_string()
                                } else {
                                    format!("{active_count} active")
                                }),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(p.text_secondary)
                        .child(cat_explanation),
                )
                .into_any_element(),
        ],
    );

    // Filter + chips + Refresh toolbar
    let filter_focused = shell.active_input == ActiveInput::RuleFilter;
    let add_focused = shell.active_input == ActiveInput::RuleAdd;

    let filter_tip_title = "Filter Rule List";
    let filter_tip_body = "Type to filter apps, running window titles, or keywords in this category. Supports Ctrl+V paste, Ctrl+A select all, and Ctrl+Backspace.";
    let selected_tip_title = "Show Selected Rules Only";
    let selected_tip_body = "Hide unchecked running apps so you only see entries currently saved in this category.";
    let running_tip_title = "Show Running Apps Only";
    let running_tip_body = "Filter this list to applications currently open or producing audio on Windows right now.";
    let refresh_tip_title = "Refresh Running Apps";
    let refresh_tip_body = "Re-scan open Windows applications and active WASAPI audio sessions off-thread.";
    let add_input_title = "Add Custom Process or Keyword";
    let add_input_body = "Enter any app process name (with or without .exe) or window title phrase and press Enter or click + Add. Saves immediately with Ctrl+Z undo.";

    let toolbar = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .id("apps-rule-filter-input")
                .flex_1()
                .min_w(px(140.0))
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
                        .child(if is_proc_cat {
                            "Filter apps or running windows..."
                        } else {
                            "Filter keywords..."
                        })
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
                            crate::ui::shell::format_with_caret(
                                &shell.rule_filter,
                                shell.input_cursor,
                            )
                        } else {
                            shell.rule_filter.clone()
                        })
                }),
        )
        .child(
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
                .when(shell.selected_only, |d| {
                    d.bg(p.accent_soft)
                        .border_color(p.accent_border)
                        .text_color(p.accent)
                })
                .when(!shell.selected_only, |d| {
                    d.bg(p.bg_control)
                        .border_color(p.border_hairline)
                        .text_color(p.text_secondary)
                        .hover(move |s| {
                            s.bg(p.bg_control_hover).text_color(p.text_primary)
                        })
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
        .when(is_proc_cat, |d| {
            d.child(
                div()
                    .id("apps-chip-running")
                    .h(px(34.0))
                    .px(px(11.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .border_1()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .flex_shrink_0()
                    .when(shell.running_only, |inner| {
                        inner
                            .bg(p.success_soft)
                            .border_color(p.success_border)
                            .text_color(p.success)
                    })
                    .when(!shell.running_only, |inner| {
                        inner
                            .bg(p.bg_control)
                            .border_color(p.border_hairline)
                            .text_color(p.text_secondary)
                            .hover(move |s| {
                                s.bg(p.bg_control_hover).text_color(p.text_primary)
                            })
                    })
                    .tooltip(build_tooltip(running_tip_title, running_tip_body, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(
                                running_tip_title.to_uppercase(),
                                running_tip_body,
                                cx,
                            );
                        }
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.running_only = !this.running_only;
                        cx.notify();
                    }))
                    .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(p.success))
                    .child("Running"),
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
                    .text_color(p.text_primary)
                    .cursor_pointer()
                    .flex_shrink_0()
                    .hover(move |s| {
                        s.bg(p.bg_control_hover).border_color(p.border_strong)
                    })
                    .tooltip(build_tooltip(refresh_tip_title, refresh_tip_body, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(
                                refresh_tip_title.to_uppercase(),
                                refresh_tip_body,
                                cx,
                            );
                        }
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_telemetry_now(cx);
                    }))
                    .child("↻ Refresh"),
            )
        });

    // Custom + Add bar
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
                            crate::ui::shell::format_with_caret(
                                &shell.rule_add_input,
                                shell.input_cursor,
                            )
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
                    "Add & Enable Rule",
                    "Adds the typed process name or keyword to this category and saves immediately.",
                    p,
                ))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(
                            "ADD & ENABLE RULE",
                            "Adds the typed process name or keyword to this category and saves immediately.",
                            cx,
                        );
                    }
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.commit_custom_rule_entry(cx);
                }))
                .child("+ Add"),
        );

    // Checklist rows
    let mut checklist_children: Vec<AnyElement> = Vec::new();
    if filtered.is_empty() {
        checklist_children.push(
            div()
                .px(px(16.0))
                .py(px(22.0))
                .text_xs()
                .text_color(p.text_tertiary)
                .child("No matching entries in this view. Clear filters or use the + Add bar above to add a custom app or keyword.")
                .into_any_element(),
        );
    } else {
        let total = filtered.len();
        for (idx, item) in filtered.into_iter().enumerate() {
            let checked = selected_set.contains(&item.value.to_lowercase());
            let val_click = item.value.clone();
            let row_id = SharedString::from(format!(
                "rule-item-{}-{idx}-{}",
                active_cat.id(),
                item.value
            ));
            let row_tip_title = format!("{} · {}", item.value, cat_label);
            let row_tip_body = if checked {
                format!(
                    "Currently ENABLED in {cat_label}. Click to remove '{}' immediately (reversible with Ctrl+Z). {}",
                    item.value, cat_explanation
                )
            } else {
                format!(
                    "Detected running on your PC. Click to add '{}' to {cat_label} immediately (reversible with Ctrl+Z). {}",
                    item.value, cat_explanation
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
                        this.toggle_rule_item(val_click.clone(), cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .min_w_0()
                            .flex_1()
                            .child(render_checkbox(checked, palette))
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
                                .gap(px(8.0))
                                .flex_shrink_0()
                                .when_some(item.running_title, |inner, title| {
                                    inner.child(
                                        div()
                                            .max_w(px(170.0))
                                            .text_xs()
                                            .text_color(p.text_tertiary)
                                            .truncate()
                                            .child(title),
                                    )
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

    let detail_pane = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(callout)
        .child(toolbar)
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
