// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect v4.1 Pure #000000 OLED Black Theme Palette.
// SINGLE SOURCE OF TRUTH for all colors, shadows, and specular rims (zero raw hex outside this file).
// Engineered specifically for OLED panels: #000000 true-off void canvas, whisper-subtle obsidian
// surfaces (#08080A / #0D0D10), ultra-thin hairlines, and calm desaturated semantic accents.

use gpui::{BoxShadow, Hsla, Rgba, WindowBackgroundAppearance, point, px, rgba};

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    // Pure #000000 OLED Void & Whisper-Subtle Obsidian Surfaces
    pub bg_window: Rgba,
    pub bg_titlebar: Rgba,
    pub bg_rail: Rgba,
    pub bg_stage: Rgba,
    pub bg_surface: Rgba,
    pub bg_surface_raised: Rgba,
    pub bg_menu: Rgba,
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

    // Ultra-Thin Hairlines & Specular Dividers
    pub border_whisper: Rgba,
    pub divider: Rgba,
    pub border_hairline: Rgba,
    pub border_subtle: Rgba,
    pub border_strong: Rgba,
    pub border_specular_top: Rgba,
    pub border_dock_specular: Rgba,
    pub border_focus: Rgba,
    pub step_connector_done: Rgba,

    // Burn-in-Safe Neutral High-Contrast OLED Typography
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_tertiary: Rgba,
    pub text_disabled: Rgba,
    pub text_on_accent: Rgba,
    pub text_white: Rgba,

    // Calm Desaturated Jade-Emerald Primary Accent
    pub accent: Rgba,
    pub accent_teal: Rgba,
    pub accent_hover: Rgba,
    pub accent_soft: Rgba,
    pub accent_border: Rgba,
    pub accent_glow: Rgba,

    // Calm Semantic Status & Quiet Portable Tokens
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

    /// True `#000000` OLED Black palette tuned for ultra-low Average Picture Level (APL),
    /// calm neutral obsidian surfaces, and zero neon glare.
    pub fn oled() -> Self {
        Self {
            bg_window: rgba(0x0000_00FF),
            bg_titlebar: rgba(0x0000_00FF),
            bg_rail: rgba(0x0303_04FF),
            bg_stage: rgba(0x0000_00FF),
            bg_surface: rgba(0x0808_0AFF),
            bg_surface_raised: rgba(0x0D0D_10FF),
            bg_menu: rgba(0x0B0B_0EFF),
            bg_card_top: rgba(0x0909_0BFF),
            bg_card_bottom: rgba(0x0707_09FF),
            bg_card_recessed: rgba(0x0404_06FF),
            bg_row_hover: rgba(0xFFFF_FF07),
            bg_control: rgba(0xFFFF_FF09),
            bg_control_hover: rgba(0xFFFF_FF13),
            bg_control_disabled: rgba(0xFFFF_FF04),
            bg_floating_dock_top: rgba(0x0B0B_0EF4),
            bg_floating_dock_bottom: rgba(0x0707_09F8),
            bg_inspector: rgba(0x0000_00FF),
            bg_tooltip_top: rgba(0x1111_15F8),
            bg_tooltip_bottom: rgba(0x0909_0CFB),
            bg_modal_scrim: rgba(0x0000_00D6),

            border_whisper: rgba(0xFFFF_FF0B),
            divider: rgba(0xFFFF_FF0E),
            border_hairline: rgba(0xFFFF_FF10),
            border_subtle: rgba(0xFFFF_FF15),
            border_strong: rgba(0xFFFF_FF24),
            border_specular_top: rgba(0xFFFF_FF0F),
            border_dock_specular: rgba(0xFFFF_FF19),
            border_focus: rgba(0x34C7_9988),
            step_connector_done: rgba(0x34C7_994D),

            text_primary: rgba(0xEAEC_EFFF),
            text_secondary: rgba(0x8C91_9BFF),
            text_tertiary: rgba(0x585D_68FF),
            text_disabled: rgba(0x3D41_4AFF),
            text_on_accent: rgba(0x0412_0CFF),
            text_white: rgba(0xF5F6_F8FF),

            accent: rgba(0x2EC9_95FF),
            accent_teal: rgba(0x23A6_8AFF),
            accent_hover: rgba(0x3FD6_A4FF),
            accent_soft: rgba(0x2EC9_9513),
            accent_border: rgba(0x2EC9_9536),
            accent_glow: rgba(0x2EC9_951A),

            success: rgba(0x34C7_96FF),
            success_soft: rgba(0x34C7_9612),
            success_border: rgba(0x34C7_9634),
            warning: rgba(0xDFA0_3DFF),
            warning_soft: rgba(0xDFA0_3D12),
            warning_border: rgba(0xDFA0_3D36),
            danger: rgba(0xD938_55FF),
            danger_hover: rgba(0xEA4B_68FF),
            danger_soft: rgba(0xD938_5515),
            danger_border: rgba(0xE864_7B3A),
            danger_text: rgba(0xF096_A6FF),
            danger_glow: rgba(0xD938_5522),
            info: rgba(0x6FA8_D4FF),
            info_soft: rgba(0x6FA8_D411),
            info_border: rgba(0x6FA8_D42E),

            badge_portable_bg: rgba(0xFFFF_FF07),
            badge_portable_border: rgba(0xFFFF_FF16),
            badge_portable_text: rgba(0x9BA2_AEFF),

            toggle_off_track: rgba(0x1819_1DFF),
            toggle_off_knob: rgba(0x8C91_9BFF),
            slider_track: rgba(0x1718_1CFF),
            slider_thumb_ring: rgba(0x0D0D_10FF),
            shadow_card: rgba(0x0000_0094),
            shadow_dock: rgba(0x0000_00DB),
            shadow_tooltip: rgba(0x0000_00E2),
        }
    }

    /// Subtle OLED-safe top ambient gradient tint for wizard hero headers.
    pub fn wizard_hero_tint(&self, destructive: bool) -> Hsla {
        if destructive {
            Hsla::from(rgba(0xD938_5511))
        } else {
            Hsla::from(rgba(0x2EC9_950D))
        }
    }

    pub fn transparent(&self) -> Hsla {
        Hsla::from(rgba(0x0000_0000))
    }

    pub fn card_shadows(&self) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                color: Hsla::from(self.shadow_card),
                offset: point(px(0.0), px(6.0)),
                blur_radius: px(18.0),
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

    pub fn menu_shadows(&self) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                color: Hsla::from(self.shadow_dock),
                offset: point(px(0.0), px(16.0)),
                blur_radius: px(40.0),
                spread_radius: px(-6.0),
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

    pub fn dock_shadows(&self) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                color: Hsla::from(self.shadow_dock),
                offset: point(px(0.0), px(12.0)),
                blur_radius: px(30.0),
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
                offset: point(px(0.0), px(12.0)),
                blur_radius: px(28.0),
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
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(8.0),
            spread_radius: px(-2.0),
            inset: false,
        }]
    }

    pub fn active_card_shadows(&self) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                color: Hsla::from(self.accent_glow),
                offset: point(px(0.0), px(2.0)),
                blur_radius: px(10.0),
                spread_radius: px(-2.0),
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
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(8.0),
            spread_radius: px(-2.0),
            inset: false,
        }]
    }
}
