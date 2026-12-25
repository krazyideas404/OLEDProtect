// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Tab 3: Apps & Rules — 4 smart rule groups (Allow Sleep, Keep Awake, Never Minimize, Advanced)
// with an on-demand Add App panel (running apps, off-thread Browse .exe…, manual fallback).
// Running apps are NEVER listed permanently — only after the user clicks `+ Add app`.

use crate::components::glass_card::{glass_card, running_pill, status_pill};
use crate::components::tooltip::{build_tooltip, build_tooltip_owned};
use crate::icons;
use crate::shell::{OLEDProtectShell, format_with_caret};
use crate::state::{ActiveInput, RuleCategory, RuleGroup};
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{AnyElement, Context, FontWeight, Rgba, SharedString, Window, div, prelude::*, px};
use oledprotect_core::config::clean_process_name;
use std::collections::HashSet;

/// Rows shown in the running-apps list of the Add App panel before asking to narrow the search.
const MAX_PICKER_ROWS: usize = 8;
/// Show the saved-rules filter only when the list is long enough to need it.
const FILTER_MIN_ROWS: usize = 8;

struct RuleRowItem {
    cat: RuleCategory,
    value: String,
    running_title: Option<String>,
    has_audio: bool,
    is_running: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnKind {
    Primary,
    Secondary,
    Warning,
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
        RuleCategory::ExemptForeground => "Type .exe to keep awake when focused...",
        RuleCategory::Browsers => "Type browser .exe (e.g. chrome, zen)...",
        RuleCategory::MusicBrowserTitles => "Add music tab keyword (e.g. SoundCloud)...",
        RuleCategory::VideoPlayers => "Type video player .exe (e.g. vlc, mpv, Plex)...",
        RuleCategory::ScreenShareTitles => "Add screen-share window title keyword...",
    }
}

/// Foreground / soft background / border colors for a group's behavior tag.
fn tag_colors(group: RuleGroup, p: &ThemePalette) -> (Rgba, Rgba, Rgba) {
    match group {
        RuleGroup::AllowSleep => (p.info, p.info_soft, p.info_border),
        RuleGroup::KeepAwake => (p.accent, p.accent_soft, p.accent_border),
        RuleGroup::NeverMinimize => (p.warning, p.warning_soft, p.warning_border),
        RuleGroup::Advanced => (p.text_secondary, p.bg_control, p.border_subtle),
    }
}

fn tag_pill(label: &'static str, colors: (Rgba, Rgba, Rgba)) -> AnyElement {
    div()
        .px(px(8.0))
        .py(px(1.0))
        .rounded_full()
        .bg(colors.1)
        .border_1()
        .border_color(colors.2)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.0)
        .whitespace_nowrap()
        .flex_shrink_0()
        .child(label)
        .into_any_element()
}

/// Compact button with dual hover explanation (tooltip + inspector dock).
#[allow(clippy::too_many_arguments)]
fn action_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon: Option<AnyElement>,
    kind: BtnKind,
    enabled: bool,
    tip_title: &'static str,
    tip_body: &'static str,
    palette: &ThemePalette,
    on_click: impl Fn(&mut OLEDProtectShell, &mut Window, &mut Context<OLEDProtectShell>) + 'static,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    div()
        .id(id.into())
        .h(px(32.0))
        .px(px(13.0))
        .rounded(tokens::RADIUS_CONTROL)
        .border_1()
        .flex()
        .items_center()
        .gap(px(7.0))
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .when(!enabled, |d| {
            d.bg(p.bg_control_disabled)
                .border_color(p.border_hairline)
                .text_color(p.text_disabled)
        })
        .when(enabled && kind == BtnKind::Primary, |d| {
            d.bg(p.accent)
                .border_color(p.accent)
                .text_color(p.text_on_accent)
                .cursor_pointer()
                .hover(move |s| s.bg(p.accent_hover))
        })
        .when(enabled && kind == BtnKind::Secondary, |d| {
            d.bg(p.bg_control)
                .border_color(p.border_hairline)
                .text_color(p.text_primary)
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_control_hover).border_color(p.border_strong))
        })
        .when(enabled && kind == BtnKind::Warning, |d| {
            d.bg(p.warning_soft)
                .border_color(p.warning_border)
                .text_color(p.warning)
                .cursor_pointer()
                .hover(move |s| s.bg(p.warning).text_color(p.text_on_accent))
        })
        .tooltip(build_tooltip(tip_title, tip_body, p))
        .on_hover(cx.listener(move |this, hovered, _, cx| {
            if *hovered {
                this.set_hover(tip_title.to_uppercase(), tip_body, cx);
            }
        }))
        .on_click(cx.listener(move |this, _, window, cx| {
            if enabled {
                on_click(this, window, cx);
            }
        }))
        .when_some(icon, |d, ic| d.child(ic))
        .child(label.into())
        .into_any_element()
}

/// Single-line text input bound to one of the shell's `ActiveInput` buffers.
#[allow(clippy::too_many_arguments)]
fn text_field(
    shell: &OLEDProtectShell,
    p: ThemePalette,
    id: &'static str,
    placeholder: &'static str,
    value: &str,
    kind: ActiveInput,
    with_search_icon: bool,
    tip_title: &'static str,
    tip_body: &'static str,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let focused = shell.active_input == kind;
    let selected = focused && shell.input_selected_all && !value.is_empty();
    let shown = if focused {
        format_with_caret(value, shell.input_cursor)
    } else {
        value.to_string()
    };

    div()
        .id(id)
        .flex_1()
        .min_w(px(120.0))
        .h(px(34.0))
        .px(px(11.0))
        .rounded(tokens::RADIUS_CONTROL)
        .bg(p.bg_control)
        .border_1()
        .border_color(if focused {
            p.border_focus
        } else {
            p.border_hairline
        })
        .flex()
        .items_center()
        .gap(px(7.0))
        .cursor_text()
        .tooltip(build_tooltip(tip_title, tip_body, p))
        .on_hover(cx.listener(move |this, hovered, _, cx| {
            if *hovered {
                this.set_hover(tip_title.to_uppercase(), tip_body, cx);
            }
        }))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.active_input = kind;
            this.input_cursor = match kind {
                ActiveInput::RuleFilter => this.rule_filter.len(),
                ActiveInput::RuleAdd => this.rule_add_input.len(),
                ActiveInput::TaskPickerFilter => this.task_picker_filter.len(),
                _ => 0,
            };
            this.input_selected_all = false;
            this.focus_handle.focus(window, cx);
            cx.notify();
        }))
        .when(with_search_icon, |d| {
            d.child(icons::icon_search(if focused {
                p.accent
            } else {
                p.text_tertiary
            }))
        })
        .child(if value.is_empty() && !focused {
            div()
                .text_xs()
                .text_color(p.text_tertiary)
                .truncate()
                .child(placeholder)
        } else {
            div()
                .text_xs()
                .text_color(p.text_primary)
                .when(selected, |d| {
                    d.px(px(4.0)).rounded(px(4.0)).bg(p.accent_soft)
                })
                .truncate()
                .child(shown)
        })
        .into_any_element()
}

pub fn render_apps_rules_page(
    shell: &OLEDProtectShell,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let group = shell.active_rule_group;
    let active_cat = shell.active_rule_cat;
    let is_advanced = group == RuleGroup::Advanced;
    let proc_cat = active_cat.is_process_list();
    let picker_open = shell.add_app_picker_open && proc_cat;

    // ── 1. Compact group segmented bar (4 smart groups, rule counts inline) ──
    let mut group_bar = div()
        .id("rules-group-bar")
        .w_full()
        .p(px(3.0))
        .rounded(px(10.0))
        .bg(p.bg_card_recessed)
        .border_1()
        .border_color(p.border_subtle)
        .flex()
        .items_center()
        .gap(px(3.0));

    for g in RuleGroup::ALL {
        let selected = g == group;
        let label = g.label();
        let help = g.hover_help();
        let count = g.rule_count(&shell.config);

        group_bar = group_bar.child(
            div()
                .id(SharedString::from(format!("rules-group-{}", g.slug())))
                .flex_1()
                .min_w_0()
                .h(px(32.0))
                .px(px(10.0))
                .rounded(tokens::RADIUS_CONTROL)
                .border_1()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(7.0))
                .cursor_pointer()
                .when(selected, |d| {
                    d.bg(p.accent_soft).border_color(p.accent_border)
                })
                .when(!selected, |d| {
                    d.border_color(p.transparent())
                        .hover(move |s| s.bg(p.bg_row_hover))
                })
                .tooltip(build_tooltip(label, help, p))
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.set_hover(label.to_uppercase(), help, cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_rule_group(g, cx);
                    if !this.active_rule_cat.is_process_list() {
                        this.add_app_picker_open = false;
                    }
                }))
                .child(
                    div()
                        .text_xs()
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if selected { p.accent } else { p.text_secondary })
                        .whitespace_nowrap()
                        .truncate()
                        .child(label),
                )
                .child(
                    div()
                        .font_family(tokens::FONT_MONO)
                        .text_xs()
                        .text_color(if selected { p.accent } else { p.text_tertiary })
                        .flex_shrink_0()
                        .child(count.to_string()),
                ),
        );
    }

    // ── 2. Description + `+ Add app` button ─────────────────────────────────
    let add_tip_title = "Add app";
    let add_tip_body = "Opens the Add App panel: pick from your running apps, browse for any .exe, or type a name. Conflicting rules move automatically with Ctrl+Z undo.";
    let add_btn = proc_cat.then(|| {
        action_button(
            "apps-btn-add-app",
            if picker_open { "Done" } else { "Add app" },
            Some(if picker_open {
                icons::icon_check(p.text_primary)
            } else {
                icons::icon_plus(p.text_on_accent)
            }),
            if picker_open {
                BtnKind::Secondary
            } else {
                BtnKind::Primary
            },
            true,
            add_tip_title,
            add_tip_body,
            palette,
            move |this, window, cx| {
                if this.add_app_picker_open {
                    this.close_add_app_picker(cx);
                } else {
                    this.open_add_app_picker(window, cx);
                }
            },
            cx,
        )
    });

    let group_desc = group.description();
    let header_row = div()
        .id("rules-group-desc")
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .tooltip(build_tooltip(group.label(), group.hover_help(), p))
        .on_hover(cx.listener(move |this, hovered, _, cx| {
            if *hovered {
                this.set_hover(group.label().to_uppercase(), group.hover_help(), cx);
            }
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(p.text_secondary)
                .child(group_desc),
        )
        .when_some(add_btn, |d, btn| d.child(btn));

    let mut page = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(group_bar)
        .child(header_row);

    // ── 3. Advanced: compact sub-chips choosing which hidden list to edit ───
    if is_advanced {
        let mut chips = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_wrap();
        for cat in group.members().iter().copied() {
            let selected = cat == active_cat;
            let label = cat.label();
            let desc = cat.description();
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("adv-chip-{}", cat_slug(cat))))
                    .h(px(28.0))
                    .px(px(11.0))
                    .rounded(tokens::RADIUS_CHIP)
                    .border_1()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_xs()
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .when(selected, |d| {
                        d.bg(p.accent_soft)
                            .border_color(p.accent_border)
                            .text_color(p.accent)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!selected, |d| {
                        d.bg(p.bg_control)
                            .border_color(p.border_subtle)
                            .text_color(p.text_secondary)
                            .font_weight(FontWeight::MEDIUM)
                            .hover(move |s| s.bg(p.bg_control_hover).text_color(p.text_primary))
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
                            this.add_app_picker_open = false;
                        }
                        cx.notify();
                    }))
                    .child(label)
                    .child(
                        div()
                            .font_family(tokens::FONT_MONO)
                            .text_color(p.text_tertiary)
                            .child(cat.list(&shell.config).len().to_string()),
                    ),
            );
        }
        page = page.child(chips);
    }

    // ── 4. On-demand Add App panel (ONLY while `+ Add app` is open) ─────────
    if picker_open {
        page = page.child(render_add_app_panel(shell, group, active_cat, palette, cx));
    }

    // ── 5. Keyword categories keep a simple inline add bar (no running apps) ─
    if !proc_cat {
        let add_tip_title = "Add keyword";
        let add_tip_body = "Type a window or browser tab title phrase and press Enter or click Add. Saves automatically with Ctrl+Z undo.";
        let field = text_field(
            shell,
            p,
            "apps-keyword-add-input",
            add_placeholder_for(active_cat),
            &shell.rule_add_input,
            ActiveInput::RuleAdd,
            false,
            add_tip_title,
            add_tip_body,
            cx,
        );
        let add_kw_btn = action_button(
            "apps-keyword-add-btn",
            "Add",
            Some(icons::icon_plus(p.text_on_accent)),
            BtnKind::Primary,
            true,
            "Add keyword",
            "Adds the typed keyword to this list and saves automatically with Ctrl+Z undo.",
            palette,
            |this, _, cx| {
                this.commit_custom_rule_entry(cx);
            },
            cx,
        );
        page = page.child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(field)
                .child(add_kw_btn),
        );
    }

    // ── 6. Configured rules (rows, no permanent running-app dump) ───────────
    let visible_cats: Vec<RuleCategory> = if is_advanced {
        vec![active_cat]
    } else {
        group.members().to_vec()
    };
    let multi_tags = group.is_multi_type() && !is_advanced;
    let tag_colors_for_group = tag_colors(group, &p);

    let mut rows_data: Vec<RuleRowItem> = Vec::new();
    for cat in &visible_cats {
        let cat = *cat;
        let is_proc = cat.is_process_list();
        let mut seen: HashSet<String> = HashSet::new();
        for entry in cat.list(&shell.config) {
            let key = if is_proc {
                clean_process_name(entry).to_lowercase()
            } else {
                entry.trim().to_lowercase()
            };
            if key.is_empty() || !seen.insert(key) {
                continue;
            }
            let task = if is_proc {
                shell.telemetry.running_tasks.iter().find(|t| {
                    clean_process_name(&t.process_name)
                        .eq_ignore_ascii_case(&clean_process_name(entry))
                })
            } else {
                None
            };
            rows_data.push(RuleRowItem {
                cat,
                value: entry.clone(),
                running_title: task
                    .map(|t| t.display_title.clone())
                    .filter(|s| !s.is_empty()),
                has_audio: task.is_some_and(|t| t.is_playing_audio),
                is_running: task.is_some(),
            });
        }
    }

    let total_rows = rows_data.len();
    let filter_q = shell.rule_filter.trim().to_lowercase();
    let show_filter = total_rows > FILTER_MIN_ROWS || !filter_q.is_empty();
    if show_filter {
        page = page.child(
            div().w_full().flex().items_center().child(text_field(
                shell,
                p,
                "apps-rule-filter-input",
                "Filter saved rules...",
                &shell.rule_filter,
                ActiveInput::RuleFilter,
                true,
                "Filter list",
                "Filter the saved rules in this group. Supports cursor navigation and Ctrl+C/V/X/A/Backspace.",
                cx,
            )),
        );
    }

    let filtered: Vec<RuleRowItem> = rows_data
        .into_iter()
        .filter(|item| {
            if filter_q.is_empty() {
                return true;
            }
            item.value.to_lowercase().contains(&filter_q)
                || item
                    .running_title
                    .as_deref()
                    .is_some_and(|t| t.to_lowercase().contains(&filter_q))
        })
        .collect();

    let mut list_children: Vec<AnyElement> = Vec::new();
    if filtered.is_empty() {
        let empty_msg = if !filter_q.is_empty() {
            "No saved rules match your filter."
        } else if proc_cat {
            "Nothing here yet. Click Add app to pick a running app or browse for an .exe."
        } else {
            "No keywords yet. Type a phrase above and press Add."
        };
        list_children.push(
            div()
                .px(px(16.0))
                .py(px(22.0))
                .text_xs()
                .text_color(p.text_tertiary)
                .child(empty_msg)
                .into_any_element(),
        );
    } else {
        let total = filtered.len();
        for (idx, item) in filtered.into_iter().enumerate() {
            let cat = item.cat;
            let row_id = SharedString::from(format!("rule-item-{}-{idx}", cat_slug(cat)));
            let del_id = SharedString::from(format!("rule-del-{}-{idx}", cat_slug(cat)));
            let row_tip_title = format!("{} · {}", item.value, cat.label());
            let row_tip_body = format!(
                "{} Use the × button to remove it (reversible with Ctrl+Z).",
                cat.description()
            );
            let del_tip_title = format!("Remove {}", item.value);
            let del_tip_body = format!(
                "Remove '{}' from {} (reversible with Ctrl+Z).",
                item.value,
                cat.label()
            );
            let hover_title = row_tip_title.to_uppercase();
            let hover_body = row_tip_body.clone();
            let del_hover_title = del_tip_title.to_uppercase();
            let del_hover_body = del_tip_body.clone();
            let del_value = item.value.clone();
            let tag = cat.tag();

            list_children.push(
                div()
                    .id(row_id)
                    .mx(px(6.0))
                    .my(px(1.5))
                    .px(px(12.0))
                    .h(px(40.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .hover(move |s| s.bg(p.bg_row_hover))
                    .tooltip(build_tooltip_owned(row_tip_title, row_tip_body, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(hover_title.clone(), hover_body.clone(), cx);
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_primary)
                                    .truncate()
                                    .child(item.value),
                            )
                            .when(multi_tags, |d| d.child(tag_pill(tag, tag_colors_for_group)))
                            .when_some(item.running_title, |d, title| {
                                d.child(
                                    div()
                                        .max_w(px(170.0))
                                        .text_xs()
                                        .text_color(p.text_tertiary)
                                        .truncate()
                                        .child(title),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_shrink_0()
                            .when(item.has_audio, |d| {
                                d.child(status_pill("Audio", p.info, p.info_soft, p.info_border))
                            })
                            .when(item.is_running, |d| d.child(running_pill(palette)))
                            .child(
                                div()
                                    .id(del_id)
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded(tokens::RADIUS_CONTROL)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.danger_soft))
                                    .tooltip(build_tooltip_owned(del_tip_title, del_tip_body, p))
                                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                                        if *hovered {
                                            this.set_hover(
                                                del_hover_title.clone(),
                                                del_hover_body.clone(),
                                                cx,
                                            );
                                        }
                                    }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_rule_item(cat, del_value.clone(), cx);
                                    }))
                                    .child(icons::icon_close(p.text_tertiary)),
                            ),
                    )
                    .into_any_element(),
            );

            if idx + 1 < total {
                list_children.push(
                    div()
                        .mx(px(14.0))
                        .h(px(1.0))
                        .bg(p.border_subtle)
                        .into_any_element(),
                );
            }
        }
    }

    page.child(glass_card(palette, list_children))
        .into_any_element()
}

/// Sleek on-demand Add App panel: behavior target, searchable running apps, off-thread
/// Browse .exe…, manual fallback, and Close.
fn render_add_app_panel(
    shell: &OLEDProtectShell,
    group: RuleGroup,
    active_cat: RuleCategory,
    palette: &ThemePalette,
    cx: &mut Context<OLEDProtectShell>,
) -> AnyElement {
    let p = *palette;
    let query = shell.task_picker_filter.trim().to_lowercase();
    let cat_label = active_cat.label();
    let conflicts = active_cat.conflicting_categories();
    let browse_busy = shell.browse_busy;
    let colors = tag_colors(group, &p);

    // Header: title + behavior target chips (multi-type groups only).
    let mut header = div()
        .px(px(16.0))
        .pt(px(14.0))
        .pb(px(10.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_primary)
                        .child(if group == RuleGroup::Advanced {
                            format!("Add app to {}", active_cat.label())
                        } else {
                            format!("Add app to {}", group.label())
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(p.text_tertiary)
                        .child("Changes save automatically · Ctrl+Z undoes"),
                ),
        );

    let proc_members: Vec<RuleCategory> = group
        .members()
        .iter()
        .copied()
        .filter(|cat| cat.is_process_list())
        .collect();
    if proc_members.len() > 1 {
        let mut chips = div().flex().items_center().gap(px(6.0)).flex_wrap().child(
            div()
                .text_xs()
                .text_color(p.text_tertiary)
                .mr(px(4.0))
                .child("Add as"),
        );
        for cat in proc_members {
            let selected = cat == active_cat;
            let tag = cat.tag();
            let desc = cat.description();
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("add-target-{}", cat_slug(cat))))
                    .h(px(26.0))
                    .px(px(11.0))
                    .rounded_full()
                    .border_1()
                    .flex()
                    .items_center()
                    .text_xs()
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .when(selected, |d| {
                        d.bg(colors.1)
                            .border_color(colors.2)
                            .text_color(colors.0)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!selected, |d| {
                        d.bg(p.bg_control)
                            .border_color(p.border_subtle)
                            .text_color(p.text_secondary)
                            .font_weight(FontWeight::MEDIUM)
                            .hover(move |s| s.bg(p.bg_control_hover).text_color(p.text_primary))
                    })
                    .tooltip(build_tooltip(tag, desc, p))
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.set_hover(tag.to_uppercase(), desc, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_rule_cat = cat;
                        cx.notify();
                    }))
                    .child(tag),
            );
        }
        header = header.child(chips);
    }

    // Toolbar: search + Refresh + Browse .exe…
    let search = text_field(
        shell,
        p,
        "add-app-search-input",
        "Search running apps...",
        &shell.task_picker_filter,
        ActiveInput::TaskPickerFilter,
        true,
        "Search running apps",
        "Type an app name, window title, or .exe name to filter your running apps, then click Add.",
        cx,
    );
    let refresh_btn = action_button(
        "add-app-refresh",
        "Refresh",
        Some(icons::icon_refresh(p.text_secondary)),
        BtnKind::Secondary,
        true,
        "Refresh running apps",
        "Re-scan open windows and active audio sessions off-thread.",
        palette,
        |this, _, cx| {
            this.refresh_telemetry_now(cx);
        },
        cx,
    );
    let browse_btn = action_button(
        "add-app-browse",
        if browse_busy {
            "Browsing…"
        } else {
            "Browse .exe…"
        },
        Some(icons::icon_folder(if browse_busy {
            p.text_disabled
        } else {
            p.text_secondary
        })),
        BtnKind::Secondary,
        !browse_busy,
        "Browse .exe…",
        "Open a native Windows file picker off-thread to select any .exe on disk and add it to this group.",
        palette,
        |this, _, cx| {
            this.browse_exe_for_active_category(cx);
        },
        cx,
    );

    let toolbar = div()
        .px(px(16.0))
        .pb(px(12.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(search)
        .child(refresh_btn)
        .child(browse_btn);

    let mut children: Vec<AnyElement> = vec![
        header.into_any_element(),
        toolbar.into_any_element(),
        div().h(px(1.0)).bg(p.border_subtle).into_any_element(),
    ];

    // Running apps (deduplicated by process, filtered by the search query).
    let mut seen: HashSet<String> = HashSet::new();
    let tasks: Vec<_> = shell
        .telemetry
        .running_tasks
        .iter()
        .filter(|task| {
            let key = clean_process_name(&task.process_name).to_lowercase();
            if key.is_empty() || !seen.insert(key) {
                return false;
            }
            if query.is_empty() {
                return true;
            }
            task.process_name.to_lowercase().contains(&query)
                || task.display_title.to_lowercase().contains(&query)
        })
        .collect();

    if tasks.is_empty() {
        children.push(
            div()
                .px(px(16.0))
                .py(px(16.0))
                .text_xs()
                .text_color(p.text_tertiary)
                .child("No matching running apps. Try Refresh, Browse .exe…, or type a name below.")
                .into_any_element(),
        );
    } else {
        let shown = tasks.len().min(MAX_PICKER_ROWS);
        for (idx, task) in tasks.iter().take(shown).enumerate() {
            let cleaned = clean_process_name(&task.process_name);
            let exe_label = format!("{cleaned}.exe");
            let in_active = active_cat
                .list(&shell.config)
                .iter()
                .any(|v| clean_process_name(v).eq_ignore_ascii_case(&cleaned));
            let current_cats = RuleCategory::categories_containing(&shell.config, &cleaned);
            let other_cat = current_cats.iter().copied().find(|&c| c != active_cat);
            let will_move = current_cats.iter().any(|c| conflicts.contains(c));

            let title_display = if task.display_title.trim().is_empty() {
                cleaned.clone()
            } else {
                task.display_title.clone()
            };

            let exe_click = cleaned.clone();
            let row_tip_title = format!("{title_display} ({exe_label})");
            let row_tip_body = if in_active {
                format!("{exe_label} is already in {cat_label}.")
            } else if will_move {
                let from_label = other_cat.map(RuleCategory::label).unwrap_or("another list");
                format!(
                    "Click Move here to move {exe_label} from {from_label} to {cat_label} cleanly (Ctrl+Z undo supported)."
                )
            } else {
                format!("Click Add to put {exe_label} in {cat_label} (Ctrl+Z undo supported).")
            };
            let hover_t = row_tip_title.to_uppercase();
            let hover_b = row_tip_body.clone();

            let btn_label = if in_active {
                "✓ Added"
            } else if will_move {
                "Move here"
            } else {
                "Add"
            };

            children.push(
                div()
                    .id(SharedString::from(format!("add-app-row-{idx}")))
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
                                            .child(exe_label),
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
                    .child(action_button(
                        SharedString::from(format!("add-app-assign-{idx}")),
                        btn_label,
                        None,
                        if will_move {
                            BtnKind::Warning
                        } else {
                            BtnKind::Secondary
                        },
                        !in_active,
                        if in_active {
                            "Already added"
                        } else if will_move {
                            "Move here"
                        } else {
                            "Add to list"
                        },
                        if in_active {
                            "This running app is already saved in the selected list."
                        } else if will_move {
                            "Moves this app out of its conflicting rule list into the selected list (Ctrl+Z undo supported)."
                        } else {
                            "Adds this running app to the selected list and resolves conflicting rules automatically."
                        },
                        palette,
                        move |this, _, cx| {
                            let target = this.active_rule_cat;
                            this.assign_exe_to_category(target, &exe_click, cx);
                        },
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        if tasks.len() > shown {
            children.push(
                div()
                    .px(px(16.0))
                    .py(px(6.0))
                    .text_xs()
                    .text_color(p.text_tertiary)
                    .child(format!(
                        "Showing {shown} of {} running apps — type to narrow results.",
                        tasks.len()
                    ))
                    .into_any_element(),
            );
        }
    }

    // Manual `.exe` / name fallback + Close.
    let manual = text_field(
        shell,
        p,
        "add-app-manual-input",
        add_placeholder_for(active_cat),
        &shell.rule_add_input,
        ActiveInput::RuleAdd,
        false,
        "Manual .exe or name",
        "Type any process name (with or without .exe) and press Enter or Add. Conflicting rules move cleanly with Ctrl+Z undo.",
        cx,
    );
    let manual_add_btn = action_button(
        "add-app-manual-add",
        "Add",
        None,
        BtnKind::Primary,
        true,
        "Add typed app",
        "Adds the typed process name to the selected list and saves automatically.",
        palette,
        |this, _, cx| {
            this.commit_custom_rule_entry(cx);
        },
        cx,
    );
    let close_btn = action_button(
        "add-app-close",
        "Close",
        None,
        BtnKind::Secondary,
        true,
        "Close Add App",
        "Hide the Add App panel (Esc). Your saved rules stay unchanged.",
        palette,
        |this, _, cx| {
            this.close_add_app_picker(cx);
        },
        cx,
    );

    children.push(div().h(px(1.0)).bg(p.border_subtle).into_any_element());
    children.push(
        div()
            .px(px(16.0))
            .py(px(12.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(manual)
            .child(manual_add_btn)
            .child(div().w(px(1.0)).h(px(18.0)).bg(p.border_hairline))
            .child(close_btn)
            .into_any_element(),
    );

    glass_card(palette, children)
}
