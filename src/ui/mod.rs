// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// GPUI 0.3.0 application bootstrap for StillGuard v3.0 OLED Settings window.

pub mod components;
pub mod icons;
pub mod pages;
pub mod search;
pub mod shell;
pub mod state;
pub mod theme;
pub mod tokens;

use crate::config::AppConfig;
use crate::platform;
use crate::ui::shell::StillGuardShell;
use crate::ui::theme::ThemePalette;
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;
use std::path::PathBuf;

pub fn launch_settings_window(app_dir: PathBuf, config_path: PathBuf) {
    let Some(_guard) = platform::acquire_settings_instance_guard() else {
        return;
    };
    platform::start_real_input_tracker();

    let initial_cfg = AppConfig::load_from_file(&config_path).unwrap_or_default();
    let win11_mica = platform::is_win11_mica_supported();
    let transparency = platform::is_transparency_enabled();
    let window_background =
        ThemePalette::backdrop_appearance(initial_cfg.ui_material, win11_mica, transparency);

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
        let dir = app_dir.clone();
        let cfg = config_path.clone();

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(tokens::WIN_MIN_W), px(tokens::WIN_MIN_H))),
                window_background,
                focus: true,
                show: true,
                titlebar: Some(TitlebarOptions {
                    title: Some("StillGuard".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                app_id: Some("StillGuard".to_string()),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| StillGuardShell::new(dir, cfg, window, cx)),
        )
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
