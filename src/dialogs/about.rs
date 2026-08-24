//! "About" dialog with toolchain / library versions.

use gpui::{App, Window, div, px, prelude::*};
use gpui_component::{ActiveTheme, WindowExt as _, h_flex, v_flex};

pub fn open_about_dialog(window: &mut Window, cx: &mut App) {
    let primary = cx.theme().primary;
    let muted = cx.theme().muted_foreground;
    window.open_dialog(cx, move |dialog, _window, _cx| {
        dialog
            .width(gpui::px(480.))
            .title("关于 S7Mock")
            .child(
                v_flex()
                    .gap_2()
                    .py_2()
                    .child(
                        div()
                            .text_base()
                            .text_color(primary)
                            .child("S7 服务器 Mock 客户端"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child("模拟 Siemens S7 数据块读写，供 Snap7 / TIA / 任意 S7Comm 客户端调试。"),
                    )
                    .child(div().h_0p5())
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().w(px(120.)).text_xs().text_color(muted).child("GPUI"))
                            .child(div().text_xs().child("0.2.2")),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().w(px(120.)).text_xs().text_color(muted).child("gpui-component"))
                            .child(div().text_xs().child("0.5.1")),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().w(px(120.)).text_xs().text_color(muted).child("snap7-server"))
                            .child(div().text_xs().child("vendor 0.1.8 (rs-snap7 派生)")),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().w(px(120.)).text_xs().text_color(muted).child("tokio"))
                            .child(div().text_xs().child("1")),
                    ),
            )
            .footer(|_ok, cancel, window, cx| vec![cancel(window, cx)])
    });
}