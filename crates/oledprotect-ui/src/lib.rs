// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// GPUI 0.3.0 Pure #000000 OLED UI crate root for OLEDProtect v4.0 (Settings + Setup Wizard).

pub mod components;
pub mod icons;
pub mod pages;
pub mod search;
pub mod setup;
pub mod shell;
pub mod state;
pub mod theme;
pub mod tokens;

pub use setup::launch_setup_window;

use crate::shell::OLEDProtectShell;
use crate::theme::ThemePalette;
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;
use oledprotect_core::platform;
use oledprotect_core::profile::RuntimeProfile;

/// Launches the Pure `#000000` OLED Settings window for the resolved runtime profile.
///
/// Acquires the per-profile single-instance guard first (focusing the existing Settings window if
/// already open). Does NOT start Raw Input synchronously on the main thread; `OLEDProtectShell`
/// reads lock-free shared memory first and lazily starts Raw Input off-thread only when the daemon
/// is disconnected.
pub fn launch_settings_window(profile: RuntimeProfile) {
    let Some(_guard) = platform::acquire_settings_instance_guard(&profile) else {
        return;
    };

    let window_title = profile.window_title();
    let app_id = profile.app_id().to_string();

    application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(
            None,
            size(px(tokens::WIN_DEFAULT_W), px(tokens::WIN_DEFAULT_H)),
            cx,
        );
        let prof = profile.clone();

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(tokens::WIN_MIN_W), px(tokens::WIN_MIN_H))),
                window_background: ThemePalette::window_background(),
                focus: true,
                show: true,
                titlebar: Some(TitlebarOptions {
                    title: Some(window_title.into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                app_id: Some(app_id.clone()),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| OLEDProtectShell::new(prof, window, cx)),
        )
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
