//! Root application entity: assembles the Toolbar / DbTab / LogPanel
//! entities, owns the server runtime, subscribes to toolbar events and
//! runs the log/status poll task. Also hosts the dialog/sheet/notification
//! layers rendered through `gpui_component::Root`.

use std::time::Duration;

use gpui::{Context, Entity, ParentElement, Render, Styled, Subscription, Timer, Window, div, prelude::*};
use gpui_component::{
    ActiveTheme, Selectable as _,
    Root, TitleBar,
    tab::{Tab, TabBar},
    h_flex, v_flex,
};

use crate::entity::db_tab::DbTab;
use crate::entity::log_panel::LogPanel;
use crate::entity::toolbar::{Toolbar, ToolbarEvent, ToolbarStatus};
use crate::model::{LogEntry, S7Type, DB_COUNT};
use crate::server_rt::ServerRuntime;

pub struct App {
    pub runtime: ServerRuntime,
    pub active_db: usize,
    pub port: u16,
    pub status_err: Option<String>,

    pub toolbar: Entity<Toolbar>,
    pub dbs: [Entity<DbTab>; DB_COUNT],
    pub log_panel: Entity<LogPanel>,

    _subscriptions: Vec<Subscription>,
}

impl App {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let runtime = ServerRuntime::new();
        let store = runtime.store.clone();

        let toolbar = cx.new(|cx| Toolbar::new(window, cx));
        let dbs: [Entity<DbTab>; DB_COUNT] =
            std::array::from_fn(|i| cx.new(|cx| DbTab::new(i as u16 + 1, store.clone(), window, cx)));
        let log_panel = cx.new(|cx| LogPanel::new(window, cx));

        let mut this = Self {
            runtime,
            active_db: 0,
            port: 102,
            status_err: None,
            toolbar,
            dbs,
            log_panel,
            _subscriptions: Vec::new(),
        };

        // Initial widget sync for the active tab (inputs live inside DbTab).
        this.dbs[0].update(cx, |tab, cx| tab.sync_widgets(window, cx));

        // ---- toolbar events -> App side effects ----
        this._subscriptions.push(cx.subscribe(
            &this.toolbar,
            |this, _emitter, event, cx| match event {
                ToolbarEvent::StartRequested => this.start_server(cx),
                ToolbarEvent::StopRequested => this.stop_server(cx),
                ToolbarEvent::CpuChanged(cpu) => {
                    this.runtime.set_cpu_type(*cpu);
                }
                ToolbarEvent::PortChanged(p) => {
                    this.port = *p;
                }
                ToolbarEvent::ClearLogs => {
                    this.log_panel
                        .update(cx, |lp, cx| {
                            lp.clear(cx);
                        });
                }
            },
        ));

        // ---- periodic log/status poll ----
        cx.spawn(async move |this, cx| {
            loop {
                Timer::after(Duration::from_millis(250)).await;
                let Some(app) = this.upgrade() else { break };
                let _: Result<(), _> = app.update(cx, |app, cx| {
                    // drain server frames into the log panel
                    let frames = app.runtime.drain_logs();
                    if !frames.is_empty() {
                        app.log_panel.update(cx, |lp, cx| {
                            lp.push_frames(frames, cx);
                            cx.notify();
                        });
                    }
                    // status snapshot -> toolbar
                    let st = app.runtime.store.get_status();
                    let status = ToolbarStatus {
                        port: app.port,
                        running: app.runtime.is_running(),
                        clients: st.clients_count,
                        cpu_run: st.cpu_state == snap7_server::CpuState::Run,
                        cpu_label: app.runtime.store.cpu_type().label().to_string(),
                        error: app.status_err.clone(),
                    };
                    app.toolbar.update(cx, |tb, cx| {
                        tb.apply_status(status);
                        cx.notify();
                    });
                    cx.notify();
                });
            }
        })
        .detach();

        this
    }

    // ------------------------------------------------------------------
    // server control
    // ------------------------------------------------------------------

    pub fn start_server(&mut self, cx: &mut Context<Self>) {
        if self.runtime.is_running() {
            return;
        }
        match self.runtime.start(self.port) {
            Ok(()) => {
                self.status_err = None;
                self.log_panel.update(cx, |lp, cx| {
                    lp.push_entry(LogEntry {
                        time: crate::model::now_ms(),
                        dir: snap7_server::FrameDir::Out,
                        kind: "SERVER".into(),
                        detail: format!("bound on 127.0.0.1:{}", self.port),
                        len: 0,
                        hex: String::new(),
                    }, cx);
                    cx.notify();
                });
            }
            Err(e) => self.status_err = Some(e),
        }
        cx.notify();
    }

    pub fn stop_server(&mut self, cx: &mut Context<Self>) {
        if !self.runtime.is_running() {
            return;
        }
        self.runtime.stop();
        self.log_panel.update(cx, |lp, cx| {
            lp.push_entry(LogEntry {
                time: crate::model::now_ms(),
                dir: snap7_server::FrameDir::Out,
                kind: "SERVER".into(),
                detail: "server stopped".into(),
                len: 0,
                hex: String::new(),
            }, cx);
            cx.notify();
        });
        cx.notify();
    }

    pub fn set_active_db(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx != self.active_db {
            self.active_db = idx;
            cx.notify();
        }
    }
}

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .child(
                TitleBar::new().child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .text_sm()
                                .child("S7Mock — S7 Server Mock"),
                        )
                        .child(div().text_xs().text_color(cx.theme().muted_foreground).child("ISO-on-TCP · 127.0.0.1")),
                ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.toolbar.clone())
                    .child(
                        v_flex()
                            .flex_1()
                            .min_h_0()
                            .child(
                                TabBar::new("db-tabs").children((0..DB_COUNT).map(|i| {
                                    Tab::new()
                                        .label(format!("DB{}", i + 1))
                                        .selected(i == self.active_db)
                                        .on_click(cx.listener(move |app, _, _window, cx| {
                                            app.set_active_db(i, cx);
                                        }))
                                })),
                            )
                            .child(self.dbs[self.active_db].clone()),
                    )
                    .child(self.log_panel.clone()),
            )
            .children(Root::render_dialog_layer(window, cx))
            .children(Root::render_sheet_layer(window, cx))
            .children(Root::render_notification_layer(window, cx))
    }
}

// ---------------------------------------------------------------------------
// S7 type helpers shared by DbTab / dialogs
// ---------------------------------------------------------------------------

/// Map a select label to an S7Type (String length resolved from `str_len`).
pub fn type_from_label(label: &str, str_len: usize) -> Option<S7Type> {
    match label {
        "Bit" => Some(S7Type::Bit),
        "Byte" => Some(S7Type::Byte),
        "Word" => Some(S7Type::Word),
        "DWord" => Some(S7Type::DWord),
        "Int" => Some(S7Type::Int),
        "DInt" => Some(S7Type::DInt),
        "Real" => Some(S7Type::Real),
        "String" => Some(S7Type::Str(str_len)),
        _ => None,
    }
}

/// Map an S7Type to the static label used in the type dropdown.
pub fn select_label(t: S7Type) -> String {
    match t {
        S7Type::Str(_) => "String".to_string(),
        _ => t.label(),
    }
}

/// Format bytes as an uppercase hex string with spaces.
pub fn hex_str(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parse a hex string (letters/digits only, spaces ignored) into bytes.
pub fn parse_hex(text: &str) -> Vec<u8> {
    let mut clean = String::new();
    for ch in text.chars() {
        if ch.is_ascii_hexdigit() {
            clean.push(ch);
        }
    }
    if clean.len() % 2 != 0 {
        clean.insert(0, '0');
    }
    let bytes = clean.as_bytes();
    let mut out = Vec::with_capacity(clean.len() / 2);
    for i in (0..bytes.len()).step_by(2) {
        let hi = (bytes[i] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (bytes[i + 1] as char).to_digit(16).unwrap_or(0) as u8;
        out.push((hi << 4) | lo);
    }
    out
}