//! Top toolbar: CPU type select, port input, start/stop button, status.

use gpui::{App, Context, InteractiveElement, ParentElement, Styled, Window, div, px};
use gpui_component::{
    ActiveTheme,
    button::Button,
    input::Input,
    select::Select,
    h_flex,
};

use crate::app::App;

pub fn render(app: &mut App, window: &mut Window, cx: &mut Context<App>) -> impl IntoElement {
    let running = app.runtime.is_running();

    let status_text = if let Some(err) = &app.status_err {
        err.clone()
    } else if running {
        format!(
            "运行中 127.0.0.1:{} | 客户端 {} | CPU {} | [{}]",
            app.port,
            app.clients,
            if app.cpu_run { "RUN" } else { "STOP" },
            app.cpu.label()
        )
    } else {
        format!("已停止 | [{}]", app.cpu.label())
    };

    h_flex()
        .px_3()
        .py_2()
        .gap_2()
        .items_center()
        .bg(cx.theme().background)
        .border_b_1()
        .border_color(cx.theme().border)
        .child(div().text_sm().text_color(cx.theme().muted_foreground).child("CPU 类型"))
        .child(
            div()
                .w(px(150.))
                .child(Select::new(&app.cpu_select).placeholder("选择 CPU")),
        )
        .child(div().text_sm().text_color(cx.theme().muted_foreground).child("端口"))
        .child(Input::new(&app.port_input).small().w(px(96.)))
        .child(if running {
            Button::new("btn-server").danger().label("停止服务").on_click(
                cx.listener(|app, _, _window, cx| {
                    app.stop_server(cx);
                }),
            )
        } else {
            Button::new("btn-server")
                .primary()
                .label("启动服务")
                .on_click(cx.listener(|app, _, window, cx| {
                    app.start_server(window, cx);
                }))
        })
        .child(
            div()
                .text_sm()
                .text_color(if running {
                    cx.theme().success
                } else if app.status_err.is_some() {
                    cx.theme().destructive
                } else {
                    cx.theme().muted_foreground
                })
                .child(status_text),
        )
        .child(div().flex_1())
        .child(
            Button::new("btn-clear-log").ghost().small().label("清空日志").on_click(
                cx.listener(|app, _, _window, cx| {
                    app.logs.clear();
                    cx.notify();
                }),
            ),
        )
}

pub(crate) fn _keep(_window: &mut Window) {}