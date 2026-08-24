//! One DB page as an independent entity: owns its address-type model, the
//! gpui-component `Table` state (virtualized full list) and all widget
//! components (address input / type select / string-length input) plus a
//! clone of the shared `DataStore`. State survives tab switches because the
//! entity is kept alive by the root App.

use gpui::{Context, Entity, Render, Subscription, Window, prelude::*};
use gpui_component::{
    IndexPath,
    input::{InputEvent, InputState},
    select::{SearchableVec, SelectState},
    table::{TableState, TableEvent},
};
use snap7_server::DataStore;

use crate::dialogs::type_define::open_type_define_dialog;
use crate::dialogs::value_edit::open_value_edit_dialog;
use crate::entity::db_editor_view::DbTableDelegate;
use crate::model::{DbModel, S7Type};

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

    /// The virtualized value table.
    pub table_state: Entity<TableState<DbTableDelegate>>,

    /// Guards against re-opening the String length dialog on every render
    /// while the inline type select still shows "String".
    pub string_dialog_pending: bool,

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

        // Table delegate reads live from this entity through the weak handle.
        let tab_weak = cx.entity().downgrade();
        let table_state =
            cx.new(|cx| TableState::new(DbTableDelegate::new(tab_weak), window, cx));

        let mut this = Self {
            db_number,
            model: DbModel::default(),
            store,
            addr_input,
            type_select,
            str_len_input,
            table_state,
            string_dialog_pending: false,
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

        // Table row selection / double-click drive the DbTab model.
        this._subscriptions.push(cx.subscribe_in(
            &this.table_state,
            window,
            |tab, _, event, window, cx| match event {
                TableEvent::SelectRow(row) => {
                    tab.on_table_select(*row, window, cx);
                }
                TableEvent::DoubleClickedRow(row) => {
                    let a = *row as u16;
                    if matches!(tab.model.type_at(a), Some(S7Type::Str(_))) {
                        // String 需要弹框修改（长度）。
                        tab.request_string_define(a, window, cx);
                    } else {
                        tab.open_edit_dialog(a, window, cx);
                    }
                }
                _ => {}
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
        self.model.len_at(self.model.selected)
    }

    pub fn read_bytes(&self, addr: u16, len: usize) -> Vec<u8> {
        self.store
            .read_bytes(self.db_number, addr as u32, len as u32)
    }

    pub fn write_bytes(&self, addr: u16, data: &[u8]) {
        self.store
            .write_bytes(self.db_number, addr as u32, data);
    }

    /// Resolve the definition group start for an address: editing/type
    /// changes always apply to the whole group (fixes Word's second byte
    /// bug — the edited range must be `[start, start+len)`).
    pub fn group_start(&self, addr: u16) -> u16 {
        self.model.group_at(addr).map(|(s, _)| s).unwrap_or(addr)
    }

    // ------------------------------------------------------------------
    // actions
    // ------------------------------------------------------------------

    /// Select an address (from the address bar / buttons), sync widgets and
    /// move the table selection + scroll to that row.
    pub fn select_address(&mut self, addr: u16, window: &mut Window, cx: &mut Context<Self>) {
        self.model.selected = addr.min(1999);
        self.sync_widgets(window, cx);
        let ix = self.model.selected as usize;
        self.table_state.update(cx, |st, cx| {
            st.set_selected_row(ix, cx);
            st.scroll_to_row(ix, cx);
        });
        cx.notify();
    }

    /// Row selected inside the table.
    pub fn on_table_select(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let addr = (row as u16).min(1999);
        if addr != self.model.selected {
            self.model.selected = addr;
            self.sync_widgets(window, cx);
            cx.notify();
        }
    }

    pub fn apply_addr(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.trim();
        if let Ok(addr) = text.parse::<u16>() {
            if (addr.min(1999)) != self.model.selected {
                self.select_address(addr, window, cx);
            }
        }
    }

    pub fn nudge_addr(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        let next = (self.model.selected as i32 + delta).clamp(0, 1999) as u16;
        if next != self.model.selected {
            self.select_address(next, window, cx);
        }
    }

    /// Apply a definition from the type dropdown to the selected address.
    ///
    /// Fixed-length types are applied directly (at the definition group
    /// start); String needs its length, so it opens the define dialog
    /// (deferred to the next frame to avoid opening during render).
    pub fn apply_pending_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let label: Option<String> = self
            .type_select
            .read_with(cx, |s, _| s.selected_value().cloned());
        let Some(label) = label else { return };

        if label == "String" {
            if !self.string_dialog_pending {
                self.string_dialog_pending = true;
                let addr = self.model.selected;
                let t = self.model.type_at(addr).unwrap_or_default();
                let dl = crate::app::select_label(t);
                let sl = self.model.string_len;
                cx.on_next_frame(window, move |_tab, window, cx| {
                    open_type_define_dialog(
                        window,
                        cx,
                        cx.entity().downgrade(),
                        addr,
                        dl,
                        sl,
                    );
                });
            }
            return;
        }
        self.string_dialog_pending = false;

        let Some(t) = crate::app::type_from_label(&label, self.model.string_len) else {
            return;
        };
        // Apply at the group start so the whole definition keeps its range.
        let addr = self.group_start(self.model.selected);
        let cur = self.model.type_at(addr).unwrap_or_default();
        if cur != t {
            self.model.set_type(addr, t);
            self.sync_widgets(window, cx);
            cx.notify();
        }
    }

    /// Apply a definition coming from the type-definition dialog.
    pub fn apply_definition(
        &mut self,
        addr: u16,
        t: S7Type,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let S7Type::Str(n) = t {
            self.model.string_len = n;
        }
        self.model.set_type(addr, t);
        self.select_address(addr, window, cx);
        cx.notify();
    }

    /// Inline type change from the table's type dropdown (fixed-length types
    /// only; String goes through the define dialog).
    pub fn set_type_inline(
        &mut self,
        addr: u16,
        t: S7Type,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let addr = self.group_start(addr);
        if let S7Type::Str(n) = t {
            self.model.string_len = n;
        }
        self.model.set_type(addr, t);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    /// Open the define dialog for a String definition at `addr`
    /// (click / double-click on the 数据类型 cell).
    pub fn request_string_define(&mut self, addr: u16, window: &mut Window, cx: &mut Context<Self>) {
        self.select_address(addr, window, cx);
        self.open_define_dialog(window, cx);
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

    /// Toggle bit `bit` (0..7) of the byte at address `addr` (inline 勾选).
    pub fn toggle_bit(&mut self, addr: u16, bit: u8, _window: &mut Window, cx: &mut Context<Self>) {
        let mut byte = self.read_bytes(addr, 1).first().copied().unwrap_or(0);
        byte ^= 1 << bit;
        self.write_bytes(addr, &[byte]);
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

    /// Open the value-edit dialog for the given address: resolves the
    /// covering definition group start, auto-reads the bytes according to
    /// the type, supports Bit/HEX mode switching and type changes, and
    /// writes back on confirm.
    pub fn open_edit_dialog(&mut self, addr: u16, window: &mut Window, cx: &mut Context<Self>) {
        let addr = self.group_start(addr);
        let weak = cx.entity().downgrade();
        let ty = self.model.type_at(addr).unwrap_or_default();
        let len = match ty {
            S7Type::Str(n) => n + 2,
            _ => ty.byte_len(),
        };
        let bytes = self.read_bytes(addr, len);
        let decoded = ty.decode(&bytes);
        // String length comes from the stored definition (keeps user's choice).
        let str_len = match ty {
            S7Type::Str(n) => n,
            _ => self.model.string_len,
        };
        open_value_edit_dialog(
            window, cx, weak, addr, ty, bytes, decoded, str_len, self.db_number,
        );
    }

    /// Apply an edit coming from the value-edit dialog: writes the type
    /// definition AND the value bytes at `addr`.
    pub fn apply_edit(
        &mut self,
        addr: u16,
        ty: S7Type,
        bytes: &[u8],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let S7Type::Str(n) = ty {
            self.model.string_len = n;
        }
        self.model.set_type(addr, ty);
        self.write_bytes(addr, bytes);
        self.select_address(addr, window, cx);
        cx.notify();
    }

    /// Push model state into the widget components.
    pub fn sync_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let addr = self.model.selected;
        let len = self.model.len_at(addr);

        if self.synced != (self.db_number, addr, len) {
            self.synced = (self.db_number, addr, len);

            let addr_text = addr.to_string();
            self.addr_input
                .update(cx, |s, cx| s.set_value(addr_text, window, cx));

            let t = self.model.type_at(addr).unwrap_or_default();
            let t_label = crate::app::select_label(t);
            self.type_select.update(cx, |s, cx| {
                s.set_selected_value(&t_label, window, cx);
            });

            let sl = self.model.string_len.to_string();
            self.str_len_input
                .update(cx, |s, cx| s.set_value(sl, window, cx));
        }
    }
}

impl Render for DbTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.apply_pending_type(window, cx);
        crate::entity::db_editor_view::render(self, window, cx)
    }
}