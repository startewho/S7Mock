//! One DB page as an independent entity: owns its address-type model, all
//! widget components (address input / type select / string-length input /
//! hex input) and a clone of the shared `DataStore`. State survives tab
//! switches because the entity is kept alive by the root App.

use gpui::{Context, Entity, Render, Subscription, Window, prelude::*};
use gpui_component::{
    IndexPath,
    input::{InputEvent, InputState},
    select::{SearchableVec, SelectState},
};
use snap7_server::DataStore;

use crate::dialogs::type_define::open_type_define_dialog;
use crate::model::{DbModel, S7Type};
use crate::app::hex_str;

/// Selectable type names offered in the type dropdown and the dialog.
pub const TYPE_ITEMS: [&str; 8] = [
    "Bit", "Byte", "Word", "DWord", "Int", "DInt", "Real", "String",
];

pub struct DbTab {
    pub db_number: u16,
    pub model: DbModel,
    pub store: DataStore,

    pub addr_input: Entity<InputState>,
    pub type_select: Entity<SelectState<SearchableVec<String>>>,
    pub str_len_input: Entity<InputState>,
    pub hex_input: Entity<InputState>,

    /// (db, addr, len) last synced into widgets.
    pub synced: (u16, u16, usize),
    _subscriptions: Vec<Subscription>,
}

impl DbTab {
    pub fn new(
        db_number: u16,
        store: DataStore,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let addr_input = cx.new(|cx| InputState::new(window, cx).default_value("0"));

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

        let str_len_input = cx.new(|cx| InputState::new(window, cx).default_value("10"));
        let hex_input = cx.new(|cx| InputState::new(window, cx).default_value("00"));

        let mut this = Self {
            db_number,
            model: DbModel::default(),
            store,
            addr_input,
            type_select,
            str_len_input,
            hex_input,
            synced: (u16::MAX, u16::MAX, usize::MAX),
            _subscriptions: Vec::new(),
        };

        // Address input: live navigation with auto type/length followers.
        this._subscriptions.push(cx.subscribe_in(
            &this.addr_input,
            window,
            |tab, _, event, window, cx| {
                if let InputEvent::Change | InputEvent::PressEnter { .. } = event {
                    let v = tab.addr_input.read(cx).value().to_string();
                    tab.apply_addr(&v, window, cx);
                }
            },
        ));

        // String length input.
        this._subscriptions.push(cx.subscribe_in(
            &this.str_len_input,
            window,
            |tab, _, event, window, cx| {
                if let InputEvent::Change = event {
                    let v = tab.str_len_input.read(cx).value().trim().to_string();
                    if let Ok(n) = v.parse::<usize>() {
                        tab.model.string_len = n.clamp(1, 254);
                        tab.reapply_selected_type(window, cx);
                    }
                }
            },
        ));

        // Hex value input: write-through to the store when byte count matches.
        this._subscriptions.push(cx.subscribe_in(
            &this.hex_input,
            window,
            |tab, _, event, _window, cx| {
                if let InputEvent::Change = event {
                    let v = tab.hex_input.read(cx).value().to_string();
                    tab.apply_hex(&v);
                }
            },
        ));

        this
    }

    // ------------------------------------------------------------------
    // data access
    // ------------------------------------------------------------------

    pub fn addr(&self) -> u16 {
        self.model.selected
    }

    /// Type covering the selected address (auto by range).
    pub fn selected_type(&self) -> S7Type {
        self.model.type_at(self.model.selected).unwrap_or_default()
    }

    /// Byte length of the selected value (auto by type).
    pub fn selected_len(&self) -> usize {
        match self.selected_type() {
            S7Type::Str(_) => self.model.string_len + 2,
            t => t.byte_len(),
        }
    }

    pub fn read_bytes(&self, addr: u16, len: usize) -> Vec<u8> {
        self.store
            .read_bytes(self.db_number, addr as u32, len as u32)
    }

    pub fn write_bytes(&self, addr: u16, data: &[u8]) {
        self.store
            .write_bytes(self.db_number, addr as u32, data);
    }

    // ------------------------------------------------------------------
    // actions
    // ------------------------------------------------------------------

    pub fn select_addr(&mut self, addr: u16, window: &mut Window, cx: &mut Context<Self>) {
        self.model.selected = addr.min(1999);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    pub fn apply_addr(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.trim();
        if let Ok(addr) = text.parse::<u16>() {
            if self.model.selected != addr {
                self.model.selected = addr.min(1999);
                self.sync_widgets(window, cx);
                cx.notify();
            }
        }
    }

    pub fn nudge_addr(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        let next = (self.model.selected as i32 + delta).clamp(0, 1999) as u16;
        if next != self.model.selected {
            self.model.selected = next;
            self.sync_widgets(window, cx);
            cx.notify();
        }
    }

    /// Apply a definition from the type dropdown to the selected address.
    pub fn apply_pending_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let label: Option<String> = self
            .type_select
            .read_with(cx, |s, _| s.selected_value().cloned());
        let Some(label) = label else { return };
        let Some(t) = crate::app::type_from_label(&label, self.model.string_len) else {
            return;
        };
        let addr = self.model.selected;
        let cur = self.model.type_at(addr).unwrap_or_default();
        if cur != t {
            self.model.set_type(addr, t);
            self.sync_widgets(window, cx);
            cx.notify();
        }
    }

    /// Apply a definition coming from the type-definition dialog.
    pub fn apply_definition(&mut self, addr: u16, t: S7Type, window: &mut Window, cx: &mut Context<Self>) {
        self.select_addr(addr, window, cx);
        self.model.set_type(addr, t);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    pub fn clear_type(&mut self, addr: u16, window: &mut Window, cx: &mut Context<Self>) {
        self.model.clear_type(addr);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    pub fn reapply_selected_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let addr = self.model.selected;
        let n = self.model.string_len;
        if let Some(S7Type::Str(_)) = self.model.types.get(&addr) {
            self.model.types.insert(addr, S7Type::Str(n));
        }
        self.sync_widgets(window, cx);
        cx.notify();
    }

    pub fn toggle_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model.mode = self.model.mode.toggle();
        self.sync_widgets(window, cx);
        cx.notify();
    }

    /// Write-through hex edit (called on every keystroke; only applied when
    /// the byte count matches the selected type length).
    pub fn apply_hex(&mut self, text: &str) {
        let bytes = crate::app::parse_hex(text);
        if bytes.len() == self.selected_len() {
            let addr = self.model.selected;
            self.write_bytes(addr, &bytes);
        }
    }

    /// Toggle bit `bit` (0..7) of the byte at the selected address.
    pub fn toggle_bit(&mut self, bit: u8, window: &mut Window, cx: &mut Context<Self>) {
        let addr = self.model.selected;
        let mut byte = self.read_bytes(addr, 1).first().copied().unwrap_or(0);
        byte ^= 1 << bit;
        self.write_bytes(addr, &[byte]);
        let hex = hex_str(&[byte]);
        self.hex_input
            .update(cx, |s, cx| s.set_value(hex, window, cx));
        cx.notify();
    }

    /// Open the type-definition dialog pre-filled from the current selection.
    pub fn open_define_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let addr = self.model.selected;
        let t = self.model.type_at(addr).unwrap_or_default();
        let label = crate::app::select_label(t);
        let str_len = self.model.string_len;
        open_type_define_dialog(window, cx, weak, addr, label, str_len);
    }

    /// Push model state into the widget components.
    pub fn sync_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let addr = self.model.selected;
        let t = self.model.type_at(addr).unwrap_or_default();
        let len = match t {
            S7Type::Str(_) => self.model.string_len + 2,
            _ => t.byte_len(),
        };

        if self.synced != (self.db_number, addr, len) {
            self.synced = (self.db_number, addr, len);

            let addr_text = addr.to_string();
            self.addr_input
                .update(cx, |s, cx| s.set_value(addr_text, window, cx));

            let t_label = crate::app::select_label(t);
            self.type_select.update(cx, |s, cx| {
                s.set_selected_value(&t_label, window, cx);
            });

            let sl = self.model.string_len.to_string();
            self.str_len_input
                .update(cx, |s, cx| s.set_value(sl, window, cx));

            let bytes = self.read_bytes(addr, len);
            let hex = hex_str(&bytes);
            self.hex_input
                .update(cx, |s, cx| s.set_value(hex, window, cx));
        }
    }
}

impl Render for DbTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.apply_pending_type(window, cx);
        crate::entity::db_editor_view::render(self, window, cx)
    }
}