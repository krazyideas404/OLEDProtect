// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Modular GPUI 0.3.0 UI component library for StillGuard v3.0.

pub mod glass_card;
pub mod modal;
pub mod segmented;
pub mod slider;
pub mod titlebar;
pub mod toggle;
pub mod tooltip;

pub use glass_card::{glass_card, glass_section, running_pill, status_pill};
pub use modal::render_confirm_modal;
pub use segmented::render_segmented_bar;
pub use slider::{SliderTrackBounds, render_glass_slider};
pub use titlebar::render_titlebar;
pub use toggle::{render_checkbox, render_toggle_switch};
pub use tooltip::{HoverTooltipView, build_tooltip, build_tooltip_owned, info_badge};
