//! LogPanel entity: renders captured frames as a TABLE
//! (时间 | 方向 | 类型 | 摘要 | 长度B | HEX | 复制), supports folding the
//! panel and copying a single row's full text (raw hex included).

use gpui::{
    App, ClipboardItem, Context, InteractiveElement, ParentElement, Render, SharedString, Styled,
    Window, div, px, prelude::*,
};
use gpui_component::{
    ActiveTheme, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};

use crate::model::{LogEntry, LogModel, frame_log_to_entry};
use snap7_server::{FrameDir, FrameLog};

pub struct LogPanel {
    logs: LogModel,
    collapsed: bool,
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
            collapsed: false,
        }
    }

    pub fn push_frames(&mut self, frames: Vec<FrameLog>) {
        for fl in frames {
            self.logs.push(frame_log_to_entry(fl));
        }
    }

    pub fn push_entry(&mut self, entry: LogEntry) {
        self.logs.push(entry);
    }

    pub fn clear(&mut self) {
        self.logs.clear();
    }

    pub fn toggle_collapsed(&mut self, cx: &mut Context<Self>) {
        self.collapsed = !self.collapsed;
        cx.notify();
    }
}

impl Render for LogPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entries = self.logs.entries();
        let total = entries.len();
        let shown = entries.len().min(300);

        let bar = h_flex()
            .px_2()
            .py_1()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(if self.collapsed {
                        format!("通信日志（已折叠，共 {total} 条）")
                    } else {
                        format!("通信日志（共 {total} 条，显示最近 {shown} 条）")
                    }),
            )
            .child(div().flex_1())
            .child(
                Button::new("btn-log-collapse")
                    .ghost()
                    .small()
                    .label(if self.collapsed { "展开 ▲" } else { "折叠 ▼" })
                    .on_click(cx.listener(|lp, _, _window, cx| {
                        lp.toggle_collapsed(cx);
                    })),
            );

        if self.collapsed {
            return v_flex()
                .h(px(34.))
                .flex_shrink_0()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(bar);
        }

        let rows = &entries[..shown];
        v_flex()
            .h(px(260.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(bar)
            .child(header_row(cx))
            .child(
                div()
                    .id("log-table")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(rows.iter().map(|e| log_row(e, cx))),
            )
    }
}

fn header_row(cx: &App) -> impl IntoElement {
    h_flex()
        .h(px(24.))
        .px_2()
        .gap_2()
        .items_center()
        .bg(cx.theme().secondary)
        .border_b_1()
        .border_color(cx.theme().border)
        .child(div().w(px(84.)).flex_none().text_xs().text_color(cx.theme().muted_foreground).child("时间"))
        .child(div().w(px(36.)).flex_none().text_xs().text_color(cx.theme().muted_foreground).child("方向"))
        .child(div().w(px(110.)).flex_none().text_xs().text_color(cx.theme().muted_foreground).child("类型"))
        .child(div().flex_1().text_xs().text_color(cx.theme().muted_foreground).child("摘要"))
        .child(div().w(px(56.)).flex_none().text_xs().text_color(cx.theme().muted_foreground).child("长度B"))
        .child(div().w(px(430.)).flex_none().text_xs().text_color(cx.theme().muted_foreground).child("HEX（原始帧）"))
        .child(div().w(px(52.)).flex_none().text_xs().text_color(cx.theme().muted_foreground).child("复制"))
}

fn log_row(e: &LogEntry, cx: &App) -> impl IntoElement {
    let (dir_color, dir_text) = match e.dir {
        FrameDir::In => (cx.theme().primary, "IN "),
        FrameDir::Out => (cx.theme().success, "OUT"),
    };
    h_flex()
        .px_2()
        .gap_2()
        .items_start()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.3))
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
                .w(px(110.))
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
                .w(px(56.))
                .flex_none()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(e.len.to_string()),
        )
        .child(
            div()
                .w(px(430.))
                .flex_none()
                .text_xs()
                .font_family("Consolas")
                .child(e.hex.clone()),
        )
        .child(
            div().w(px(52.)).flex_none().child(
                Button::new(SharedString::from(format!("copy-{}", e.time)))
                    .ghost()
                    .xsmall()
                    .label("复制")
                    .on_click({
                        let text = copy_text(e);
                        move |_, _window, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        }
                    }),
            ),
        )
}

/// Full line text copied to the clipboard.
fn copy_text(e: &LogEntry) -> String {
    format!(
        "[{}] {} {} {}\n[{} B]\nHEX: {}",
        e.time,
        e.dir.as_str(),
        e.kind,
        e.detail,
        e.len,
        e.hex
    )
}