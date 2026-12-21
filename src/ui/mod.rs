// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// GPUI 0.3.0 application bootstrap for StillGuard's GPU-accelerated OLED Settings window.

pub mod app;
pub mod theme;
pub mod widgets;

use crate::ui::app::StillGuardView;
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;
use std::path::PathBuf;

pub fn launch_settings_window(app_dir: PathBuf, config_path: PathBuf) {
    application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1080.), px(740.)), cx);
        let dir = app_dir.clone();
        let cfg = config_path.clone();

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(880.), px(620.))),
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
            move |window, cx| cx.new(|cx| StillGuardView::new(dir, cfg, window, cx)),
        )
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
