use crate::app::App;
use gpui::{px, size, App as GApp, Bounds, WindowBounds, WindowOptions, prelude::*};
use gpui_component::Root;

mod app;
mod model;
mod server_rt;
mod views;

fn main() {
    Application::new()
        .with_assets(gpui_component_assets::Assets)
        .run(|cx: &mut GApp| {
            gpui_component::init(cx);

            let bounds = Bounds::centered(None, size(px(1320.0), px(900.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |window, cx| {
                    let view = cx.new(|cx| App::new(window, cx));
                    cx.new(|cx| Root::new(view, window, cx))
                },
            )
            .expect("failed to open window");

            cx.activate(true);
        });
}