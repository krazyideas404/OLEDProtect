---
description: Enforces StillGuard's Cider-inspired Pure #000000 OLED Black x Smoked WinUI 3 Mica-Glass x Apple Liquid Glass design system and 100% dual hover explanation coverage when editing src/ui/**.
trigger: model_decision
---

# StillGuard v3.0 UI Design System Rules

- **Pure `#000000` OLED Core + Smoked Mica-Glass:** Use GPUI `0.3.0` premultiplied DWM compositing (`MicaAltBackdrop` default, `Blurred` Acrylic alt, `Opaque` `#000000` alt) so `#000000` stage/gutters stay true zero-nit black while floating rails, cards, and Cider docks use smoked translucent obsidian with `1px` top specular light catches.
- **Zero Raw Hex Outside `theme.rs`:** All colors, alpha surfaces, borders, shadows, and typography sizes must come from `src/ui/tokens.rs` and `src/ui/theme.rs`.
- **Consolidated 4-Tab IA:** `Protection`, `Exemptions`, unified `Apps & Media` (Master-Detail 10-category split), and `System & Live`.
- **100% Dual Hover Explanations:** Every interactive control (toggles, sliders, presets, rule rows, inputs, nav items, dock buttons, titlebar controls) must wire BOTH a frosted floating `HoverTooltipView` AND the instant non-truncated bottom Inspector Dock.
- **Instant Auto-Apply + `Ctrl+Z` Undo:** Commit toggles/checkboxes/presets immediately (sliders on mouse-up / 300ms debounce) with a 20-step undo ring buffer and floating Undo pill.
- **Destructive Safety:** `Uninstall` and `Reset Defaults` require an explicit in-app Glass Confirmation Modal.
- **GPUI Overlay Hygiene:** Never put `.occlude()` on full-width centering wrappers; keep floating Cider docks outside `overflow_y_scroll()` with `.pb(px(92.))` bottom clearance; never nest clickable pills inside `WindowControlArea::Drag`.
