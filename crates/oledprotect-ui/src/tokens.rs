// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect v4.1 Design Tokens — Pure #000000 OLED Black geometry, typography, and spacing.

use gpui::{Pixels, px};

// Font families (Windows 11 Fluent 2 native stack)
pub const FONT_TEXT: &str = "Segoe UI Variable Text";
pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";
pub const FONT_MONO: &str = "Cascadia Code";

// Settings window geometry
pub const WIN_DEFAULT_W: f32 = 1040.0;
pub const WIN_DEFAULT_H: f32 = 720.0;
pub const WIN_MIN_W: f32 = 860.0;
pub const WIN_MIN_H: f32 = 580.0;

// Chrome & navigation rail (expanded by default so all 4 tabs are immediately clear)
pub const TITLEBAR_H: Pixels = px(42.0);
pub const TITLEBAR_BTN: Pixels = px(28.0);
pub const CAPTION_BTN_W: Pixels = px(46.0);
pub const RAIL_COLLAPSED_W: Pixels = px(64.0);
pub const RAIL_EXPANDED_W: Pixels = px(196.0);
pub const RAIL_ICON_BTN: Pixels = px(40.0);
pub const SETTINGS_MENU_W: Pixels = px(320.0);
pub const ADD_DRAWER_W: Pixels = px(320.0);
pub const RULE_BTN_W: Pixels = px(144.0);
pub const STAGE_MAX_W: Pixels = px(896.0);
pub const INSPECTOR_DOCK_MIN_H: Pixels = px(38.0);
pub const FLOATING_DOCK_CLEARANCE: Pixels = px(84.0);

// Optical vector icon sizes
pub const ICON_SM: f32 = 16.0;
pub const ICON_MD: f32 = 18.0;
pub const ICON_LG: f32 = 20.0;

// NVIDIA-inspired Setup / Uninstall GPUI wizard geometry
pub const SETUP_WIN_W: f32 = 640.0;
pub const SETUP_WIN_H: f32 = 460.0;
pub const SETUP_WIN_MIN_W: f32 = 600.0;
pub const SETUP_WIN_MIN_H: f32 = 440.0;
pub const SETUP_RAIL_W: Pixels = px(176.0);
pub const SETUP_CTA_H: Pixels = px(34.0);
pub const SETUP_STEP_CIRCLE: Pixels = px(22.0);
pub const SETUP_STEP_BADGE_SIZE: Pixels = px(16.0);
pub const PROGRESS_BAR_H: Pixels = px(8.0);
pub const HAIRLINE_PROGRESS_H: Pixels = px(2.0);

// Corner radii (WinUI 3 + OLED Obsidian language)
pub const RADIUS_PANE: Pixels = px(16.0);
pub const RADIUS_CARD: Pixels = px(12.0);
pub const RADIUS_CONTROL: Pixels = px(8.0);
pub const RADIUS_CHIP: Pixels = px(6.0);

// Control dimensions
pub const TOGGLE_W: Pixels = px(40.0);
pub const TOGGLE_H: Pixels = px(22.0);
pub const TOGGLE_KNOB: Pixels = px(16.0);
pub const SEGMENTED_H: Pixels = px(28.0);
pub const PRESET_PILL_H: Pixels = px(24.0);
pub const RULE_MASTER_W: Pixels = px(220.0);
