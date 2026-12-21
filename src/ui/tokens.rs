// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// StillGuard v3.0 design tokens: WinUI 3 typography ramp, 4px spacing grid, radii, and motion timings.

use gpui::{Pixels, px};
use std::time::Duration;

// Native Windows 11 DirectWrite font families
pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";
pub const FONT_TEXT: &str = "Segoe UI Variable Text";
pub const FONT_MONO: &str = "Cascadia Mono";

// Window geometry
pub const WIN_DEFAULT_W: f32 = 1120.0;
pub const WIN_DEFAULT_H: f32 = 740.0;
pub const WIN_MIN_W: f32 = 880.0;
pub const WIN_MIN_H: f32 = 620.0;

// Chrome dimensions
pub const TITLEBAR_H: Pixels = px(42.0);
pub const CAPTION_BTN_W: Pixels = px(46.0);
pub const RAIL_COLLAPSED_W: Pixels = px(68.0);
pub const RAIL_EXPANDED_W: Pixels = px(208.0);
pub const MASTER_LIST_W: Pixels = px(204.0);
pub const INSPECTOR_DOCK_MIN_H: Pixels = px(38.0);
pub const FLOATING_DOCK_CLEARANCE: Pixels = px(96.0);

// Concentric corner radii
pub const RADIUS_PANE: Pixels = px(16.0);
pub const RADIUS_CARD: Pixels = px(12.0);
pub const RADIUS_CONTROL: Pixels = px(8.0);
pub const RADIUS_CHIP: Pixels = px(6.0);

// Motion timings (clamped to 0ms when OS reduced-motion is enabled)
pub const DUR_HOVER_MS: u64 = 120;
#[allow(dead_code)]
pub const DUR_TOGGLE_MS: u64 = 170;
#[allow(dead_code)]
pub const DUR_EXPANDER_MS: u64 = 200;

pub fn motion_duration(ms: u64, reduced_motion: bool) -> Duration {
    if reduced_motion {
        Duration::ZERO
    } else {
        Duration::from_millis(ms)
    }
}
