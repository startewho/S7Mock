//! Main application view: toolbar + DB editor + log panel.

use std::time::Duration;

use gpui::{App, Context, Entity, ParentElement, Render, Styled, Timer, Window, div, prelude::*};
use gpui_component::{
    IndexPath,
    input::{Input, InputEvent, InputState},
    select::{SearchableVec, Select, SelectState},
    tab::{Tab, TabBar},
    v_flex,
};

use crate::db_editor;
use crate::log_panel;
use crate::model::{DbModel, LogModel, S7Type, DB_COUNT, now_ms, frame_log_to_entry};
use crate::server_rt::ServerRuntime;
use crate::toolbar;

/// Value of the type selection dropdown (String keeps its length from the
/// dedicated length input).
const TYPE_ITEMS: [&str; 8] = [
    "Bit", "Byte", "Word", "DWord", "Int", "DInt", "Real", "String",
];

pub struct App {
    pub runtime: ServerRuntime,
    pub dbs: [DbModel; DB_COUNT],
    pub active_db: usize,
    pub cpu: snap7_server::CpuType,
    pub port: u16,
    pub logs: LogModel,
    pub status_err: Option<String>,

    // -- widget state (gpui-component stateful components) --
    pub cpu_select: Entity<SelectState<SearchableVec<String>>>,
    pub port_input: Entity<InputState>,
    pub addr_input: Entity<InputState>,
    pub type_select: Entity<SelectState<SearchableVec<String>>>,
    pub str_len_input: Entity<InputState>,
    pub hex_input: Entity<InputState>,
    /// (db, addr, len) last synced into the widgets; used to avoid
    /// re-syncing during plain renders.
    pub synced: (usize, u16, usize),

    // -- cached status --
    pub clients: usize,
    pub cpu_run: bool,
}

impl App {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // ---- CPU type select ----
        let cpu_items: Vec<String> = snap7_server::CpuType::ALL
            .iter()
            .map(|c| c.label().to_string())
            .collect();
        let cpu_select = cx.new(|cx| {
            let mut s = SelectState::new(
                SearchableVec::new(cpu_items),
                Some(IndexPath::default()),
                window,
                cx,
            );
            s.set_selected_value(
                &snap7_server::CpuType::default().label().to_string(),
                window,
                cx,
            );
            s
        });

        // ---- port input ----
        let port_input = cx.new(|cx| InputState::new(window, cx).default_value("102"));

        // ---- address input (one shared widget synced to the active DB) ----
        let addr_input = cx.new(|cx| InputState::new(window, cx).default_value("0"));

        // ---- data type select ----
        let type_items: Vec<String> = TYPE_ITEMS.iter().map(|s| s.to_string()).collect();
        let type_select = cx.new(|cx| {
            let mut s = SelectState::new(
                SearchableVec::new(type_items),
                Some(IndexPath::default()),
                window,
                cx,
            );
            s.set_selected_value(&"Byte".to_string(), window, cx);
            s
        });

        // ---- string length input ----
        let str_len_input = cx.new(|cx| InputState::new(window, cx).default_value("10"));

        // ---- hex value input ----
        let hex_input = cx.new(|cx| InputState::new(window, cx).default_value("00"));

        let mut this = Self {
            runtime: ServerRuntime::new(),
            dbs: std::array::from_fn(|_| DbModel::default()),
            active_db: 0,
            cpu: snap7_server::CpuType::default(),
            port: 102,
            logs: LogModel::new(1000),
            status_err: None,
            cpu_select,
            port_input,
            addr_input,
            type_select,
            str_len_input,
            hex_input,
            synced: (usize::MAX, u16::MAX, usize::MAX),
            clients: 0,
            cpu_run: true,
        };
        this.runtime.set_cpu_type(this.cpu);

        // ---- subscriptions ----
        cx.subscribe_in(&this.port_input, window, |app, _, event, _window, cx| {
            if let InputEvent::Change = event {
                let v = app.port_input.read(cx).value().trim().to_string();
                app.port = v.parse::<u16>().unwrap_or(102).clamp(1, 65535);
            }
        });

        cx.subscribe_in(&this.addr_input, window, |app, _, event, window, cx| {
            if let InputEvent::Change | InputEvent::PressEnter { .. } = event {
                let v = app.addr_input.read(cx).value().to_string();
                app.apply_addr(&v, window, cx);
            }
        });

        cx.subscribe_in(&this.str_len_input, window, |app, _, event, window, cx| {
            if let InputEvent::Change = event {
                let v = app.str_len_input.read(cx).value().trim().to_string();
                if let Ok(n) = v.parse::<usize>() {
                    app.dbs[app.active_db].string_len = n.clamp(1, 254);
                    app.reapply_selected_type(window, cx);
                }
            }
        });

        cx.subscribe_in(&this.hex_input, window, |app, _, event, _window, cx| {
            if let InputEvent::Change = event {
                let v = app.hex_input.read(cx).value().to_string();
                app.apply_hex(&v, cx);
            }
        });

        // ---- periodic log/status poll ----
        let weak = cx.entity().downgrade();
        cx.spawn(async move |this, cx| {
            loop {
                Timer::after(Duration::from_millis(250)).await;
                let Some(app) = this.upgrade() else { break };
                let _: Result<(), _> = app.update(cx, |app, cx| {
                    app.drain_logs();
                    app.poll_status();
                    cx.notify();
                });
            }
        })
        .detach();

        this.sync_widgets(window, cx);
        this
    }

    // ------------------------------------------------------------------
    // data access helpers
    // ------------------------------------------------------------------

    /// DB number (1-based) for a tab index.
    pub fn db_number(&self, idx: usize) -> u16 {
        (idx + 1) as u16
    }

    /// Read bytes from the store for the given tab.
    pub fn read_bytes(&self, db_idx: usize, addr: u16, len: usize) -> Vec<u8> {
        self.runtime
            .store
            .read_bytes(self.db_number(db_idx), addr as u32, len as u32)
    }

    /// Write bytes into the store for the given tab.
    pub fn write_bytes(&self, db_idx: usize, addr: u16, data: &[u8]) {
        self.runtime
            .store
            .write_bytes(self.db_number(db_idx), addr as u32, data);
    }

    /// Active DB model (mutable).
    pub fn db(&mut self) -> &mut DbModel {
        &mut self.dbs[self.active_db]
    }

    /// Type covering the selected address of the active tab.
    pub fn selected_type(&self) -> S7Type {
        self.dbs[self.active_db]
            .type_at(self.dbs[self.active_db].selected)
            .unwrap_or_default()
    }

    /// Byte length of the selected value (auto by type).
    pub fn selected_len(&self) -> usize {
        match self.selected_type() {
            S7Type::Str(_) => self.dbs[self.active_db].string_len + 2,
            t => t.byte_len(),
        }
    }

    // ------------------------------------------------------------------
    // actions
    // ------------------------------------------------------------------

    pub fn select_addr(&mut self, addr: u16, window: &mut Window, cx: &mut Context<Self>) {
        self.dbs[self.active_db].selected = addr.min(1999);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    pub fn apply_addr(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.trim();
        if let Ok(addr) = text.parse::<u16>() {
            let addr = addr.min(1999);
            if self.dbs[self.active_db].selected != addr {
                self.dbs[self.active_db].selected = addr;
                self.sync_widgets(window, cx);
                cx.notify();
            }
        }
    }

    pub fn nudge_addr(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        let cur = self.dbs[self.active_db].selected as i32;
        let next = (cur + delta).clamp(0, 1999) as u16;
        if next != cur as u16 {
            self.dbs[self.active_db].selected = next;
            self.sync_widgets(window, cx);
            cx.notify();
        }
    }

    /// Apply the currently selected type (from the type select) to the
    /// selected address.
    pub fn apply_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let label: Option<String> = self
            .type_select
            .read_with(cx, |s, _| s.selected_value().cloned());
        let Some(label) = label else { return };
        let t = type_from_label(&label, self.dbs[self.active_db].string_len);
        let Some(t) = t else { return };
        let addr = self.dbs[self.active_db].selected;
        self.dbs[self.active_db].set_type(addr, t);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    /// Remove the type definition at the given address.
    pub fn clear_type(&mut self, addr: u16, window: &mut Window, cx: &mut Context<Self>) {
        self.dbs[self.active_db].clear_type(addr);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    /// After the String length changes, re-apply a String definition so the
    /// editor follows the new length.
    pub fn reapply_selected_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let db = self.active_db;
        let addr = self.dbs[db].selected;
        let n = self.dbs[db].string_len;
        if let Some(S7Type::Str(_)) = self.dbs[db].types.get(&addr) {
            self.dbs[db].types.insert(addr, S7Type::Str(n));
        }
        self.sync_widgets(window, cx);
        cx.notify();
    }

    pub fn toggle_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = self.dbs[self.active_db].mode.toggle();
        self.dbs[self.active_db].mode = mode;
        self.sync_widgets(window, cx);
        cx.notify();
    }

    /// Apply a hex string edit to the selected value.
    pub fn apply_hex(&mut self, text: &str, _cx: &mut Context<Self>) {
        let bytes = parse_hex(text);
        let len = self.selected_len();
        if bytes.len() == len {
            let db = self.active_db;
            let addr = self.dbs[db].selected;
            self.write_bytes(db, addr, &bytes);
        }
    }

    /// Toggle bit `bit` (0..7) of the byte at the selected address.
    pub fn toggle_bit(&mut self, bit: u8, window: &mut Window, cx: &mut Context<Self>) {
        let db = self.active_db;
        let addr = self.dbs[db].selected;
        let mut byte = self.read_bytes(db, addr, 1).first().copied().unwrap_or(0);
        byte ^= 1 << bit;
        self.write_bytes(db, addr, &[byte]);
        let hex = hex_str(&[byte]);
        self.hex_input
            .update(cx, |s, cx| s.set_value(hex, window, cx));
        cx.notify();
    }

    // ------------------------------------------------------------------
    // server control
    // ------------------------------------------------------------------

    pub fn start_server(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.runtime.is_running() {
            return;
        }
        match self.runtime.start(self.port) {
            Ok(()) => {
                self.status_err = None;
                self.logs.push(crate::model::LogEntry {
                    time: now_ms(),
                    dir: snap7_server::FrameDir::Out,
                    kind: "SERVER".into(),
                    detail: format!("bound on 127.0.0.1:{}", self.port),
                    hex: String::new(),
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
        self.logs.push(crate::model::LogEntry {
            time: now_ms(),
            dir: snap7_server::FrameDir::Out,
            kind: "SERVER".into(),
            detail: "server stopped".into(),
            hex: String::new(),
        });
        cx.notify();
    }

    // ------------------------------------------------------------------
    // polling / sync
    // ------------------------------------------------------------------

    /// Drain pending frame logs from the server thread into the UI model.
    pub fn drain_logs(&mut self) {
        for fl in self.runtime.drain_logs() {
            self.logs.push(frame_log_to_entry(fl));
        }
    }

    pub fn poll_status(&mut self) {
        let st = self.runtime.store.get_status();
        self.clients = st.clients_count;
        self.cpu_run = st.cpu_state == snap7_server::CpuState::Run;
    }

    /// Apply pending CPU-type selection (polled from the select widget).
    pub fn poll_cpu_select(&mut self, cx: &mut Context<Self>) {
        let label: Option<String> = self
            .cpu_select
            .read_with(cx, |s, _| s.selected_value().cloned());
        let Some(label) = label else { return };
        if let Some(cpu) = snap7_server::cpu_type_from_label(&label) {
            if cpu != self.cpu {
                self.cpu = cpu;
                self.runtime.set_cpu_type(cpu);
            }
        }
    }

    /// Apply pending data-type selection (polled from the select widget);
    /// this is what makes "change type -> addresses re-measure length".
    pub fn poll_type_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let label: Option<String> = self
            .type_select
            .read_with(cx, |s, _| s.selected_value().cloned());
        let Some(label) = label else { return };
        let Some(want) = type_from_label(&label, self.dbs[self.active_db].string_len) else {
            return;
        };
        let addr = self.dbs[self.active_db].selected;
        let cur = self
            .dbs[self.active_db]
            .type_at(addr)
            .unwrap_or(S7Type::default());
        if cur != want {
            self.dbs[self.active_db].set_type(addr, want);
            self.sync_widgets(window, cx);
        }
    }

    /// Push the model state into the widget components (address input,
    /// type select, string-length input, hex input).
    pub fn sync_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let db = self.active_db;
        let addr = self.dbs[db].selected;
        let t = self.dbs[db].type_at(addr).unwrap_or_default();
        let len = match t {
            S7Type::Str(_) => self.dbs[db].string_len + 2,
            _ => t.byte_len(),
        };

        // Only re-push when something actually changed.
        if self.synced != (db, addr, len) {
            self.synced = (db, addr, len);

            let addr_text = addr.to_string();
            self.addr_input
                .update(cx, |s, cx| s.set_value(addr_text, window, cx));

            let t_label = t.label();
            self.type_select.update(cx, |s, cx| {
                s.set_selected_value(&t_label, window, cx);
            });

            let sl = self.dbs[db].string_len.to_string();
            self.str_len_input
                .update(cx, |s, cx| s.set_value(sl, window, cx));

            let bytes = self.read_bytes(db, addr, len);
            let hex = hex_str(&bytes);
            self.hex_input
                .update(cx, |s, cx| s.set_value(hex, window, cx));
        }
    }

    pub fn set_active_db(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        if idx != self.active_db {
            self.active_db = idx;
            self.sync_widgets(window, cx);
            cx.notify();
        }
    }
}

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.poll_cpu_select(cx);
        self.poll_type_select(window, cx);

        v_flex()
            .size_full()
            .child(crate::toolbar::render(self, window, cx))
            .child(db_editor::render(self, window, cx))
            .child(log_panel::render(self, window, cx))
    }
}

// ---------------------------------------------------------------------------
// helpers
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

// keep Tab/TabBar imports used in the crate (db_editor uses them) - re-export
pub use gpui_component::tab::{Tab, TabBar};