//! LogPanel entity: owns the log ring buffer and renders each captured
//! frame (time / direction / kind / detail / full raw hex).

use gpui::{App, Context, InteractiveElement, ParentElement, Render, Styled, Window, div, px, prelude::*};
use gpui_component::{ActiveTheme, h_flex, v_flex};

use crate::model::{LogEntry, LogModel, frame_log_to_entry};
use snap7_server::{FrameDir, FrameLog};

pub struct LogPanel {
    logs: LogModel,
}

impl Default for LogPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl LogPanel {
    pub fn new() -> Self {
        Self {
            logs: LogModel::new(1000),
        }
    }

    /// Push raw frames captured by the server thread (called from the root
    /// App poll task).
    pub fn push_frames(&mut self, frames: Vec<FrameLog>) {
        for fl in frames {
            self.logs.push(frame_log_to_entry(fl));
        }
    }

    /// Push a synthetic UI-side entry (e.g. server start/stop notes).
    pub fn push_entry(&mut self, entry: LogEntry) {
        self.logs.push(entry);
    }

    pub fn clear(&mut self) {
        self.logs.clear();
    }
}

impl Render for LogPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entries = self.logs.entries();
        let total = entries.len();
        let shown = entries.len().min(400);
        let rows = &entries[..shown];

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
                            .child(format!(
                                "通信日志（IN/OUT 共 {total} 条，显示最近 {shown} 条）"
                            )),
                    )
                    .child(div().flex_1())
                    .child(div().text_xs().text_color(cx.theme().muted_foreground).child("* 弹框与 Entity 架构重构版")),
            )
            .child(
                div()
                    .id("log-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll().px_2().py_1().flex().flex_col()
                    .gap_1()
                    .children(rows.iter().map(|e| log_row(e, cx))),
            )
    }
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
                .font_family("Consolas")
                .child(e.hex.clone()),
        )
}