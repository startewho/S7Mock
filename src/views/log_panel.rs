//! Bottom log panel: time / direction / kind / detail / raw hex for every
//! captured client request (IN) and server response (OUT) frame.

use gpui::{App, Context, FontFamily, InteractiveElement, ParentElement, Styled, Window, div, px};
use gpui_component::{ActiveTheme, button::Button, h_flex, v_flex};

use crate::app::App as S7App;
use crate::model::LogEntry;
use snap7_server::FrameDir;

pub fn render(app: &mut S7App, _window: &mut Window, cx: &mut Context<S7App>) -> impl IntoElement {
    let entries = app.logs.entries();
    let total = entries.len();
    let shown = &entries[..total.min(400)];

    v_flex()
        .h(px(250.))
        .flex_shrink_0()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            h_flex()
                .px_2()
                .py_1()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("通信日志（IN/OUT 共 {total} 条，显示最近 {} 条）", shown.len())),
                )
                .child(div().flex_1())
                .child(
                    Button::new("btn-clear-log-2")
                        .ghost()
                        .small()
                        .label("清空")
                        .on_click(cx.listener(|app, _, _window, cx| {
                            app.logs.clear();
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .id("log-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px_2()
                .py_1()
                .v_flex()
                .gap_1()
                .children(shown.iter().map(|e| log_row(e, cx))),
        )
}

fn log_row(e: &LogEntry, cx: &App) -> impl IntoElement {
    let (dir_color, dir_text) = match e.dir {
        FrameDir::In => (cx.theme().primary, "IN "),
        FrameDir::Out => (cx.theme().success, "OUT"),
    };
    h_flex()
        .gap_2()
        .items_start()
        .child(
            div()
                .w(px(84.))
                .flex_none()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(e.time.clone()),
        )
        .child(
            div()
                .w(px(36.))
                .flex_none()
                .text_xs()
                .text_color(dir_color)
                .child(dir_text),
        )
        .child(
            div()
                .w(px(120.))
                .flex_none()
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(e.kind.clone()),
        )
        .child(
            div()
                .flex_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(e.detail.clone()),
        )
        .child(
            div()
                .w(px(470.))
                .flex_none()
                .text_xs()
                .font_family(FontFamily::Monospace)
                .child(e.hex.clone()),
        )
}