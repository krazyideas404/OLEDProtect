// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Pure-black OLED color palette fusing Apple Music's desktop layout with
// Discord & Spotify's dark surface hierarchy and vibrant emerald-teal accents.

use gpui::{Hsla, Rgba, rgb, rgba};

pub const PURE_BLACK: u32 = 0x000000;
pub const SIDEBAR_BG: u32 = 0x0D0F14;
pub const STAGE_BG: u32 = 0x0C0E13;
pub const SURFACE: u32 = 0x141821;
pub const SURFACE_HOVER: u32 = 0x1C2230;
pub const SURFACE_ELEVATED: u32 = 0x1B212E;
pub const SEGMENT_TRACK: u32 = 0x10141C;
pub const SEGMENT_ACTIVE: u32 = 0x252E41;
pub const HOVER: u32 = 0x262F42;

pub const BORDER: u32 = 0x222938;
pub const BORDER_SUBTLE: u32 = 0x1B212F;
pub const BORDER_HIGHLIGHT: u32 = 0x303A4F;

// Primary OLED emerald-teal (Spotify energy + StillGuard identity)
pub const ACCENT: u32 = 0x1DD89C;
pub const ACCENT_HOVER: u32 = 0x34E8AE;
pub const ACCENT_DARK: u32 = 0x10A878;
pub const ACCENT_SOFT: u32 = 0x102B25;

// Secondary Discord Blurple for info badges & subtle search page tags
pub const BLURPLE: u32 = 0x7289DA;
pub const BLURPLE_SOFT: u32 = 0x191D36;

pub const TEXT_PRIMARY: u32 = 0xF1F5F9;
pub const TEXT_SECONDARY: u32 = 0x9AA7BA;
pub const TEXT_MUTED: u32 = 0x64748B;

pub const SUCCESS: u32 = 0x22C55E;
pub const SUCCESS_SOFT: u32 = 0x112B1D;
pub const WARNING: u32 = 0xF59E0B;
pub const WARNING_SOFT: u32 = 0x2F230E;
pub const DANGER: u32 = 0xF43F5E;
pub const DANGER_SOFT: u32 = 0x33151E;

pub const PAGE_HEADER_GLOWS: [u32; 7] = [
    0x0D2923, // 0: Protection & Timer (OLED emerald-teal)
    0x151934, // 1: Smart Exemptions (Discord indigo)
    0x0E222E, // 2: App Rules (Deep cyan-slate)
    0x221530, // 3: Media & Browsers (Apple Music plum)
    0x151C2A, // 4: System & Startup (Graphite blue)
    0x0D271D, // 5: Live Diagnostics (Live pulse green)
    0x161B30, // 6: Global Search Results
];

pub fn c(hex: u32) -> Rgba {
    rgb(hex)
}

pub fn ca(hex_rgba: u32) -> Rgba {
    rgba(hex_rgba)
}

pub fn hsla(hex: u32) -> Hsla {
    rgb(hex).into()
}
