//! Toolbar entity: CPU type selection, port input, start/stop with a
//! confirmation dialog, status line, "about" dialog and log clearing.
//!
//! The toolbar never touches the server directly — it communicates intent
//! through [`ToolbarEvent`] which the root [`crate::app::App`] subscribes to.

use gpui::{
    Context, Entity, EventEmitter, ParentElement, Render, Styled, Subscription, Window, div,
    prelude::*, px,
};
use gpui_component::{
    ActiveTheme, IndexPath, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariant, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    select::{SearchableVec, Select, SelectState},
};

use crate::dialogs::about::open_about_dialog;
use crate::dialogs::confirm::open_confirm_dialog;
use snap7_server::CpuType;

/// Events the toolbar emits; handled by the root App entity.
#[derive(Clone, Debug)]
pub enum ToolbarEvent {
    StartRequested,
    StopRequested,
    CpuChanged(CpuType),
    PortChanged(u16),
    ClearLogs,
}

impl EventEmitter<ToolbarEvent> for Toolbar {}

/// Status snapshot pushed into the toolbar by the root App poll task.
#[derive(Clone, Debug, Default)]
pub struct ToolbarStatus {
    pub port: u16,
    pub running: bool,
    pub clients: usize,
    pub cpu_run: bool,
    pub cpu_label: String,
    pub error: Option<String>,
}

pub struct Toolbar {
    cpu_select: Entity<SelectState<SearchableVec<String>>>,
    port_input: Entity<InputState>,
    pub status: ToolbarStatus,
    _subscriptions: Vec<Subscription>,
}

impl Toolbar {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cpu_items: Vec<String> = CpuType::ALL.iter().map(|c| c.label().to_string()).collect();
        let cpu_select = cx.new(|cx| {
            let mut s = SelectState::new(
                SearchableVec::new(cpu_items),
                Some(IndexPath::default()),
                window,
                cx,
            );
            s.set_selected_value(&CpuType::default().label().to_string(), window, cx);
            s
        });

        let port_input = cx.new(|cx| InputState::new(window, cx).default_value("102"));

        let mut this = Self {
            cpu_select,
            port_input,
            status: ToolbarStatus {
                port: 102,
                cpu_label: CpuType::default().label().to_string(),
                ..Default::default()
            },
            _subscriptions: Vec::new(),
        };

        // Port edits: clamp and emit.
        this._subscriptions.push(cx.subscribe_in(
            &this.port_input,
            window,
            |toolbar, _, event, _window, cx| {
                if let InputEvent::Change = event {
                    let v = toolbar.port_input.read(cx).value().trim().to_string();
                    if let Ok(p) = v.parse::<u16>() {
                        let p = p.clamp(1, 65535);
                        toolbar.status.port = p;
                        cx.emit(ToolbarEvent::PortChanged(p));
                    }
                }
            },
        ));

        this
    }

    /// Apply a status snapshot (called by the root App poll task).
    pub fn apply_status(&mut self, status: ToolbarStatus) {
        self.status = status;
    }

    /// Current CPU selection — emits `CpuChanged` when the user moves it.
    pub fn poll_cpu(&mut self, cx: &mut Context<Self>) {
        let label: Option<String> = self
            .cpu_select
            .read_with(cx, |s, _| s.selected_value().cloned());
        let Some(label) = label else { return };
        if let Some(cpu) = CpuType::from_label(&label) {
            if self.status.cpu_label != label {
                self.status.cpu_label = label;
                cx.emit(ToolbarEvent::CpuChanged(cpu));
            }
        }
    }

    /// Open the "stop service" confirmation dialog; its OK button emits
    /// [`ToolbarEvent::StopRequested`].
    pub fn request_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        open_confirm_dialog(
            window,
            cx,
            "确认停止服务",
            "确定要停止 S7 模拟服务吗？已连接的客户端将断开。",
            "停止",
            ButtonVariant::Danger,
            move |window, cx| {
                if let Some(toolbar) = weak.upgrade() {
                    let _ = toolbar.update(cx, |_t, cx| {
                        cx.emit(ToolbarEvent::StopRequested);
                    });
                }
                window.close_dialog(cx);
            },
        );
    }
}

impl Render for Toolbar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.poll_cpu(cx);
        let st = &self.status;
        let running = st.running;

        let status_text = if let Some(err) = &st.error {
            err.clone()
        } else if running {
            format!(
                "运行中 127.0.0.1:{} | 客户端 {} | CPU {} | [{}]",
                st.port,
                st.clients,
                if st.cpu_run { "RUN" } else { "STOP" },
                st.cpu_label
            )
        } else {
            format!("已停止 | [{}]", st.cpu_label)
        };

        h_flex()
            .px_3()
            .py_2()
            .gap_2()
            .items_center()
            .bg(cx.theme().background)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("CPU 类型"),
            )
            .child(
                div()
                    .w(px(150.))
                    .child(Select::new(&self.cpu_select).placeholder("选择 CPU")),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("端口"),
            )
            .child(Input::new(&self.port_input).w(px(96.)))
            .child(if running {
                Button::new("btn-server")
                    .danger()
                    .label("停止服务")
                    .on_click(cx.listener(|tb, _, window, cx| tb.request_stop(window, cx)))
            } else {
                Button::new("btn-server")
                    .primary()
                    .label("启动服务")
                    .on_click(cx.listener(|tb, _, _w, cx| {
                        tb.status.error = None;
                        cx.emit(ToolbarEvent::StartRequested);
                    }))
            })
            .child(
                div()
                    .text_sm()
                    .text_color(if running {
                        cx.theme().success
                    } else if st.error.is_some() {
                        cx.theme().danger
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(status_text),
            )
            .child(div().flex_1())
            .child(
                Button::new("btn-about")
                    .ghost()
                    .small()
                    .label("关于")
                    .on_click(cx.listener(|_tb, _, window, cx| {
                        open_about_dialog(window, cx);
                    })),
            )
            .child(
                Button::new("btn-clear-log")
                    .ghost()
                    .small()
                    .label("清空日志")
                    .on_click(cx.listener(|_tb, _, _w, cx| {
                        cx.emit(ToolbarEvent::ClearLogs);
                    })),
            )
    }
}
