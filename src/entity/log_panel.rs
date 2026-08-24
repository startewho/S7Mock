//! LogPanel entity: renders captured frames with the gpui-component
//! `Table` (时间 | 方向 | 类型 | 摘要 | 长度B | HEX | 复制), supports folding
//! the panel and copying a single row's full text (raw hex included).

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, ClipboardItem, Context, Entity, ParentElement, Render, SharedString, Styled, Window, div,
    prelude::*, px,
};
use gpui_component::{
    ActiveTheme, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    table::{Column, Table, TableState},
    v_flex,
};

use crate::model::{LogEntry, LogModel, frame_log_to_entry};
use snap7_server::{FrameDir, FrameLog};

/// Snapshot based delegate for the log table.
pub struct LogTableDelegate {
    logs: Rc<RefCell<Vec<LogEntry>>>,
    columns: Vec<Column>,
}

impl Default for LogTableDelegate {
    fn default() -> Self {
        Self::new()
    }
}

impl LogTableDelegate {
    pub fn new() -> Self {
        let columns = vec![
            Column::new("time", "时间")
                .width(px(92.))
                .movable(false)
                .resizable(false),
            Column::new("dir", "方向")
                .width(px(44.))
                .movable(false)
                .resizable(false),
            Column::new("kind", "类型").width(px(116.)).movable(false),
            Column::new("detail", "摘要").width(px(240.)).movable(false),
            Column::new("len", "长度B")
                .width(px(58.))
                .movable(false)
                .resizable(false),
            Column::new("hex", "HEX（原始帧）")
                .width(px(430.))
                .movable(false),
            Column::new("copy", "复制")
                .width(px(56.))
                .movable(false)
                .resizable(false)
                .selectable(false),
        ];
        Self {
            logs: Rc::new(RefCell::new(Vec::new())),
            columns,
        }
    }

    pub fn set_logs(&mut self, logs: Vec<LogEntry>) {
        self.logs.replace(logs);
    }
}

impl gpui_component::table::TableDelegate for LogTableDelegate {
    fn columns_count(&self, _cx: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _cx: &App) -> usize {
        self.logs.borrow().len()
    }

    fn column(&self, col_ix: usize, _cx: &App) -> &Column {
        &self.columns[col_ix]
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
            .w_full()
            .px_1()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(self.columns[col_ix].name.clone())
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> gpui::Stateful<gpui::Div> {
        div().id(("row", row_ix)).text_xs()
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let logs = self.logs.borrow();
        let Some(e) = logs.get(row_ix) else {
            return div().into_any_element();
        };
        let (dir_color, dir_text) = match e.dir {
            FrameDir::In => (cx.theme().primary, "IN "),
            FrameDir::Out => (cx.theme().success, "OUT"),
        };
        match col_ix {
            0 => div()
                .px_1()
                .w_full()
                .text_color(cx.theme().muted_foreground)
                .child(e.time.clone())
                .into_any_element(),
            1 => div()
                .px_1()
                .w_full()
                .text_color(dir_color)
                .child(dir_text)
                .into_any_element(),
            2 => div()
                .px_1()
                .w_full()
                .child(e.kind.clone())
                .into_any_element(),
            3 => div()
                .px_1()
                .w_full()
                .text_color(cx.theme().muted_foreground)
                .child(truncate_text(&e.detail, 48))
                .into_any_element(),
            4 => div()
                .px_1()
                .w_full()
                .text_color(cx.theme().muted_foreground)
                .child(e.len.to_string())
                .into_any_element(),
            5 => div()
                .px_1()
                .w_full()
                .child(truncate_text(&e.hex, 360))
                .into_any_element(),
            _ => {
                let text = copy_text(e);
                div()
                    .px_1()
                    .w_full()
                    .child(
                        Button::new(SharedString::from(format!("copy-{row_ix}")))
                            .ghost()
                            .xsmall()
                            .label("复制")
                            .on_click(move |_, _window, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                            }),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_last_empty_col(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        h_flex().w_1().h_full().flex_shrink_0()
    }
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

/// Collapse overlong cell text with an ellipsis (display only; copy keeps
/// the full content).
fn truncate_text(s: &str, max_chars: usize) -> String {
    if s.chars().count() > max_chars {
        let mut v: String = s.chars().take(max_chars).collect();
        v.push('…');
        v
    } else {
        s.to_string()
    }
}

// ---------------------------------------------------------------------------
// LogPanel entity
// ---------------------------------------------------------------------------

pub struct LogPanel {
    logs: LogModel,
    table_state: Entity<TableState<LogTableDelegate>>,
    collapsed: bool,
}

impl LogPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let delegate = LogTableDelegate::new();
        let table_state = cx.new(|cx| TableState::new(delegate, window, cx));
        Self {
            logs: LogModel::new(1000),
            table_state,
            collapsed: false,
        }
    }

    pub fn push_frames(&mut self, frames: Vec<FrameLog>, cx: &mut Context<Self>) {
        if frames.is_empty() {
            return;
        }
        for fl in frames {
            self.logs.push(frame_log_to_entry(fl));
        }
        self.sync_table(cx);
    }

    pub fn push_entry(&mut self, entry: LogEntry, cx: &mut Context<Self>) {
        self.logs.push(entry);
        self.sync_table(cx);
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.logs.clear();
        self.sync_table(cx);
        cx.notify();
    }

    /// Copy the newest entries into the table delegate (capped at 300 rows).
    fn sync_table(&mut self, cx: &mut Context<Self>) {
        let entries = self.logs.entries();
        let shown = entries.len().min(300);
        let snapshot: Vec<LogEntry> = entries[..shown].to_vec();
        self.table_state.update(cx, |st, cx| {
            st.delegate_mut().set_logs(snapshot);
            st.refresh(cx);
        });
    }

    pub fn toggle_collapsed(&mut self, cx: &mut Context<Self>) {
        self.collapsed = !self.collapsed;
        cx.notify();
    }
}

impl Render for LogPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let total = self.logs.entries().len();
        let shown = total.min(300);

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
                    .label(if self.collapsed {
                        "展开 ▲"
                    } else {
                        "折叠 ▼"
                    })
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

        v_flex()
            .h(px(290.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(Table::new(&self.table_state).small()),
            )
    }
}
