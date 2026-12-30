// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// GPUI 0.3.0 window bootstrap for the NVIDIA-inspired OLEDProtect Setup & Uninstall Wizard.

pub mod wizard;

use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;

/// Launches the interactive Pure #000000 OLED Setup or Uninstall Wizard window (`640x460`).
pub fn launch_setup_window(embedded_payload: &'static [u8], force_uninstall: bool) {
    let window_title = if force_uninstall {
        "OLEDProtect Uninstall"
    } else {
        "OLEDProtect Setup"
    };

    application().run(move |cx: &mut App| {
        crate::register_embedded_fonts(cx);

        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(
            None,
            size(px(tokens::SETUP_WIN_W), px(tokens::SETUP_WIN_H)),
            cx,
        );

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(
                    px(tokens::SETUP_WIN_MIN_W),
                    px(tokens::SETUP_WIN_MIN_H),
                )),
                window_background: ThemePalette::window_background(),
                focus: true,
                show: true,
                titlebar: Some(TitlebarOptions {
                    title: Some(window_title.into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                app_id: Some("OLEDProtect-Setup".to_string()),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| wizard::SetupWizard::new(embedded_payload, force_uninstall, window, cx))
            },
        )
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
