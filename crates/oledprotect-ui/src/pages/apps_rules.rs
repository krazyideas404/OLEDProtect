// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 3: Apps & Rules — Single-source-of-truth 2-column tile grid with My rules / All scope,
// 5 exact engine rules, zero-jump fixed-width (144px) rule dropdown, clean UI-font category tags,
// Save preset button, and an on-demand slide-over right Add App drawer (running apps + Browse .exe…).

use crate::components::glass_card::{glass_section_with_meta, page_header, uniform_pill_width};
use crate::components::tooltip::{build_tooltip, build_tooltip_owned};
use crate::icons::{self, IconKind};
use crate::shell::{OLEDProtectShell, format_with_caret};
use crate::state::{ActiveInput, AppRuleKind, AppScope};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{AnyElement, Context, FontWeight, Rgba, SharedString, div, prelude::*, px};
use oledprotect_core::config::clean_process_name;
use std::collections::{BTreeSet, HashSet};

pub fn rule_colors(rule: AppRuleKind, p: &ThemePalette) -> (Rgba, Rgba, Rgba) {
    match rule {
        AppRuleKind::IgnoreAudio => (
            p.rule_ignore_audio_fg,
            p.rule_ignore_audio_bg,
            p.rule_ignore_audio_border,
        ),
        AppRuleKind::NeverBlock => (
            p.rule_never_block_fg,
            p.rule_never_block_bg,
            p.rule_never_block_border,
        ),
        AppRuleKind::AwakeRunning => (
            p.rule_awake_running_fg,
            p.rule_awake_running_bg,
            p.rule_awake_running_border,
        ),
        AppRuleKind::AwakeFocused => (
            p.rule_awake_focused_fg,
            p.rule_awake_focused_bg,
            p.rule_awake_focused_border,
        ),
        AppRuleKind::NeverMinimize => (
            p.rule_never_min_fg,
            p.rule_never_min_bg,
            p.rule_never_min_border,
        ),
    }
}

struct AppTileData {
    name: String,
    rule: AppRuleKind,
    default_rule: Option<AppRuleKind>,
    is_running: bool,
    is_custom_or_primary: bool,
    tags: Vec<String>,
}

fn collect_app_tiles(shell: &OLEDProtectShell) -> Vec<AppTileData> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut items: Vec<AppTileData> = Vec::new();

    for rule in AppRuleKind::ALL {
        for raw in rule.list(&shell.config) {
            let clean = clean_process_name(raw);
            let key = clean.to_lowercase();
            if key.is_empty() || !seen.insert(key) {
                continue;
            }
            let default_rule = AppRuleKind::default_rule_for(&clean);
            let is_builtin = default_rule.is_some();
            let modified = default_rule.is_some_and(|def| def != rule);
            let tags = shell.tags_for_app(&clean);
            let is_custom_or_primary =
                !is_builtin || modified || AppRuleKind::is_curated_primary(&clean);
            let is_running = shell
                .telemetry
                .running_tasks
                .iter()
                .any(|t| clean_process_name(&t.process_name).eq_ignore_ascii_case(&clean));

            items.push(AppTileData {
                name: clean,
                rule,
                default_rule,
                is_running,
                is_custom_or_primary,
                tags,
            });
        }
    }

    items
}

pub fn render_apps_rules_page(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let all_items = collect_app_tiles(shell);
    let my_count = all_items.iter().filter(|i| i.is_custom_or_primary).count();
    let all_count = all_items.len();

    let mut known_tags: BTreeSet<String> = BTreeSet::new();
    for item in &all_items {
        for t in &item.tags {
            if !t.trim().is_empty() {
                known_tags.insert(t.clone());
            }
        }
    }

    // Unified header actions (30px input + 30px Secondary + 30px Primary)
    let search_focused = shell.active_input == ActiveInput::RuleFilter;
    let search_selected =
        search_focused && shell.input_selected_all && !shell.rule_filter.is_empty();
    let search_shown = if search_focused {
        format_with_caret(&shell.rule_filter, shell.input_cursor)
    } else {
        shell.rule_filter.clone()
    };

    let header_actions = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_wrap()
        .child(
            div()
                .id("apps-filter-input")
                .w(px(168.0))
                .h(tokens::BTN_REGULAR_H)
                .px(px(10.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.bg_card_recessed)
                .border_1()
                .border_color(if search_focused {
                    p.border_focus
                } else {
                    p.border_subtle
                })
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_text()
                .tooltip(build_tooltip(
                    "Filter apps",
                    "Filter listed apps by name or category tag.",
                    p,
                ))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.focus_input(ActiveInput::RuleFilter, window, cx);
                }))
                .child(icons::icon(
                    IconKind::Search,
                    13.0,
                    if search_focused {
                        p.live_accent
                    } else {
                        p.text_tertiary
                    },
                ))
                .child(if shell.rule_filter.is_empty() && !search_focused {
                    div()
                        .text_xs()
                        .text_color(p.text_tertiary)
                        .truncate()
                        .child("Filter apps…")
                } else {
                    div()
                        .text_xs()
                        .text_color(p.text_primary)
                        .when(search_selected, |d| {
                            d.px(px(3.0)).rounded(px(3.0)).bg(p.accent_soft)
                        })
                        .truncate()
                        .child(search_shown)
                }),
        )
        .child(
            div()
                .id("apps-save-preset-btn")
                .h(tokens::BTN_REGULAR_H)
                .px(px(12.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.bg_control)
                .border_1()
                .border_color(p.border_subtle)
                .flex()
                .items_center()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_primary)
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
                .tooltip(build_tooltip(
                    "Save preset",
                    "Save your current Apps & Rules and category tags as a named preset in the Presets tab.",
                    p,
                ))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_save_preset_modal(window, cx);
                }))
                .child("Save preset"),
        )
        .child(
            div()
                .id("apps-btn-add-app")
                .h(tokens::BTN_REGULAR_H)
                .px(px(13.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(if shell.add_app_picker_open {
                    p.bg_control_hover
                } else {
                    p.cta_primary_bg
                })
                .border_1()
                .border_color(if shell.add_app_picker_open {
                    p.border_strong
                } else {
                    p.cta_primary_bg
                })
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if shell.add_app_picker_open {
                    p.text_primary
                } else {
                    p.cta_primary_text
                })
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(move |s| s.bg(p.cta_primary_hover).text_color(p.cta_primary_text))
                .tooltip(build_tooltip(
                    "Add app",
                    "Pick from currently running apps, browse for an .exe, or type a process name.",
                    p,
                ))
                .on_click(cx.listener(|this, _, window, cx| {
                    if this.add_app_picker_open {
                        this.close_add_app_picker(cx);
                    } else {
                        this.open_add_app_picker(window, cx);
                    }
                }))
                .child(icons::icon(
                    if shell.add_app_picker_open {
                        IconKind::Check
                    } else {
                        IconKind::Plus
                    },
                    13.0,
                    if shell.add_app_picker_open {
                        p.text_primary
                    } else {
                        p.cta_primary_text
                    },
                ))
                .child(if shell.add_app_picker_open {
                    "Done"
                } else {
                    "Add app"
                }),
        )
        .into_any_element();

    let header = page_header("Apps & Rules", None, Some(header_actions), palette);

    // Unified segmented controls (recessed track + raised neutral active thumb across both bars)
    let scope_pill = div()
        .id("apps-scope-pill")
        .p(px(2.0))
        .rounded(tokens::RADIUS_CONTROL)
        .bg(p.bg_card_recessed)
        .border_1()
        .border_color(p.border_whisper)
        .flex()
        .items_center()
        .gap(px(2.0))
        .tooltip(build_tooltip(
            "Show scope",
            "View your active rules, or show all built-in app rules in this same list to edit them directly.",
            p,
        ))
        .child(
            div()
                .id("apps-scope-my")
                .h(tokens::SEGMENTED_H)
                .px(px(11.0))
                .rounded(tokens::RADIUS_CHIP)
                .border_1()
                .flex()
                .items_center()
                .text_xs()
                .whitespace_nowrap()
                .cursor_pointer()
                .when(shell.app_scope == AppScope::MyRules, |d| {
                    d.bg(p.bg_surface_raised)
                        .border_color(p.border_subtle)
                        .text_color(p.text_primary)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(shell.app_scope != AppScope::MyRules, |d| {
                    d.border_color(p.transparent())
                        .text_color(p.text_secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(move |s| s.text_color(p.text_primary))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.app_scope = AppScope::MyRules;
                    cx.notify();
                }))
                .child(format!("My rules ({my_count})")),
        )
        .child(
            div()
                .id("apps-scope-all")
                .h(tokens::SEGMENTED_H)
                .px(px(11.0))
                .rounded(tokens::RADIUS_CHIP)
                .border_1()
                .flex()
                .items_center()
                .text_xs()
                .whitespace_nowrap()
                .cursor_pointer()
                .when(shell.app_scope == AppScope::All, |d| {
                    d.bg(p.bg_surface_raised)
                        .border_color(p.border_subtle)
                        .text_color(p.text_primary)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(shell.app_scope != AppScope::All, |d| {
                    d.border_color(p.transparent())
                        .text_color(p.text_secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(move |s| s.text_color(p.text_primary))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.app_scope = AppScope::All;
                    cx.notify();
                }))
                .child(format!("All ({all_count})")),
        );

    let mut rule_filter_bar = div()
        .p(px(2.0))
        .rounded(tokens::RADIUS_CONTROL)
        .bg(p.bg_card_recessed)
        .border_1()
        .border_color(p.border_whisper)
        .flex()
        .items_center()
        .gap(px(2.0))
        .flex_wrap()
        .child(
            div()
                .id("apps-rf-all")
                .h(tokens::SEGMENTED_H)
                .px(px(10.0))
                .rounded(tokens::RADIUS_CHIP)
                .border_1()
                .flex()
                .items_center()
                .text_xs()
                .whitespace_nowrap()
                .cursor_pointer()
                .when(shell.app_rule_filter.is_none(), |d| {
                    d.bg(p.bg_surface_raised)
                        .border_color(p.border_subtle)
                        .text_color(p.text_primary)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(shell.app_rule_filter.is_some(), |d| {
                    d.border_color(p.transparent())
                        .text_color(p.text_secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(move |s| s.text_color(p.text_primary))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.app_rule_filter = None;
                    cx.notify();
                }))
                .child("All"),
        );

    for kind in AppRuleKind::ALL {
        let selected = shell.app_rule_filter == Some(kind);
        rule_filter_bar = rule_filter_bar.child(
            div()
                .id(SharedString::from(format!("apps-rf-{}", kind.slug())))
                .h(tokens::SEGMENTED_H)
                .px(px(10.0))
                .rounded(tokens::RADIUS_CHIP)
                .border_1()
                .flex()
                .items_center()
                .text_xs()
                .whitespace_nowrap()
                .cursor_pointer()
                .when(selected, |d| {
                    d.bg(p.bg_surface_raised)
                        .border_color(p.border_subtle)
                        .text_color(p.text_primary)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!selected, |d| {
                    d.border_color(p.transparent())
                        .text_color(p.text_secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(move |s| s.text_color(p.text_primary))
                })
                .tooltip(build_tooltip(kind.label(), kind.description(), p))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.app_rule_filter = Some(kind);
                    cx.notify();
                }))
                .child(kind.label()),
        );
    }

    // Equal-width category tag filter pills sized to the widest tag in the bar
    let mut filter_tag_labels: Vec<&str> = Vec::with_capacity(known_tags.len() + 1);
    filter_tag_labels.push("All tags");
    for t in &known_tags {
        filter_tag_labels.push(t.as_str());
    }
    let filter_tag_w = uniform_pill_width(&filter_tag_labels, 26.0, 78.0, 140.0);

    let mut tag_bar = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(6.0))
        .flex_wrap()
        .child(
            div()
                .id("apps-tag-all")
                .w(filter_tag_w)
                .h(tokens::PILL_FILTER_H)
                .px(px(10.0))
                .rounded_full()
                .border_1()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .cursor_pointer()
                .when(shell.app_tag_filter.is_none(), |d| {
                    d.bg(p.bg_surface_raised)
                        .border_color(p.border_strong)
                        .text_color(p.text_primary)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(shell.app_tag_filter.is_some(), |d| {
                    d.bg(p.transparent())
                        .border_color(p.border_whisper)
                        .text_color(p.text_secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(move |s| {
                            s.bg(p.bg_row_hover)
                                .border_color(p.border_subtle)
                                .text_color(p.text_primary)
                        })
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.app_tag_filter = None;
                    cx.notify();
                }))
                .child(div().truncate().child("All tags")),
        );

    for (idx, tag) in known_tags.iter().enumerate() {
        let selected = shell
            .app_tag_filter
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case(tag));
        let tag_click = tag.clone();
        tag_bar = tag_bar.child(
            div()
                .id(SharedString::from(format!("apps-tag-filter-{idx}")))
                .w(filter_tag_w)
                .h(tokens::PILL_FILTER_H)
                .px(px(10.0))
                .rounded_full()
                .border_1()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .cursor_pointer()
                .when(selected, |d| {
                    d.bg(p.bg_surface_raised)
                        .border_color(p.border_strong)
                        .text_color(p.text_primary)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!selected, |d| {
                    d.bg(p.transparent())
                        .border_color(p.border_whisper)
                        .text_color(p.text_secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(move |s| {
                            s.bg(p.bg_row_hover)
                                .border_color(p.border_subtle)
                                .text_color(p.text_primary)
                        })
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.app_tag_filter = Some(tag_click.clone());
                    cx.notify();
                }))
                .child(div().truncate().child(tag.clone())),
        );
    }

    // Apply scope, rule filter, tag filter, and text query
    let q = shell.rule_filter.trim().to_lowercase();
    let visible: Vec<AppTileData> = all_items
        .into_iter()
        .filter(|item| shell.app_scope == AppScope::All || item.is_custom_or_primary)
        .filter(|item| shell.app_rule_filter.is_none_or(|r| item.rule == r))
        .filter(|item| {
            shell
                .app_tag_filter
                .as_deref()
                .is_none_or(|tf| item.tags.iter().any(|t| t.eq_ignore_ascii_case(tf)))
        })
        .filter(|item| {
            q.is_empty()
                || item.name.to_lowercase().contains(&q)
                || item.tags.iter().any(|t| t.to_lowercase().contains(&q))
        })
        .collect();

    let shown_count = visible.len();
    let controls_block = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .flex_wrap()
                .child(scope_pill)
                .child(rule_filter_bar),
        )
        .child(tag_bar);

    // Equal-width category tag pills across all visible rows so `+ Tag` aligns vertically
    let row_tag_labels: Vec<&str> = visible
        .iter()
        .flat_map(|item| item.tags.iter().map(String::as_str))
        .collect();
    let row_tag_w = uniform_pill_width(&row_tag_labels, 24.0, 74.0, 140.0);

    let section_title = match shell.app_scope {
        AppScope::MyRules => "My app rules",
        AppScope::All => "All app rules",
    };
    let section_meta = format!(
        "{shown_count} rule{}",
        if shown_count == 1 { "" } else { "s" }
    );

    let list_section: AnyElement = if visible.is_empty() {
        glass_section_with_meta(
            section_title,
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
                            .child("No matching app rules"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_tertiary)
                            .child("Adjust filters or click + Add app."),
                    )
                    .into_any_element(),
            ],
        )
    } else {
        let mut rows: Vec<AnyElement> = Vec::with_capacity(visible.len());
        for item in &visible {
            let (fg, bg, border) = rule_colors(item.rule, &p);
            let modified = item.default_rule.is_some_and(|d| d != item.rule);
            let app_for_rule = item.name.clone();
            let app_for_tag = item.name.clone();
            let tip_title = format!("{} · {}", item.name, item.rule.label());
            let tip_body = item.rule.description().to_string();

            let mut tags_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
            for tag in &item.tags {
                tags_row = tags_row.child(
                    div()
                        .w(row_tag_w)
                        .h(tokens::PILL_TAG_H)
                        .px(px(10.0))
                        .rounded_full()
                        .bg(p.bg_control)
                        .border_1()
                        .border_color(p.border_whisper)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_secondary)
                        .child(div().truncate().child(tag.clone())),
                );
            }
            tags_row = tags_row.child(
                div()
                    .id(SharedString::from(format!("app-tag-btn-{}", item.name)))
                    .w(px(66.0))
                    .h(tokens::PILL_TAG_H)
                    .rounded_full()
                    .border_1()
                    .border_color(p.border_whisper)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_tertiary)
                    .cursor_pointer()
                    .hover(move |s| {
                        s.bg(p.bg_control_hover)
                            .border_color(p.border_subtle)
                            .text_color(p.text_primary)
                    })
                    .tooltip(build_tooltip(
                        "Category tags",
                        "Assign or create category tags to organize your apps.",
                        p,
                    ))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_tag_editor(app_for_tag.clone(), window, cx);
                    }))
                    .child("+ Tag"),
            );

            let row = div()
                .id(SharedString::from(format!("app-tile-{}", item.name)))
                .w_full()
                .px(px(16.0))
                .py(px(11.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(14.0))
                .hover(move |s| s.bg(p.bg_row_hover))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .flex_1()
                        .min_w_0()
                        .flex_wrap()
                        .child(
                            div()
                                .w(tokens::APP_NAME_COL_W)
                                .flex()
                                .items_center()
                                .gap(px(7.0))
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.text_primary)
                                        .truncate()
                                        .child(item.name.clone()),
                                )
                                .when(item.is_running, |d| {
                                    d.child(
                                        div()
                                            .w(px(6.0))
                                            .h(px(6.0))
                                            .rounded_full()
                                            .bg(p.success)
                                            .flex_shrink_0(),
                                    )
                                })
                                .when(modified, |d| {
                                    d.child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_tertiary)
                                            .flex_shrink_0()
                                            .child("Edited"),
                                    )
                                }),
                        )
                        .child(tags_row),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("app-rule-dd-{}", item.name)))
                        .w(tokens::RULE_BTN_W)
                        .h(tokens::BTN_COMPACT_H)
                        .px(px(10.0))
                        .rounded(tokens::RADIUS_CHIP)
                        .bg(bg)
                        .border_1()
                        .border_color(border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(4.0))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(move |s| s.border_color(p.border_strong))
                        .tooltip(build_tooltip_owned(tip_title, tip_body, p))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.rule_menu_app = Some(app_for_rule.clone());
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(fg)
                                .truncate()
                                .child(item.rule.label()),
                        )
                        .child(icons::icon(IconKind::ChevronDown, 11.0, fg)),
                )
                .into_any_element();

            rows.push(row);
        }

        glass_section_with_meta(section_title, Some(section_meta), palette, rows)
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .child(header)
        .child(controls_block)
        .child(list_section)
        .into_any_element()
}

/// On-demand slide-over right Add App drawer (shown ONLY after clicking `+ Add app`).
pub fn render_add_app_drawer(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let selected_rule = shell.drawer_rule;
    let selected_tag = shell.drawer_tag.as_deref();

    // 5-rule selector grid
    let mut rule_grid = div().w_full().flex().flex_col().gap(px(6.0));
    let rule_pairs: &[&[AppRuleKind]] = &[
        &[AppRuleKind::IgnoreAudio, AppRuleKind::NeverBlock],
        &[AppRuleKind::AwakeRunning, AppRuleKind::AwakeFocused],
        &[AppRuleKind::NeverMinimize],
    ];
    for pair in rule_pairs {
        let mut r = div().w_full().flex().gap(px(6.0));
        for &kind in *pair {
            let active = kind == selected_rule;
            let (fg, bg, border) = rule_colors(kind, &p);
            r = r.child(
                div()
                    .id(SharedString::from(format!("drawer-rule-{}", kind.slug())))
                    .flex_1()
                    .h(px(30.0))
                    .px(px(8.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .border_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .when(active, |d| d.bg(bg).border_color(border).text_color(fg))
                    .when(!active, |d| {
                        d.bg(p.bg_surface)
                            .border_color(p.border_whisper)
                            .text_color(p.text_secondary)
                            .hover(move |s| s.bg(p.bg_control_hover).text_color(p.text_primary))
                    })
                    .tooltip(build_tooltip(kind.label(), kind.description(), p))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.drawer_rule = kind;
                        cx.notify();
                    }))
                    .child(kind.label()),
            );
        }
        rule_grid = rule_grid.child(r);
    }

    // Category tag selector chips
    let mut tag_chips = div().flex().items_center().gap(px(6.0)).flex_wrap();
    let presets_tags = shell.all_known_tags();
    for (idx, tag) in presets_tags.iter().enumerate() {
        let active = selected_tag.is_some_and(|t| t.eq_ignore_ascii_case(tag));
        let tag_val = tag.clone();
        tag_chips = tag_chips.child(
            div()
                .id(SharedString::from(format!("drawer-tag-{idx}")))
                .h(px(24.0))
                .px(px(9.0))
                .rounded_full()
                .border_1()
                .flex()
                .items_center()
                .text_xs()
                .cursor_pointer()
                .when(active, |d| {
                    d.bg(p.accent_soft)
                        .border_color(p.accent_border)
                        .text_color(p.live_accent)
                })
                .when(!active, |d| {
                    d.bg(p.bg_surface)
                        .border_color(p.border_whisper)
                        .text_color(p.text_secondary)
                        .hover(move |s| s.text_color(p.text_primary))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this
                        .drawer_tag
                        .as_deref()
                        .is_some_and(|cur| cur.eq_ignore_ascii_case(&tag_val))
                    {
                        this.drawer_tag = None;
                    } else {
                        this.drawer_tag = Some(tag_val.clone());
                    }
                    cx.notify();
                }))
                .child(tag.clone()),
        );
    }

    // Running apps list (shown ONLY inside this on-demand drawer)
    let mut running_col = div().w_full().flex().flex_col().gap(px(6.0));
    let mut seen_running = HashSet::new();
    let mut added_rows = 0usize;
    for task in &shell.telemetry.running_tasks {
        let clean = clean_process_name(&task.process_name);
        if clean.is_empty() || !seen_running.insert(clean.to_lowercase()) {
            continue;
        }
        if added_rows >= 12 {
            break;
        }
        added_rows += 1;
        let existing_rule = AppRuleKind::current_rule_for(&shell.config, &clean);
        let clean_click = clean.clone();
        let display_sub = if !task.display_title.trim().is_empty()
            && !task.display_title.eq_ignore_ascii_case(&clean)
        {
            task.display_title.clone()
        } else if task.is_playing_audio {
            "Audio".to_string()
        } else {
            "Running".to_string()
        };

        running_col = running_col.child(
            div()
                .id(SharedString::from(format!("drawer-run-{added_rows}")))
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(tokens::RADIUS_CONTROL)
                .bg(p.bg_surface)
                .border_1()
                .border_color(p.border_whisper)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_subtle))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.assign_app_from_drawer(&clean_click, cx);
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
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_primary)
                                .truncate()
                                .child(clean.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_tertiary)
                                .truncate()
                                .child(display_sub),
                        ),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(tokens::RADIUS_CHIP)
                        .bg(p.bg_control)
                        .text_xs()
                        .text_color(if existing_rule.is_some() {
                            p.live_accent
                        } else {
                            p.text_secondary
                        })
                        .flex_shrink_0()
                        .child(existing_rule.map(AppRuleKind::label).unwrap_or("+ Add")),
                ),
        );
    }
    if added_rows == 0 {
        running_col = running_col.child(
            div()
                .py(px(10.0))
                .text_xs()
                .text_color(p.text_tertiary)
                .child("No running apps detected. Use Browse .exe… or type a name below."),
        );
    }

    let manual_focused = shell.active_input == ActiveInput::DrawerManual;
    let manual_selected =
        manual_focused && shell.input_selected_all && !shell.drawer_manual_input.is_empty();
    let manual_shown = if manual_focused {
        format_with_caret(&shell.drawer_manual_input, shell.input_cursor)
    } else {
        shell.drawer_manual_input.clone()
    };

    div()
        .id("add-app-slideover-drawer")
        .w(tokens::ADD_DRAWER_W)
        .h_full()
        .bg(p.bg_menu)
        .border_l_1()
        .border_color(p.border_subtle)
        .p(px(16.0))
        .flex()
        .flex_col()
        .justify_between()
        .gap(px(12.0))
        .flex_shrink_0()
        .child(
            div()
                .id("add-app-drawer-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .pb(px(10.0))
                        .border_b_1()
                        .border_color(p.border_whisper)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .child("Add App"),
                        )
                        .child(
                            div()
                                .id("drawer-close-btn")
                                .w(px(24.0))
                                .h(px(24.0))
                                .rounded(tokens::RADIUS_CHIP)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.bg_control_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_add_app_picker(cx);
                                }))
                                .child(icons::icon(IconKind::Close, 12.0, p.text_secondary)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_secondary)
                                .child("Rule"),
                        )
                        .child(rule_grid),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_secondary)
                                .child("Category tag"),
                        )
                        .child(tag_chips),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.text_secondary)
                                        .child("Running"),
                                )
                                .child(
                                    div()
                                        .id("drawer-refresh-running")
                                        .text_xs()
                                        .text_color(p.live_accent)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.refresh_telemetry_now(cx);
                                        }))
                                        .child("Refresh"),
                                ),
                        )
                        .child(running_col),
                ),
        )
        .child(
            div()
                .pt(px(12.0))
                .border_t_1()
                .border_color(p.border_whisper)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .id("drawer-browse-exe-btn")
                        .w_full()
                        .h(px(32.0))
                        .rounded(tokens::RADIUS_CONTROL)
                        .bg(p.bg_control)
                        .border_1()
                        .border_color(p.border_strong)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if shell.browse_busy {
                            p.text_disabled
                        } else {
                            p.text_primary
                        })
                        .when(!shell.browse_busy, |d| {
                            d.cursor_pointer().hover(move |s| s.bg(p.bg_control_hover))
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.browse_exe_from_drawer(cx);
                        }))
                        .child(if shell.browse_busy {
                            "Waiting for dialog…"
                        } else {
                            "Browse .exe…"
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .id("drawer-manual-input")
                                .flex_1()
                                .min_w_0()
                                .h(px(32.0))
                                .px(px(10.0))
                                .rounded(tokens::RADIUS_CONTROL)
                                .bg(p.bg_surface_raised)
                                .border_1()
                                .border_color(if manual_focused {
                                    p.border_focus
                                } else {
                                    p.border_subtle
                                })
                                .flex()
                                .items_center()
                                .cursor_text()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.focus_input(ActiveInput::DrawerManual, window, cx);
                                }))
                                .child(
                                    if shell.drawer_manual_input.is_empty() && !manual_focused {
                                        div()
                                            .text_xs()
                                            .text_color(p.text_tertiary)
                                            .truncate()
                                            .child("Process name…")
                                    } else {
                                        div()
                                            .text_xs()
                                            .text_color(p.text_primary)
                                            .when(manual_selected, |d| {
                                                d.px(px(3.0)).rounded(px(3.0)).bg(p.accent_soft)
                                            })
                                            .truncate()
                                            .child(manual_shown)
                                    },
                                ),
                        )
                        .child(
                            div()
                                .id("drawer-manual-add-btn")
                                .h(px(32.0))
                                .px(px(12.0))
                                .rounded(tokens::RADIUS_CONTROL)
                                .bg(p.cta_primary_bg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.cta_primary_text)
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.cta_primary_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.commit_drawer_manual_entry(cx);
                                }))
                                .child("Add"),
                        ),
                ),
        )
        .into_any_element()
}
