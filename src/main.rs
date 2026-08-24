#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use gpui::{
    App as GApp, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px,
    size,
};
use gpui_component::Root;
use s7mock::app::App;

fn main() {
    Application::new()
        .with_assets(gpui_component_assets::Assets)
        .run(|cx: &mut GApp| {
            gpui_component::init(cx);

            let bounds = Bounds::centered(None, size(px(1360.0), px(920.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(gpui::Size {
                        width: px(900.),
                        height: px(600.),
                    }),
                    titlebar: Some(TitlebarOptions {
                        title: Some("S7Mock — S7 Server Mock".into()),
                        appears_transparent: true,
                        traffic_light_position: None,
                    }),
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
