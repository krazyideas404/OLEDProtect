// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect v4.0 Pure #000000 OLED Black Theme Palette.
// SINGLE SOURCE OF TRUTH for all colors, shadows, and specular rims (zero raw hex outside this file).
// Engineered specifically for OLED panels: #000000 true-off void canvas, ultra-low-APL obsidian
// surfaces, burn-in-safe muted chrome, and emerald active highlights.

use gpui::{BoxShadow, Hsla, Rgba, WindowBackgroundAppearance, point, px, rgba};

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    // Pure #000000 OLED Void & Ultra-Low-APL Obsidian Surfaces
    pub bg_window: Rgba,
    pub bg_titlebar: Rgba,
    pub bg_rail: Rgba,
    pub bg_stage: Rgba,
    pub bg_card_top: Rgba,
    pub bg_card_bottom: Rgba,
    pub bg_card_recessed: Rgba,
    pub bg_row_hover: Rgba,
    pub bg_control: Rgba,
    pub bg_control_hover: Rgba,
    pub bg_control_disabled: Rgba,
    pub bg_floating_dock_top: Rgba,
    pub bg_floating_dock_bottom: Rgba,
    pub bg_inspector: Rgba,
    pub bg_tooltip_top: Rgba,
    pub bg_tooltip_bottom: Rgba,
    pub bg_modal_scrim: Rgba,

    // Specular Borders & Hairlines
    pub border_hairline: Rgba,
    pub border_subtle: Rgba,
    pub border_strong: Rgba,
    pub border_specular_top: Rgba,
    pub border_dock_specular: Rgba,
    pub border_focus: Rgba,
    pub step_connector_done: Rgba,

    // Burn-in-Safe High-Contrast OLED Typography
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_tertiary: Rgba,
    pub text_disabled: Rgba,
    pub text_on_accent: Rgba,
    pub text_white: Rgba,

    // OLED Emerald Primary Accent
    pub accent: Rgba,
    pub accent_teal: Rgba,
    pub accent_hover: Rgba,
    pub accent_soft: Rgba,
    pub accent_border: Rgba,
    pub accent_glow: Rgba,

    // Semantic Status & Portable Badge
    pub success: Rgba,
    pub success_soft: Rgba,
    pub success_border: Rgba,
    pub warning: Rgba,
    pub warning_soft: Rgba,
    pub warning_border: Rgba,
    pub danger: Rgba,
    pub danger_hover: Rgba,
    pub danger_soft: Rgba,
    pub danger_border: Rgba,
    pub danger_text: Rgba,
    pub danger_glow: Rgba,
    pub info: Rgba,
    pub info_soft: Rgba,
    pub info_border: Rgba,
    pub badge_portable_bg: Rgba,
    pub badge_portable_border: Rgba,
    pub badge_portable_text: Rgba,

    // Controls & Shadow Tints
    pub toggle_off_track: Rgba,
    pub toggle_off_knob: Rgba,
    pub slider_track: Rgba,
    pub slider_thumb_ring: Rgba,
    pub shadow_card: Rgba,
    pub shadow_dock: Rgba,
    pub shadow_tooltip: Rgba,
}

impl ThemePalette {
    /// Always uses true `#000000` opaque OLED black so every background subpixel stays physically OFF.
    pub fn window_background() -> WindowBackgroundAppearance {
        WindowBackgroundAppearance::Opaque
    }

    /// True `#000000` OLED Black palette tuned for ultra-low Average Picture Level (APL) and zero
    /// burn-in glare while maintaining crisp hierarchy and specular depth.
    pub fn oled() -> Self {
        Self {
            bg_window: rgba(0x0000_00FF),
            bg_titlebar: rgba(0x0000_00FF),
            bg_rail: rgba(0x0304_06FF),
            bg_stage: rgba(0x0000_00FF),
            bg_card_top: rgba(0x090C_11FF),
            bg_card_bottom: rgba(0x0406_09FF),
            bg_card_recessed: rgba(0x0203_05FF),
            bg_row_hover: rgba(0xFFFF_FF0B),
            bg_control: rgba(0xFFFF_FF0C),
            bg_control_hover: rgba(0xFFFF_FF18),
            bg_control_disabled: rgba(0xFFFF_FF05),
            bg_floating_dock_top: rgba(0x0B0F_16F5),
            bg_floating_dock_bottom: rgba(0x0406_09F8),
            bg_inspector: rgba(0x0000_00FF),
            bg_tooltip_top: rgba(0x0E13_1CF7),
            bg_tooltip_bottom: rgba(0x0609_0EFB),
            bg_modal_scrim: rgba(0x0000_00D2),

            border_hairline: rgba(0xFFFF_FF12),
            border_subtle: rgba(0xFFFF_FF18),
            border_strong: rgba(0xFFFF_FF28),
            border_specular_top: rgba(0xFFFF_FF18),
            border_dock_specular: rgba(0xFFFF_FF24),
            border_focus: rgba(0x20E3_A2CC),
            step_connector_done: rgba(0x20E3_A266),

            text_primary: rgba(0xE6ED_F5FF),
            text_secondary: rgba(0x8E9C_B2FF),
            text_tertiary: rgba(0x5C69_7EFF),
            text_disabled: rgba(0x4651_63FF),
            text_on_accent: rgba(0x0312_0BFF),
            text_white: rgba(0xF8FA_FCFF),

            accent: rgba(0x20E3_A2FF),
            accent_teal: rgba(0x14B8_A6FF),
            accent_hover: rgba(0x36F0_B4FF),
            accent_soft: rgba(0x20E3_A21E),
            accent_border: rgba(0x20E3_A259),
            accent_glow: rgba(0x20E3_A245),

            success: rgba(0x34D3_99FF),
            success_soft: rgba(0x34D3_991C),
            success_border: rgba(0x34D3_994F),
            warning: rgba(0xF59E_0BFF),
            warning_soft: rgba(0xF59E_0B1F),
            warning_border: rgba(0xF59E_0B52),
            danger: rgba(0xE11D_48FF),
            danger_hover: rgba(0xF43F_5EFF),
            danger_soft: rgba(0xE11D_481F),
            danger_border: rgba(0xFB71_8559),
            danger_text: rgba(0xFDA4_AFFF),
            danger_glow: rgba(0xE11D_4845),
            info: rgba(0x38BD_F8FF),
            info_soft: rgba(0x38BD_F81C),
            info_border: rgba(0x38BD_F84C),

            badge_portable_bg: rgba(0x38BD_F818),
            badge_portable_border: rgba(0x38BD_F844),
            badge_portable_text: rgba(0x7DD3_FCFF),

            toggle_off_track: rgba(0x161B_24FF),
            toggle_off_knob: rgba(0x98A4_B8FF),
            slider_track: rgba(0x1419_22FF),
            slider_thumb_ring: rgba(0x090C_12FF),
            shadow_card: rgba(0x0000_00B8),
            shadow_dock: rgba(0x0000_00E6),
            shadow_tooltip: rgba(0x0000_00E6),
        }
    }

    /// Subtle OLED-safe top ambient gradient tint for wizard hero headers.
    pub fn wizard_hero_tint(&self, destructive: bool) -> Hsla {
        if destructive {
            Hsla::from(rgba(0xE11D_4816))
        } else {
            Hsla::from(rgba(0x20E3_A214))
        }
    }

    pub fn transparent(&self) -> Hsla {
        Hsla::from(rgba(0x0000_0000))
    }

    pub fn card_shadows(&self) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                color: Hsla::from(self.shadow_card),
                offset: point(px(0.0), px(8.0)),
                blur_radius: px(22.0),
                spread_radius: px(-4.0),
                inset: false,
            },
            BoxShadow {
                color: Hsla::from(self.border_specular_top),
                offset: point(px(0.0), px(1.0)),
                blur_radius: px(0.0),
                spread_radius: px(0.0),
                inset: true,
            },
        ]
    }

    pub fn dock_shadows(&self) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                color: Hsla::from(self.shadow_dock),
                offset: point(px(0.0), px(14.0)),
                blur_radius: px(34.0),
                spread_radius: px(-4.0),
                inset: false,
            },
            BoxShadow {
                color: Hsla::from(self.border_dock_specular),
                offset: point(px(0.0), px(1.0)),
                blur_radius: px(0.0),
                spread_radius: px(0.0),
                inset: true,
            },
        ]
    }

    pub fn tooltip_shadows(&self) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                color: Hsla::from(self.shadow_tooltip),
                offset: point(px(0.0), px(14.0)),
                blur_radius: px(30.0),
                spread_radius: px(-4.0),
                inset: false,
            },
            BoxShadow {
                color: Hsla::from(self.border_specular_top),
                offset: point(px(0.0), px(1.0)),
                blur_radius: px(0.0),
                spread_radius: px(0.0),
                inset: true,
            },
        ]
    }

    pub fn accent_glow_shadow(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: Hsla::from(self.accent_glow),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(12.0),
            spread_radius: px(-1.0),
            inset: false,
        }]
    }

    pub fn active_card_shadows(&self) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                color: Hsla::from(self.accent_glow),
                offset: point(px(0.0), px(2.0)),
                blur_radius: px(14.0),
                spread_radius: px(-1.0),
                inset: false,
            },
            BoxShadow {
                color: Hsla::from(self.border_specular_top),
                offset: point(px(0.0), px(1.0)),
                blur_radius: px(0.0),
                spread_radius: px(0.0),
                inset: true,
            },
        ]
    }

    pub fn danger_glow_shadow(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: Hsla::from(self.danger_glow),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(12.0),
            spread_radius: px(-1.0),
            inset: false,
        }]
    }
}
