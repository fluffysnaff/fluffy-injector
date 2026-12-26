#![windows_subsystem = "windows"]
#![feature(random)]

mod app;
mod cli;
mod core;
mod glass_host;
mod models;
mod settings;
mod window_material;

use crate::app::InjectorApp;
use crate::models::{Config, APP_NAME};
use fluffy_ui::{window_config, NoticeLevel, MIN_WINDOW_SIZE};
use taut::WindowPlacement;

fn main() {
    if let Some(code) = cli::run() {
        std::process::exit(code);
    }
    if taut::single_instance("fluffy-injector") {
        run_gui();
    }
}

fn run_gui() {
    let (config, warning, settings_writable) = match Config::load() {
        Ok((config, warning)) => (config, warning, true),
        Err(error) => (
            Config::default(),
            Some(format!(
                "{error:#}. Settings will not be saved this session."
            )),
            false,
        ),
    };
    let placement = config
        .window
        .filter(|place| {
            [place.width, place.height]
                .into_iter()
                .all(|size| size.is_finite() && size > 0.0)
        })
        .map(|place| WindowPlacement {
            position: place.position,
            width: place.width.max(MIN_WINDOW_SIZE[0]),
            height: place.height.max(MIN_WINDOW_SIZE[1]),
            maximized: place.maximized,
        });
    let mut app = InjectorApp::new(config);
    app.settings_writable = settings_writable;
    if let Some(warning) = warning {
        app.add_toast(NoticeLevel::Error, warning);
    }
    if let Err(mut fallback_app) = glass_host::run(APP_NAME, placement, app) {
        fallback_app.live_backdrop = false;
        fallback_app.use_host_file_picker = false;
        let window = window_config(APP_NAME, placement);
        taut::run(window, move |ui| fallback_app.describe(ui));
    }
}
