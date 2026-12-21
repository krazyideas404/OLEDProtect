// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// StillGuard v3.0 Pure #000000 OLED Black x Smoked WinUI 3 Mica-Glass x Apple Liquid Glass palette.
// ALL color & alpha literals in `src/ui/` live exclusively in this file.

use crate::config::UiMaterial;
use crate::ui::state::TabId;
use gpui::{BoxShadow, Hsla, Rgba, WindowBackgroundAppearance, point, px, rgba};

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub material: UiMaterial,

    // Window & shell surfaces
    pub bg_window: Rgba,
    pub bg_titlebar: Rgba,
    pub bg_rail: Rgba,
    pub bg_stage: Rgba,
    pub bg_card_top: Rgba,
    pub bg_card_bottom: Rgba,
    #[allow(dead_code)]
    pub bg_card_recessed: Rgba,
    pub bg_row_hover: Rgba,
    pub bg_control: Rgba,
    pub bg_control_hover: Rgba,
    pub bg_segment_track: Rgba,
    pub bg_segment_active: Rgba,
    pub bg_floating_dock_top: Rgba,
    pub bg_floating_dock_bottom: Rgba,
    pub bg_inspector: Rgba,
    pub bg_tooltip: Rgba,
    pub bg_modal_scrim: Rgba,
    #[allow(dead_code)]
    pub bg_bottom_fade_start: Rgba,
    #[allow(dead_code)]
    pub bg_bottom_fade_end: Rgba,

    // Specular & hairline borders
    pub border_hairline: Rgba,
    pub border_subtle: Rgba,
    pub border_strong: Rgba,
    pub border_specular_top: Rgba,
    pub border_dock_specular: Rgba,
    pub border_focus: Rgba,

    // Typography
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_tertiary: Rgba,
    pub text_on_accent: Rgba,
    pub text_white: Rgba,

    // Semantic OLED accents
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_teal: Rgba,
    pub accent_soft: Rgba,
    pub accent_border: Rgba,
    pub accent_glow: Rgba,

    pub info: Rgba,
    pub info_soft: Rgba,
    pub info_border: Rgba,

    pub success: Rgba,
    pub success_soft: Rgba,
    pub success_border: Rgba,

    pub warning: Rgba,
    pub warning_soft: Rgba,
    pub warning_border: Rgba,

    pub danger: Rgba,
    pub danger_hover: Rgba,
    pub danger_text: Rgba,
    pub danger_soft: Rgba,
    pub danger_border: Rgba,

    // Toggle & slider specifics
    pub toggle_off_track: Rgba,
    pub toggle_off_border: Rgba,
    pub toggle_off_knob: Rgba,
    pub slider_track: Rgba,
    pub slider_thumb_ring: Rgba,

    // Shadow colors
    pub shadow_card: Rgba,
    pub shadow_dock: Rgba,
    pub shadow_tooltip: Rgba,
}

impl ThemePalette {
    pub fn for_material(material: UiMaterial, transparency_supported: bool) -> Self {
        let effective = if transparency_supported {
            material
        } else {
            UiMaterial::Oled
        };

        let (
            bg_window,
            bg_rail,
            bg_stage,
            bg_card_top,
            bg_card_bottom,
            border_specular_top,
            shadow_card,
        ) = match effective {
            UiMaterial::Mica => (
                // Pure #000000 OLED dominance with whisper-soft smoked Win11 Mica translucency
                rgba(0x0000_00D6),
                rgba(0x0A0E_17A8),
                rgba(0x0000_00DB),
                rgba(0x161B_26AC),
                rgba(0x0A0D_13B8),
                rgba(0xFFFF_FF26),
                rgba(0x0000_005C),
            ),
            UiMaterial::Glass => (
                // Apple Liquid Glass frosted smoked obsidian over Win11 Blurred acrylic
                rgba(0x0204_08B8),
                rgba(0x0E13_1E9E),
                rgba(0x0305_0AC2),
                rgba(0x1A21_30A6),
                rgba(0x0C10_18B0),
                rgba(0xFFFF_FF30),
                rgba(0x0000_0066),
            ),
            UiMaterial::Oled => (
                // True 0-nit #000000 OLED Black
                rgba(0x0000_00FF),
                rgba(0x0507_0AFF),
                rgba(0x0000_00FF),
                rgba(0x0B0E_15FF),
                rgba(0x0709_0EFF),
                rgba(0xFFFF_FF18),
                rgba(0x0000_0038),
            ),
        };

        Self {
            material,
            bg_window,
            bg_titlebar: rgba(0x0000_0000),
            bg_rail,
            bg_stage,
            bg_card_top,
            bg_card_bottom,
            bg_card_recessed: rgba(0x0000_0073),
            bg_row_hover: rgba(0xFFFF_FF0D),
            bg_control: rgba(0xFFFF_FF0F),
            bg_control_hover: rgba(0xFFFF_FF1C),
            bg_segment_track: rgba(0x0000_00A6),
            bg_segment_active: rgba(0xFFFF_FF20),
            // High-opacity smoked obsidian for floating Cider dock (prevents text bleed-through in GPUI)
            bg_floating_dock_top: rgba(0x1419_24ED),
            bg_floating_dock_bottom: rgba(0x080B_10F2),
            bg_inspector: rgba(0x0406_0AE0),
            bg_tooltip: rgba(0x0B0F_18F5),
            bg_modal_scrim: rgba(0x0000_00B3),
            bg_bottom_fade_start: rgba(0x0000_0000),
            bg_bottom_fade_end: rgba(0x0000_00EB),

            border_hairline: rgba(0xFFFF_FF16),
            border_subtle: rgba(0xFFFF_FF0E),
            border_strong: rgba(0xFFFF_FF26),
            border_specular_top,
            border_dock_specular: rgba(0xFFFF_FF38),
            border_focus: rgba(0x20E3_A2FF),

            text_primary: rgba(0xF4F7_FAFF),
            text_secondary: rgba(0xA3B1_C6FF),
            text_tertiary: rgba(0x7B8B_A1FF),
            text_on_accent: rgba(0x0412_0DFF),
            text_white: rgba(0xFFFF_FFFF),

            accent: rgba(0x20E3_A2FF),
            accent_hover: rgba(0x45F0_B7FF),
            accent_teal: rgba(0x14B8_A6FF),
            accent_soft: rgba(0x20E3_A224),
            accent_border: rgba(0x20E3_A266),
            accent_glow: rgba(0x20E3_A245),

            info: rgba(0x38BD_F8FF),
            info_soft: rgba(0x38BD_F81E),
            info_border: rgba(0x38BD_F848),

            success: rgba(0x34D3_99FF),
            success_soft: rgba(0x34D3_9922),
            success_border: rgba(0x34D3_994D),

            warning: rgba(0xFBBF_24FF),
            warning_soft: rgba(0xFBBF_2422),
            warning_border: rgba(0xFBBF_2459),

            danger: rgba(0xE11D_48FF),
            danger_hover: rgba(0xF43F_5EFF),
            danger_text: rgba(0xFB71_85FF),
            danger_soft: rgba(0xF43F_5E24),
            danger_border: rgba(0xF43F_5E59),

            toggle_off_track: rgba(0x0000_008C),
            toggle_off_border: rgba(0xFFFF_FF3D),
            toggle_off_knob: rgba(0xD4DE_E9FF),
            slider_track: rgba(0xFFFF_FF1F),
            slider_thumb_ring: rgba(0xF4F7_FAFF),

            shadow_card,
            shadow_dock: rgba(0x0000_00AD),
            shadow_tooltip: rgba(0x0000_00C4),
        }
    }

    pub fn backdrop_appearance(
        material: UiMaterial,
        win11_mica_supported: bool,
        transparency_enabled: bool,
    ) -> WindowBackgroundAppearance {
        if !transparency_enabled {
            return WindowBackgroundAppearance::Opaque;
        }
        match material {
            UiMaterial::Mica => {
                if win11_mica_supported {
                    WindowBackgroundAppearance::MicaAltBackdrop
                } else {
                    WindowBackgroundAppearance::Blurred
                }
            }
            UiMaterial::Glass => WindowBackgroundAppearance::Blurred,
            UiMaterial::Oled => WindowBackgroundAppearance::Opaque,
        }
    }

    pub fn page_glow(&self, tab: TabId, is_search: bool) -> Hsla {
        let base = if is_search {
            rgba(0x38BD_F81E)
        } else if self.material == UiMaterial::Oled {
            match tab {
                TabId::Protection => rgba(0x20E3_A210),
                TabId::Exemptions => rgba(0x38BD_F810),
                TabId::AppsMedia => rgba(0x818C_F810),
                TabId::SystemLive => rgba(0x34D3_9910),
            }
        } else {
            match tab {
                TabId::Protection => rgba(0x20E3_A220),
                TabId::Exemptions => rgba(0x38BD_F81D),
                TabId::AppsMedia => rgba(0x818C_F820),
                TabId::SystemLive => rgba(0x34D3_991E),
            }
        };
        Hsla::from(base)
    }

    pub fn hero_tint(&self, paused_or_exempt: bool) -> Hsla {
        if paused_or_exempt {
            Hsla::from(rgba(0xFBBF_241A))
        } else {
            Hsla::from(rgba(0x20E3_A21B))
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
                blur_radius: px(24.0),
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
                blur_radius: px(36.0),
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
                blur_radius: px(32.0),
                spread_radius: px(-4.0),
                inset: false,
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
}
