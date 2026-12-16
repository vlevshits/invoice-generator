#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod db;
mod drive;
mod models;
mod number_to_words;
mod state;
mod templates;
mod typst;
mod ui;

use crate::db::Db;
use crate::state::AppShared;
use crate::ui::app::InvoiceApp;
use gpui_kit::assets::AllAssets;
use gpui_kit::*;
use std::borrow::Cow;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

actions!(invoice_generator, [Quit]);

struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == "app/icon.png" {
            return Ok(Some(Cow::Borrowed(APP_ICON_PNG)));
        }
        AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = AllAssets.list(path)?;
        if "app/icon.png".starts_with(path) {
            items.push("app/icon.png".into());
        }
        Ok(items)
    }
}

fn main() {
    let _ = dotenvy::dotenv();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let db = Db::open_default().expect("Failed to open SQLite database");
    let shared = AppShared::new(db).expect("Failed to initialize application runtime");

    application().with_assets(AppAssets).run(move |cx| {
        init(cx);
        cx.activate(true);

        cx.on_action(|_: &Quit, cx| cx.quit());
        #[cfg(target_os = "macos")]
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        #[cfg(not(target_os = "macos"))]
        cx.bind_keys([KeyBinding::new("alt-f4", Quit, None)]);

        cx.set_menus(vec![Menu {
            name: "Invoice Generator".into(),
            items: vec![MenuItem::action("Quit Invoice Generator", Quit)],
            disabled: false,
        }]);

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let is_glass = shared.is_glass_enabled();

        let bounds = Bounds::centered(None, size(px(1280.), px(850.)), cx);
        #[cfg(target_os = "macos")]
        let titlebar = TitlebarOptions {
            title: Some("Invoice Generator".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(16.), px(16.))),
        };
        #[cfg(not(target_os = "macos"))]
        let titlebar = TitlebarOptions {
            title: Some("Invoice Generator".into()),
            ..Default::default()
        };

        #[cfg(target_os = "macos")]
        let window_background = if is_glass {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        };
        #[cfg(target_os = "windows")]
        let window_background = if is_glass {
            WindowBackgroundAppearance::MicaBackdrop
        } else {
            WindowBackgroundAppearance::Opaque
        };
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let window_background = WindowBackgroundAppearance::Opaque;

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(1024.), px(700.))),
            titlebar: Some(titlebar),
            window_background,
            ..Default::default()
        };

        open_window(options, cx, move |window, cx| {
            window.on_window_should_close(cx, |_, cx| {
                cx.quit();
                false
            });
            cx.new(|cx| InvoiceApp::new(shared, window, cx))
        })
        .detach_and_log_err(cx);
    });
}
