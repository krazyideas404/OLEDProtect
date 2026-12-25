// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Bespoke GPU-antialiased vector UI icons built on a 24x24 optical grid using GPUI PathBuilder
// (round caps, round joins, crisp at 14px-20px, zero emoji or font fallback artifacts).

use crate::state::TabId;
use crate::tokens;
use gpui::{
    AnyElement, Hsla, Image, ImageFormat, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point,
    Rgba, StrokeOptions, Window, canvas, div, img, point, prelude::*, px,
};
use std::f32::consts::PI;
use std::sync::{Arc, OnceLock};

static BRAND_LOGO_IMAGE: OnceLock<Arc<Image>> = OnceLock::new();

/// Renders the embedded Cobalt Black Hole transparent PNG logo at the requested logical pixel size.
pub fn brand_logo(size: f32) -> AnyElement {
    let image = Arc::clone(BRAND_LOGO_IMAGE.get_or_init(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../../assets/logo_48.png").to_vec(),
        ))
    }));
    img(image)
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .into_any_element()
}

/// Catalog of all bespoke OLEDProtect vector icons designed on a 24x24 viewBox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Brand,
    Shield,
    Exemptions,
    AppsRules,
    Filters,
    Presets,
    Activity,
    Tag,
    Settings,
    Plus,
    Minus,
    Search,
    Refresh,
    Reset,
    Folder,
    Check,
    Close,
    SidebarOpen,
    SidebarClose,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    ChevronDown,
    Play,
    Pause,
    Sweep,
}

/// 24x24 viewBox mapper translating icon coordinates into window pixel space.
struct IconGrid {
    origin: Point<Pixels>,
    scale: f32,
}

impl IconGrid {
    fn new(origin: Point<Pixels>, size: f32) -> Self {
        Self {
            origin,
            scale: size / 24.0,
        }
    }

    #[inline]
    fn pt(&self, x: f32, y: f32) -> Point<Pixels> {
        point(
            self.origin.x + px(x * self.scale),
            self.origin.y + px(y * self.scale),
        )
    }

    /// Optically compensated stroke width so 14px-20px icons stay razor-sharp without muddiness.
    #[inline]
    fn stroke(&self, weight_24: f32) -> f32 {
        (weight_24 * self.scale).clamp(1.25, 2.0)
    }

    fn stroke_builder(&self, weight_24: f32) -> PathBuilder {
        let w = self.stroke(weight_24);
        PathBuilder::stroke(px(w)).with_style(PathStyle::Stroke(StrokeOptions {
            line_width: w,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            miter_limit: 4.0,
        }))
    }

    fn add_circle(&self, pb: &mut PathBuilder, cx: f32, cy: f32, r: f32) {
        // 4-segment cubic Bezier circle approximation (kappa = 4*(sqrt(2)-1)/3).
        const K: f32 = 0.552_285;
        let kr = r * K;
        pb.move_to(self.pt(cx, cy - r));
        pb.cubic_bezier_to(
            self.pt(cx + r, cy),
            self.pt(cx + kr, cy - r),
            self.pt(cx + r, cy - kr),
        );
        pb.cubic_bezier_to(
            self.pt(cx, cy + r),
            self.pt(cx + r, cy + kr),
            self.pt(cx + kr, cy + r),
        );
        pb.cubic_bezier_to(
            self.pt(cx - r, cy),
            self.pt(cx - kr, cy + r),
            self.pt(cx - r, cy + kr),
        );
        pb.cubic_bezier_to(
            self.pt(cx, cy - r),
            self.pt(cx - r, cy - kr),
            self.pt(cx - kr, cy - r),
        );
        pb.close();
    }

    fn add_rounded_rect(&self, pb: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let r = r.min(w * 0.5).min(h * 0.5);
        pb.move_to(self.pt(x + r, y));
        pb.line_to(self.pt(x + w - r, y));
        pb.curve_to(self.pt(x + w, y + r), self.pt(x + w, y));
        pb.line_to(self.pt(x + w, y + h - r));
        pb.curve_to(self.pt(x + w - r, y + h), self.pt(x + w, y + h));
        pb.line_to(self.pt(x + r, y + h));
        pb.curve_to(self.pt(x, y + h - r), self.pt(x, y + h));
        pb.line_to(self.pt(x, y + r));
        pb.curve_to(self.pt(x + r, y), self.pt(x, y));
        pb.close();
    }

    /// Adds an open circular arc sampled smoothly across cubic-free micro-chords (deterministic).
    fn add_arc(
        &self,
        pb: &mut PathBuilder,
        cx: f32,
        cy: f32,
        r: f32,
        start_deg: f32,
        end_deg: f32,
    ) {
        let steps = 20usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let rad = (start_deg + (end_deg - start_deg) * t) * (PI / 180.0);
            let p = self.pt(cx + r * rad.cos(), cy + r * rad.sin());
            if i == 0 {
                pb.move_to(p);
            } else {
                pb.line_to(p);
            }
        }
    }
}

fn paint_pb(window: &mut Window, pb: PathBuilder, color: Hsla) {
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn paint_icon(kind: IconKind, grid: &IconGrid, color: Hsla, window: &mut Window) {
    match kind {
        IconKind::Brand | IconKind::Shield => {
            // Crisp architectural OLED shield silhouette with gentle tapered base
            let mut pb = grid.stroke_builder(1.85);
            pb.move_to(grid.pt(12.0, 2.8));
            pb.line_to(grid.pt(19.2, 5.6));
            pb.line_to(grid.pt(19.2, 11.4));
            pb.cubic_bezier_to(
                grid.pt(12.0, 21.0),
                grid.pt(19.2, 16.4),
                grid.pt(15.7, 19.6),
            );
            pb.cubic_bezier_to(grid.pt(4.8, 11.4), grid.pt(8.3, 19.6), grid.pt(4.8, 16.4));
            pb.line_to(grid.pt(4.8, 5.6));
            pb.close();
            paint_pb(window, pb, color);

            // Subtle inner guard aperture (concentric core mark for OLED panel protection)
            if kind == IconKind::Brand {
                let mut core = PathBuilder::fill();
                grid.add_circle(&mut core, 12.0, 11.4, 2.3);
                paint_pb(window, core, color);
            } else {
                let mut core = grid.stroke_builder(1.75);
                core.move_to(grid.pt(9.3, 11.6));
                core.line_to(grid.pt(11.2, 13.5));
                core.line_to(grid.pt(15.0, 9.5));
                paint_pb(window, core, color);
            }
        }
        IconKind::Exemptions => {
            // Pause-Guard: crisp outer circle + two optically centered vertical pause bars
            let mut pb = grid.stroke_builder(1.8);
            grid.add_circle(&mut pb, 12.0, 12.0, 8.8);
            pb.move_to(grid.pt(9.8, 8.8));
            pb.line_to(grid.pt(9.8, 15.2));
            pb.move_to(grid.pt(14.2, 8.8));
            pb.line_to(grid.pt(14.2, 15.2));
            paint_pb(window, pb, color);
        }
        IconKind::AppsRules => {
            // Balanced 2x2 geometric rounded-tile layout (crisp matching stroke weights)
            let mut pb = grid.stroke_builder(1.8);
            grid.add_rounded_rect(&mut pb, 3.6, 3.6, 7.0, 7.0, 2.0);
            grid.add_rounded_rect(&mut pb, 13.4, 3.6, 7.0, 7.0, 2.0);
            grid.add_rounded_rect(&mut pb, 3.6, 13.4, 7.0, 7.0, 2.0);
            grid.add_rounded_rect(&mut pb, 13.4, 13.4, 7.0, 7.0, 2.0);
            paint_pb(window, pb, color);
        }
        IconKind::Filters => {
            // Crisp minimal funnel silhouette matching 24x24 optical stroke weight
            let mut pb = grid.stroke_builder(1.8);
            pb.move_to(grid.pt(3.5, 4.5));
            pb.line_to(grid.pt(20.5, 4.5));
            pb.line_to(grid.pt(14.0, 12.2));
            pb.line_to(grid.pt(14.0, 18.8));
            pb.line_to(grid.pt(10.0, 20.4));
            pb.line_to(grid.pt(10.0, 12.2));
            pb.close();
            paint_pb(window, pb, color);
        }
        IconKind::Presets => {
            // Crisp stacked diamond layers icon
            let mut pb = grid.stroke_builder(1.8);
            pb.move_to(grid.pt(12.0, 3.4));
            pb.line_to(grid.pt(20.6, 7.8));
            pb.line_to(grid.pt(12.0, 12.2));
            pb.line_to(grid.pt(3.4, 7.8));
            pb.close();
            pb.move_to(grid.pt(3.4, 12.2));
            pb.line_to(grid.pt(12.0, 16.6));
            pb.line_to(grid.pt(20.6, 12.2));
            pb.move_to(grid.pt(3.4, 16.2));
            pb.line_to(grid.pt(12.0, 20.6));
            pb.line_to(grid.pt(20.6, 16.2));
            paint_pb(window, pb, color);
        }
        IconKind::Tag => {
            // Minimal category tag glyph
            let mut pb = grid.stroke_builder(1.8);
            pb.move_to(grid.pt(4.0, 4.0));
            pb.line_to(grid.pt(11.6, 4.0));
            pb.line_to(grid.pt(20.0, 12.4));
            pb.line_to(grid.pt(12.4, 20.0));
            pb.line_to(grid.pt(4.0, 11.6));
            pb.close();
            grid.add_circle(&mut pb, 8.2, 8.2, 1.3);
            paint_pb(window, pb, color);
        }
        IconKind::Activity => {
            // Sleek live telemetry pulse wave
            let mut pb = grid.stroke_builder(1.85);
            pb.move_to(grid.pt(2.6, 12.5));
            pb.line_to(grid.pt(6.4, 12.5));
            pb.line_to(grid.pt(9.3, 5.4));
            pb.line_to(grid.pt(14.6, 18.6));
            pb.line_to(grid.pt(17.5, 12.5));
            pb.line_to(grid.pt(21.4, 12.5));
            paint_pb(window, pb, color);
        }
        IconKind::Settings => {
            // Precision minimal 8-spoke geometric gear with clean center aperture
            let mut pb = grid.stroke_builder(1.8);
            grid.add_circle(&mut pb, 12.0, 12.0, 3.2);
            grid.add_circle(&mut pb, 12.0, 12.0, 6.7);
            for i in 0..8 {
                let rad = (i as f32) * (PI / 4.0);
                let (c, s) = (rad.cos(), rad.sin());
                pb.move_to(grid.pt(12.0 + 7.1 * c, 12.0 + 7.1 * s));
                pb.line_to(grid.pt(12.0 + 9.4 * c, 12.0 + 9.4 * s));
            }
            paint_pb(window, pb, color);
        }
        IconKind::Plus => {
            let mut pb = grid.stroke_builder(2.0);
            pb.move_to(grid.pt(12.0, 5.5));
            pb.line_to(grid.pt(12.0, 18.5));
            pb.move_to(grid.pt(5.5, 12.0));
            pb.line_to(grid.pt(18.5, 12.0));
            paint_pb(window, pb, color);
        }
        IconKind::Minus => {
            let mut pb = grid.stroke_builder(2.0);
            pb.move_to(grid.pt(5.5, 12.0));
            pb.line_to(grid.pt(18.5, 12.0));
            paint_pb(window, pb, color);
        }
        IconKind::Search => {
            let mut pb = grid.stroke_builder(1.85);
            grid.add_circle(&mut pb, 10.6, 10.6, 6.2);
            pb.move_to(grid.pt(15.2, 15.2));
            pb.line_to(grid.pt(19.8, 19.8));
            paint_pb(window, pb, color);
        }
        IconKind::Refresh => {
            let mut pb = grid.stroke_builder(1.85);
            grid.add_arc(&mut pb, 12.0, 12.0, 7.6, -42.0, 265.0);
            // Arrowhead at top-right (-42 deg)
            pb.move_to(grid.pt(17.7, 3.6));
            pb.line_to(grid.pt(17.7, 7.4));
            pb.line_to(grid.pt(13.9, 7.4));
            paint_pb(window, pb, color);
        }
        IconKind::Reset => {
            let mut pb = grid.stroke_builder(1.85);
            grid.add_arc(&mut pb, 12.0, 12.0, 7.6, -138.0, 165.0);
            // Counter-clockwise arrowhead at top-left
            pb.move_to(grid.pt(6.3, 3.6));
            pb.line_to(grid.pt(6.3, 7.4));
            pb.line_to(grid.pt(10.1, 7.4));
            paint_pb(window, pb, color);
        }
        IconKind::Folder => {
            let mut pb = grid.stroke_builder(1.8);
            pb.move_to(grid.pt(3.5, 6.8));
            pb.curve_to(grid.pt(5.3, 5.0), grid.pt(3.5, 5.0));
            pb.line_to(grid.pt(9.3, 5.0));
            pb.line_to(grid.pt(11.3, 7.4));
            pb.line_to(grid.pt(18.7, 7.4));
            pb.curve_to(grid.pt(20.5, 9.2), grid.pt(20.5, 7.4));
            pb.line_to(grid.pt(20.5, 17.2));
            pb.curve_to(grid.pt(18.7, 19.0), grid.pt(20.5, 19.0));
            pb.line_to(grid.pt(5.3, 19.0));
            pb.curve_to(grid.pt(3.5, 17.2), grid.pt(3.5, 19.0));
            pb.close();
            paint_pb(window, pb, color);
        }
        IconKind::Check => {
            let mut pb = grid.stroke_builder(2.1);
            pb.move_to(grid.pt(5.2, 12.4));
            pb.line_to(grid.pt(9.8, 17.0));
            pb.line_to(grid.pt(18.8, 7.2));
            paint_pb(window, pb, color);
        }
        IconKind::Close => {
            let mut pb = grid.stroke_builder(1.9);
            pb.move_to(grid.pt(6.5, 6.5));
            pb.line_to(grid.pt(17.5, 17.5));
            pb.move_to(grid.pt(17.5, 6.5));
            pb.line_to(grid.pt(6.5, 17.5));
            paint_pb(window, pb, color);
        }
        IconKind::SidebarOpen | IconKind::SidebarClose => {
            let mut pb = grid.stroke_builder(1.75);
            grid.add_rounded_rect(&mut pb, 3.2, 4.2, 17.6, 15.6, 2.6);
            pb.move_to(grid.pt(9.2, 4.4));
            pb.line_to(grid.pt(9.2, 19.6));
            if kind == IconKind::SidebarClose {
                // Left chevron inside right pane indicating collapse
                pb.move_to(grid.pt(15.6, 9.8));
                pb.line_to(grid.pt(13.2, 12.0));
                pb.line_to(grid.pt(15.6, 14.2));
            } else {
                // Right chevron inside right pane indicating expand
                pb.move_to(grid.pt(13.6, 9.8));
                pb.line_to(grid.pt(16.0, 12.0));
                pb.line_to(grid.pt(13.6, 14.2));
            }
            paint_pb(window, pb, color);
        }
        IconKind::ChevronLeft => {
            let mut pb = grid.stroke_builder(2.0);
            pb.move_to(grid.pt(14.8, 6.5));
            pb.line_to(grid.pt(9.2, 12.0));
            pb.line_to(grid.pt(14.8, 17.5));
            paint_pb(window, pb, color);
        }
        IconKind::ChevronRight => {
            let mut pb = grid.stroke_builder(2.0);
            pb.move_to(grid.pt(9.2, 6.5));
            pb.line_to(grid.pt(14.8, 12.0));
            pb.line_to(grid.pt(9.2, 17.5));
            paint_pb(window, pb, color);
        }
        IconKind::ChevronUp => {
            let mut pb = grid.stroke_builder(2.0);
            pb.move_to(grid.pt(6.5, 14.8));
            pb.line_to(grid.pt(12.0, 9.2));
            pb.line_to(grid.pt(17.5, 14.8));
            paint_pb(window, pb, color);
        }
        IconKind::ChevronDown => {
            let mut pb = grid.stroke_builder(2.0);
            pb.move_to(grid.pt(6.5, 9.2));
            pb.line_to(grid.pt(12.0, 14.8));
            pb.line_to(grid.pt(17.5, 9.2));
            paint_pb(window, pb, color);
        }
        IconKind::Play => {
            let mut pb = PathBuilder::fill();
            pb.move_to(grid.pt(8.0, 5.8));
            pb.line_to(grid.pt(18.6, 12.0));
            pb.line_to(grid.pt(8.0, 18.2));
            pb.close();
            paint_pb(window, pb, color);
        }
        IconKind::Pause => {
            let mut pb = grid.stroke_builder(2.6);
            pb.move_to(grid.pt(8.8, 6.2));
            pb.line_to(grid.pt(8.8, 17.8));
            pb.move_to(grid.pt(15.2, 6.2));
            pb.line_to(grid.pt(15.2, 17.8));
            paint_pb(window, pb, color);
        }
        IconKind::Sweep => {
            // Clean minimize-to-tray vector: downward chevron above crisp horizontal tray bar
            let mut pb = grid.stroke_builder(2.0);
            pb.move_to(grid.pt(7.8, 9.2));
            pb.line_to(grid.pt(12.0, 13.4));
            pb.line_to(grid.pt(16.2, 9.2));
            pb.move_to(grid.pt(5.5, 17.6));
            pb.line_to(grid.pt(18.5, 17.6));
            paint_pb(window, pb, color);
        }
    }
}

/// Renders any bespoke vector icon at the requested logical pixel size.
pub fn icon(kind: IconKind, size: f32, color: Rgba) -> AnyElement {
    let hsla = Hsla::from(color);
    div()
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, _| {
                    let grid = IconGrid::new(bounds.origin, size);
                    paint_icon(kind, &grid, hsla, window);
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Brand OLED Shield emblem for titlebars and wizard headers.
pub fn brand_emblem(accent: Rgba, accent_soft: Rgba, accent_border: Rgba) -> AnyElement {
    div()
        .w(px(20.0))
        .h(px(20.0))
        .rounded(px(6.0))
        .bg(accent_soft)
        .border_1()
        .border_color(accent_border)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .child(icon(IconKind::Brand, 14.0, accent))
        .into_any_element()
}

/// Crisp geometric Minimize caption glyph (1.25px horizontal stroke).
pub fn caption_minimize(color: Rgba) -> AnyElement {
    div()
        .w(px(10.0))
        .h(px(1.25))
        .rounded_full()
        .bg(color)
        .into_any_element()
}

/// Crisp geometric Maximize / Restore caption glyph.
pub fn caption_maximize(maximized: bool, color: Rgba) -> AnyElement {
    if maximized {
        div()
            .relative()
            .w(px(10.0))
            .h(px(10.0))
            .child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .right(px(0.0))
                    .w(px(7.5))
                    .h(px(7.5))
                    .rounded(px(1.5))
                    .border_1()
                    .border_color(color),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(0.0))
                    .left(px(0.0))
                    .w(px(7.5))
                    .h(px(7.5))
                    .rounded(px(1.5))
                    .border_1()
                    .border_color(color),
            )
            .into_any_element()
    } else {
        div()
            .w(px(9.5))
            .h(px(9.5))
            .rounded(px(1.5))
            .border_1()
            .border_color(color)
            .into_any_element()
    }
}

/// Crisp vector Pause or Play glyph (zero Unicode font fallback).
pub fn pause_or_play_icon(is_paused: bool, color: Rgba) -> AnyElement {
    icon(
        if is_paused {
            IconKind::Play
        } else {
            IconKind::Pause
        },
        14.0,
        color,
    )
}

/// Crisp vector OLED Desktop Sweep icon.
pub fn sweep_icon(color: Rgba) -> AnyElement {
    icon(IconKind::Sweep, 14.0, color)
}

/// Maps a primary Settings tab to its bespoke vector icon kind.
fn tab_icon_kind(tab: TabId) -> IconKind {
    match tab {
        TabId::Protection => IconKind::Shield,
        TabId::Exemptions => IconKind::Exemptions,
        TabId::AppsRules => IconKind::AppsRules,
        TabId::Filters => IconKind::Filters,
        TabId::Presets => IconKind::Presets,
        TabId::LiveActivity => IconKind::Activity,
    }
}

/// Crisp vector icon for each of the 6 Settings tabs (default 18px).
pub fn tab_icon(tab: TabId, color: Rgba) -> AnyElement {
    tab_icon_sized(tab, tokens::ICON_MD, color)
}

/// Sized vector icon for Settings tabs (e.g., 16px expanded, 20px collapsed).
pub fn tab_icon_sized(tab: TabId, size: f32, color: Rgba) -> AnyElement {
    icon(tab_icon_kind(tab), size, color)
}

/// Convenience index-based wrapper delegating to `tab_icon`.
pub fn nav_icon(idx: usize, color: Rgba) -> AnyElement {
    let tab = match idx {
        0 => TabId::Protection,
        1 => TabId::Exemptions,
        2 => TabId::AppsRules,
        3 => TabId::Filters,
        4 => TabId::Presets,
        _ => TabId::LiveActivity,
    };
    tab_icon(tab, color)
}

// ── 16px Convenience Icon Helpers ───────────────────────────────────────────

pub fn icon_brand(color: Rgba) -> AnyElement {
    icon(IconKind::Brand, tokens::ICON_SM, color)
}

pub fn icon_shield(color: Rgba) -> AnyElement {
    icon(IconKind::Shield, tokens::ICON_SM, color)
}

pub fn icon_exemptions(color: Rgba) -> AnyElement {
    icon(IconKind::Exemptions, tokens::ICON_SM, color)
}

pub fn icon_apps_rules(color: Rgba) -> AnyElement {
    icon(IconKind::AppsRules, tokens::ICON_SM, color)
}

pub fn icon_diagnostics(color: Rgba) -> AnyElement {
    icon(IconKind::Activity, tokens::ICON_SM, color)
}

pub fn icon_activity(color: Rgba) -> AnyElement {
    icon(IconKind::Activity, tokens::ICON_SM, color)
}

pub fn icon_settings(color: Rgba) -> AnyElement {
    icon(IconKind::Settings, tokens::ICON_SM, color)
}

pub fn icon_plus(color: Rgba) -> AnyElement {
    icon(IconKind::Plus, tokens::ICON_SM, color)
}

pub fn icon_minus(color: Rgba) -> AnyElement {
    icon(IconKind::Minus, tokens::ICON_SM, color)
}

pub fn icon_search(color: Rgba) -> AnyElement {
    icon(IconKind::Search, tokens::ICON_SM, color)
}

pub fn icon_refresh(color: Rgba) -> AnyElement {
    icon(IconKind::Refresh, tokens::ICON_SM, color)
}

pub fn icon_reset(color: Rgba) -> AnyElement {
    icon(IconKind::Reset, tokens::ICON_SM, color)
}

pub fn icon_folder(color: Rgba) -> AnyElement {
    icon(IconKind::Folder, tokens::ICON_SM, color)
}

pub fn icon_check(color: Rgba) -> AnyElement {
    icon(IconKind::Check, tokens::ICON_SM, color)
}

pub fn icon_close(color: Rgba) -> AnyElement {
    icon(IconKind::Close, tokens::ICON_SM, color)
}

pub fn icon_sidebar_toggle(expanded: bool, color: Rgba) -> AnyElement {
    icon(
        if expanded {
            IconKind::SidebarClose
        } else {
            IconKind::SidebarOpen
        },
        tokens::ICON_SM,
        color,
    )
}
