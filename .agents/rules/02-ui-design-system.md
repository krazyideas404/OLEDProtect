---
description: Enforces OLEDProtect v4.0 Pure #000000 OLED Black design system, plain-English UX copy budget, expanded 4-tab sidebar, Live Task Picker, and 100% dual hover explanation coverage when editing crates/oledprotect-ui/**.
trigger: model_decision
---

# OLEDProtect v4.0 UI Design System Rules

- **Pure `#000000` OLED Black Only:** Every GPUI window uses `ThemePalette::oled()` and `ThemePalette::window_background()` (`WindowBackgroundAppearance::Opaque`) so background OLED subpixels stay physically OFF. Never add translucent backdrop or surface material switchers.
- **Zero Raw Hex Outside `theme.rs`:** All colors, alpha surfaces, borders, shadows, and geometry tokens must come exclusively from `crates/oledprotect-ui/src/tokens.rs` and `crates/oledprotect-ui/src/theme.rs`.
- **Expanded 4-Tab Sidebar (`rail_expanded: true`, `196px`):** `Protection`, `Exemptions`, `Apps & Rules`, and `Diagnostics` — unmistakable plain-English labels, collapsible to `64px`.
- **Plain-English Copy Budget:** Short 2–4 word titles and clean 1-line subtitles in visible UI; place Win32/WASAPI/IPC technical rationale in dual hover explanations (floating `HoverTooltipView` + shared non-truncated bottom `render_inspector_dock`).
- **Live Task Picker + Clean `.exe` Fallback:** In `Apps & Rules`, process categories provide a searchable live Task Picker (`telemetry.running_tasks` with `Audio`/`Visible` and current-category badges), an off-thread `Browse .exe…` button (`platform::pick_exe_dialog`), and manual input fallback — all committing cleanly via `RuleCategory::assign_exe_clean` with `Ctrl+Z` undo.
- **Off-Thread Persistence & Anti-Flicker:** Use `ConfigWriter` (zero sync `save_to_file`), single-flight `TELEMETRY_IN_FLIGHT`, and `action_epoch` anti-flicker guard on Pause/Resume.
- **Destructive Safety & GPUI Overlay Hygiene:** `Uninstall` and `Reset Defaults` require an explicit confirmation modal. Never put `.occlude()` on full-width centering wrappers; keep floating docks outside `overflow_y_scroll()` with `FLOATING_DOCK_CLEARANCE`; never nest clickable pills inside `WindowControlArea::Drag`.
