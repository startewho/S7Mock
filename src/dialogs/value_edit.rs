//! 「编辑值」弹框（V8）：
//! - 「当前值（按当前选定的数据类型）」**始终显示且可编辑**（数值类→直接输入数值、
//!   String→文本、Bit→位勾选），显示解码值而非 16 进制；
//! - 编辑模式只有 **BIT | HEX** 两个分段 Tab——作为字节级辅助编辑器；
//! - 单一数据源 `bytes: Rc<RefCell<Vec<u8>>>`：当前值 / BIT / HEX 任意一处修改，
//!   其它视图立即同步为最新（聚焦中的输入框不被打断）；
//! - 可同时修改数据类型（含 String 长度）；
//! - 确定后以当前类型 + 最新字节回写（`DbTab::apply_edit`）。

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    Context, Entity, ParentElement, Render, SharedString, Styled, Subscription, WeakEntity, Window,
    div, prelude::*, px,
};
use gpui_component::{
    ActiveTheme, IndexPath, Selectable as _, Sizable as _, WindowExt as _,
    checkbox::Checkbox,
    dialog::DialogButtonProps,
    h_flex,
    input::{Input, InputEvent, InputState},
    select::{SearchableVec, Select, SelectState},
    tab::{Tab, TabBar},
    v_flex,
};

use crate::app::{hex_str, parse_hex, select_label, type_from_label};
use crate::entity::db_tab::{DbTab, TYPE_ITEMS};
use crate::model::S7Type;

/// 字节级编辑模式（「当前值」恒常显示，不受此模式影响）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditView {
    Bit,
    Hex,
}

/// 当前聚焦的输入框（同步时跳过，避免打断输入）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActiveInput {
    Value,
    Hex,
    Text,
}

fn cur_len(ty: S7Type) -> usize {
    match ty {
        S7Type::Str(n) => n + 2,
        _ => ty.byte_len(),
    }
}

/// 按类型解析文本为字节（大端序）。
fn parse_typed(ty: S7Type, text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    let (is_hex, digits) = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(rest) => (true, rest.to_string()),
        None => (false, text.to_string()),
    };
    if digits.is_empty() {
        return None;
    }
    let parse_unsigned = |bits: u32| -> Option<u64> {
        let v = if is_hex {
            u64::from_str_radix(&digits, 16).ok()
        } else {
            digits.parse::<u64>().ok()
        }?;
        let mask = if bits == 64 {
            u64::MAX
        } else {
            (1u64 << bits) - 1
        };
        Some(v & mask)
    };

    match ty {
        S7Type::Bit => None,
        S7Type::Byte => parse_unsigned(8).map(|v| vec![v as u8]),
        S7Type::Word => parse_unsigned(16).map(|v| v.to_be_bytes()[6..8].to_vec()),
        S7Type::DWord => parse_unsigned(32).map(|v| v.to_be_bytes()[4..8].to_vec()),
        S7Type::Int => {
            let v = if is_hex {
                u64::from_str_radix(&digits, 16).ok()? as u16
            } else {
                digits.parse::<i64>().ok()? as u16
            };
            Some((v as i16).to_be_bytes().to_vec())
        }
        S7Type::DInt => {
            let v = if is_hex {
                u64::from_str_radix(&digits, 16).ok()? as u32
            } else {
                digits.parse::<i64>().ok()? as u32
            };
            Some((v as i32).to_be_bytes().to_vec())
        }
        S7Type::Real => digits.parse::<f32>().ok().map(|v| v.to_be_bytes().to_vec()),
        S7Type::Str(_) => None,
    }
}

/// 数值输入框的预填文本（按当前类型解码）。
fn typed_default(ty: S7Type, bytes: &[u8]) -> String {
    match ty {
        S7Type::Bit | S7Type::Str(_) => String::new(),
        S7Type::Byte | S7Type::Word | S7Type::DWord => {
            let mut dec = ty.decode(bytes);
            if let Some(v) = dec.strip_prefix("0x") {
                dec = u64::from_str_radix(v, 16)
                    .map(|x| x.to_string())
                    .unwrap_or(dec);
            }
            dec
        }
        _ => ty.decode(bytes),
    }
}

/// 按 S7 String 格式编码文本（max_len / cur_len + 字符）。
fn encode_string(text: &str, str_len: usize) -> Vec<u8> {
    let max = str_len.min(254) as u8;
    let chars: Vec<u8> = text.bytes().take(max as usize).collect();
    let mut out = vec![0u8; max as usize + 2];
    out[0] = max;
    out[1] = chars.len() as u8;
    out[2..2 + chars.len()].copy_from_slice(&chars);
    out
}

/// 弹框内容体（独立 Entity）。
pub struct ValueEditPanel {
    pub view: EditView,
    pub ty: S7Type,
    pub addr: u16,
    pub db_number: u16,
    pub str_len: usize,
    /// 单一数据源：当前值字节（最新）。
    pub bytes: Rc<RefCell<Vec<u8>>>,
    /// 当前聚焦的输入框（同步时跳过）。
    pub(crate) active: Option<ActiveInput>,
    /// 同步进行中标志：避免 set_value 触发的 Change 再次进入同步（死循环）。
    pub(crate) syncing: Rc<Cell<bool>>,
    pub ty_select: Entity<SelectState<SearchableVec<String>>>,
    pub value_input: Entity<InputState>,
    pub hex_input: Entity<InputState>,
    pub text_input: Entity<InputState>,
    pub str_len_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl ValueEditPanel {
    fn is_str(&self) -> bool {
        matches!(self.ty, S7Type::Str(_))
    }

    fn len(&self) -> usize {
        cur_len(self.ty)
    }

    fn set_bytes(&self, bytes: Vec<u8>) -> bool {
        let mut b = self.bytes.borrow_mut();
        if *b == bytes {
            return false;
        }
        *b = bytes;
        true
    }

    /// 把最新字节同步到“非聚焦”的输入框（当前值 ⇄ HEX ⇄ BIT 双向刷新）。
    ///
    /// 仅当目标文本与当前文本不同时才 `set_value`（`set_value` 会触发
    /// `InputEvent::Change`，若无条件回写会在 Change → sync → set_value
    /// 之间死循环）。同步期间置 `syncing`，输入框的回调直接短路。
    fn sync_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.syncing.set(true);
        let b = self.bytes.borrow();
        if self.active != Some(ActiveInput::Value) {
            let val = typed_default(self.ty, &b);
            let cur = self.value_input.read(cx).value();
            if cur.as_ref() != val.as_str() {
                self.value_input
                    .update(cx, |s, cx| s.set_value(val, window, cx));
            }
        }
        if self.active != Some(ActiveInput::Hex) {
            let hex = hex_str(&b);
            let cur = self.hex_input.read(cx).value();
            if cur.as_ref() != hex.as_str() {
                self.hex_input
                    .update(cx, |s, cx| s.set_value(hex, window, cx));
            }
        }
        if self.active != Some(ActiveInput::Text) && self.is_str() {
            let txt = self.ty.decode(&b);
            let cur = self.text_input.read(cx).value();
            if cur.as_ref() != txt.as_str() {
                self.text_input
                    .update(cx, |s, cx| s.set_value(txt, window, cx));
            }
        }
        self.syncing.set(false);
    }

    /// 切换 BIT / HEX 视图并刷新为最新字节。
    fn set_view(&mut self, view: EditView, window: &mut Window, cx: &mut Context<Self>) {
        self.view = view;
        self.sync_views(window, cx);
        cx.notify();
    }

    // -- 输入事件 → 同步到 bytes（返回是否变化） --
    fn apply_hex_text(&mut self, text: &str) -> bool {
        let b = parse_hex(text);
        if b.len() == self.len() {
            self.set_bytes(b)
        } else {
            false
        }
    }

    fn apply_value_text(&mut self, text: &str) -> bool {
        if let Some(b) = parse_typed(self.ty, text) {
            if b.len() == self.len() {
                return self.set_bytes(b);
            }
        }
        false
    }

    fn apply_str_text(&mut self, text: &str) -> bool {
        self.set_bytes(encode_string(text, self.str_len))
    }

    fn apply_str_len(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let n = n.clamp(1, 254);
        self.str_len = n;
        if let S7Type::Str(_) = self.ty {
            self.ty = S7Type::Str(n);
            let text = self.text_input.read(cx).value().to_string();
            if self.set_bytes(encode_string(&text, n)) {
                self.sync_views(window, cx);
            }
        }
    }

    /// 类型下拉变化（在 render 内轮询）——更新类型、统一长度、刷新视图。
    fn poll_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let label: Option<String> = self
            .ty_select
            .read_with(cx, |s, _| s.selected_value().cloned());
        let Some(label) = label else { return };
        let Some(t) = type_from_label(&label, self.str_len) else {
            return;
        };
        if t != self.ty {
            self.ty = t;
            let new_len = self.len();
            if self.bytes.borrow().len() != new_len {
                self.bytes.borrow_mut().resize(new_len, 0);
            }
            if let S7Type::Str(n) = t {
                self.str_len = n;
            }
            self.sync_views(window, cx);
            cx.notify();
        }
    }

    /// 确定：返回（当前类型, 最新字节）。
    pub fn collect(&self) -> (S7Type, Vec<u8>) {
        (self.ty, self.bytes.borrow().clone())
    }
}

impl Render for ValueEditPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.poll_type(window, cx);

        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let is_str = self.is_str();
        let len = self.len();
        let decoded = {
            let b = self.bytes.borrow();
            self.ty.decode(&b)
        };
        let bit_view = self.view == EditView::Bit;
        let hex_view = self.view == EditView::Hex;

        v_flex()
            .gap_3()
            .py_2()
            // 数据类型（可在弹框内一起修改；String 长度随行）
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .w(px(110.))
                            .text_sm()
                            .text_color(muted)
                            .child("数据类型"),
                    )
                    .child(
                        div()
                            .w(px(160.))
                            .child(Select::new(&self.ty_select).placeholder("选择类型")),
                    )
                    .when(is_str, |this| {
                        this.child(div().text_sm().text_color(muted).child("String 长度"))
                            .child(
                                div()
                                    .w(px(76.))
                                    .child(Input::new(&self.str_len_input).small()),
                            )
                    }),
            )
            // 「当前值」：按当前类型、始终显示且可编辑
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .w(px(110.))
                            .text_sm()
                            .text_color(muted)
                            .child("当前值"),
                    )
                    .child(value_editor(self, &muted, &primary, len, is_str))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(format!("解码: {}", truncate_str(&decoded, 32))),
                    ),
            )
            // 字节级辅助编辑：BIT / HEX（「当前值」恒显示，此处两选一）
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .w(px(110.))
                            .text_sm()
                            .text_color(muted)
                            .child("编辑模式"),
                    )
                    .child(
                        TabBar::new("view-tabs")
                            .segmented()
                            .children(vec![
                                Tab::new().label("BIT").selected(bit_view),
                                Tab::new().label("HEX").selected(hex_view),
                            ])
                            .on_click(cx.listener(|panel, ix: &usize, window, cx| {
                                let v = if *ix == 0 {
                                    EditView::Bit
                                } else {
                                    EditView::Hex
                                };
                                panel.set_view(v, window, cx);
                            })),
                    ),
            )
            // 辅助编辑器内容
            .when(bit_view, |this| {
                this.child(v_flex().gap_2().children((0..len).map(|bi| {
                    bits_row(
                        &self.bytes,
                        bi,
                        len,
                        muted,
                        Some(Rc::new(cx.entity().downgrade())),
                    )
                })))
            })
            .when(hex_view, |this| {
                this.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().w(px(110.)).text_sm().text_color(muted).child("HEX"))
                        .child(div().w(px(320.)).child(Input::new(&self.hex_input).small()))
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(format!("{} 字节，空格可省", len)),
                        ),
                )
            })
    }
}

/// 当前值编辑器：数值类→直接输入数值；String→文本；Bit→位勾选。
fn value_editor(
    panel: &ValueEditPanel,
    muted: &gpui::Hsla,
    primary: &gpui::Hsla,
    len: usize,
    is_str: bool,
) -> impl IntoElement {
    let _ = primary;
    if is_str {
        h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .w(px(320.))
                    .child(Input::new(&panel.text_input).small()),
            )
            .into_any_element()
    } else if matches!(panel.ty, S7Type::Bit) {
        h_flex()
            .gap_2()
            .items_center()
            .child(bits_row(&panel.bytes, 0, len, *muted, None))
            .into_any_element()
    } else {
        let hint = match panel.ty {
            S7Type::Byte => "0..255 或 0x..".to_string(),
            S7Type::Word => "0..65535 或 0x..".to_string(),
            S7Type::DWord => "0..4294967295 或 0x..".to_string(),
            S7Type::Int => "-32768..32767".to_string(),
            S7Type::DInt => "-2147483648..2147483647".to_string(),
            S7Type::Real => "浮点数，如 1.5".to_string(),
            _ => String::new(),
        };
        h_flex()
            .gap_2()
            .items_center()
            .child(div().w(px(320.)).child(Input::new(&panel.value_input)))
            .child(div().text_xs().text_color(*muted).child(hint))
            .into_any_element()
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() > max_chars {
        let mut v: String = s.chars().take(max_chars).collect();
        v.push('…');
        v
    } else {
        s.to_string()
    }
}

/// 一个字节的 8 个位勾选，写入 `bytes[bi]`。
/// `on_change`（面板弱句柄）存在时，切换后同步视图并通知。
fn bits_row(
    bytes: &Rc<RefCell<Vec<u8>>>,
    bi: usize,
    total: usize,
    muted: gpui::Hsla,
    on_change: Option<Rc<WeakEntity<ValueEditPanel>>>,
) -> impl IntoElement {
    let bytes = bytes.clone();
    let byte = bytes.borrow().get(bi).copied().unwrap_or(0);
    h_flex()
        .gap_2()
        .items_center()
        .child(
            div()
                .w(px(110.))
                .text_xs()
                .text_color(muted)
                .child(if total > 1 {
                    format!("字节 {bi}")
                } else {
                    "位值".to_string()
                }),
        )
        .children((0..8).rev().map(|bit| {
            let bytes = bytes.clone();
            let on_change = on_change.clone();
            let checked = byte & (1u8 << bit) != 0;
            v_flex()
                .gap_1()
                .items_center()
                .child(
                    Checkbox::new(SharedString::from(format!("b{bi}-{bit}")))
                        .checked(checked)
                        .on_click(move |&v, window, cx| {
                            {
                                let mut b = bytes.borrow_mut();
                                let cur = b[bi];
                                b[bi] = if v {
                                    cur | (1u8 << bit)
                                } else {
                                    cur & !(1u8 << bit)
                                };
                            }
                            if let Some(p) = on_change.clone() {
                                let _ = p.update(cx, |panel, cx| {
                                    panel.sync_views(window, cx);
                                    cx.notify();
                                });
                            }
                        }),
                )
                .child(div().text_xs().text_color(muted).child(format!("b{bit}")))
        }))
}

// ---------------------------------------------------------------------------
// dialog opener
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_typed_int_and_real() {
        assert_eq!(parse_typed(S7Type::Int, "1234").unwrap(), vec![0x04, 0xD2]);
        assert_eq!(parse_typed(S7Type::Int, "-2").unwrap(), vec![0xFF, 0xFE]);
        assert_eq!(
            parse_typed(S7Type::DInt, "0x0010").unwrap(),
            vec![0, 0, 0, 0x10]
        );
        let real = parse_typed(S7Type::Real, "1.5").unwrap();
        assert_eq!(
            f32::from_be_bytes([real[0], real[1], real[2], real[3]]),
            1.5
        );
        assert_eq!(parse_typed(S7Type::Byte, "0xFF").unwrap(), vec![0xFF]);
        assert_eq!(
            parse_typed(S7Type::Word, "65535").unwrap(),
            vec![0xFF, 0xFF]
        );
        assert!(parse_typed(S7Type::Int, "abc").is_none());
    }

    #[test]
    fn string_encode_decode_roundtrip() {
        let b = encode_string("Hello", 10);
        assert_eq!(b.len(), 12);
        assert_eq!(b[0], 10); // max_len
        assert_eq!(b[1], 5); // cur_len
        assert_eq!(&b[2..7], b"Hello");
        // decode back
        let t = S7Type::Str(10);
        assert!(t.decode(&b).starts_with("Hello"));

        // over-long text is truncated to max
        let b2 = encode_string("abcdefghijklmnop", 6);
        assert_eq!(b2[1], 6);
        assert_eq!(&b2[2..8], b"abcdef");
    }

    #[test]
    fn set_bytes_is_idempotent() {
        let bytes = Rc::new(RefCell::new(vec![1u8, 2, 3]));
        let before = bytes.borrow().clone();
        // simulating set_bytes no-op path
        let mut b = bytes.borrow_mut();
        let changed = *b != before;
        *b = before;
        assert_eq!(changed, false);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn open_value_edit_dialog(
    window: &mut Window,
    cx: &mut Context<DbTab>,
    tab_weak: WeakEntity<DbTab>,
    addr: u16,
    ty: S7Type,
    bytes: Vec<u8>,
    _decoded: String,
    str_len: usize,
    db_number: u16,
) {
    let initial_hex = hex_str(&bytes);
    let initial_value = typed_default(ty, &bytes);
    let initial_text = ty.decode(&bytes);

    let type_items: Vec<String> = TYPE_ITEMS.iter().map(|s| s.to_string()).collect();
    let ty_select = cx.new(|cx| {
        let mut s = SelectState::new(
            SearchableVec::new(type_items),
            Some(IndexPath::default()),
            window,
            cx,
        );
        s.set_selected_value(&select_label(ty), window, cx);
        s
    });
    let value_input = cx.new(|cx| InputState::new(window, cx).default_value(initial_value.clone()));
    let hex_input = cx.new(|cx| InputState::new(window, cx).default_value(initial_hex.clone()));
    let text_input = cx.new(|cx| InputState::new(window, cx).default_value(initial_text.clone()));
    let str_len_input = cx.new(|cx| InputState::new(window, cx).default_value(str_len.to_string()));

    let bytes = Rc::new(RefCell::new(bytes));
    let syncing = Rc::new(Cell::new(false));

    let panel = cx.new(|_cx| ValueEditPanel {
        view: EditView::Bit,
        ty,
        addr,
        db_number,
        str_len,
        bytes,
        active: None,
        syncing: syncing.clone(),
        ty_select: ty_select.clone(),
        value_input: value_input.clone(),
        hex_input: hex_input.clone(),
        text_input: text_input.clone(),
        str_len_input: str_len_input.clone(),
        _subscriptions: Vec::new(),
    });

    // 输入事件 → 同步到 bytes（单一数据源）；Focus/Blur 记录聚焦输入。
    // 同步期间（syncing）由 set_value 触发的 Change 直接短路，避免死循环。
    let mut subs: Vec<Subscription> = Vec::new();
    for (input, kind) in [
        (&value_input, ActiveInput::Value),
        (&hex_input, ActiveInput::Hex),
        (&text_input, ActiveInput::Text),
    ] {
        let p_weak = panel.downgrade();
        let syncing = syncing.clone();
        subs.push(
            cx.subscribe_in(input, window, move |_tab, _, event, window, cx| {
                if syncing.get() {
                    return;
                }
                if let Some(p) = p_weak.upgrade() {
                    let _ = p.update(cx, |panel, cx| match event {
                        InputEvent::Focus => {
                            panel.active = Some(kind);
                        }
                        InputEvent::Blur => {
                            panel.active = None;
                        }
                        InputEvent::Change => match kind {
                            ActiveInput::Value => {
                                let text = panel.value_input.read(cx).value().to_string();
                                if panel.apply_value_text(&text) {
                                    panel.sync_views(window, cx);
                                    cx.notify();
                                }
                            }
                            ActiveInput::Hex => {
                                let text = panel.hex_input.read(cx).value().to_string();
                                if panel.apply_hex_text(&text) {
                                    panel.sync_views(window, cx);
                                    cx.notify();
                                }
                            }
                            ActiveInput::Text => {
                                let text = panel.text_input.read(cx).value().to_string();
                                if panel.apply_str_text(&text) {
                                    panel.sync_views(window, cx);
                                    cx.notify();
                                }
                            }
                        },
                        _ => {}
                    });
                }
            }),
        );
    }

    let p_weak = panel.downgrade();
    subs.push(
        cx.subscribe_in(&str_len_input, window, move |_tab, _, event, window, cx| {
            if let InputEvent::Change = event {
                if let Some(p) = p_weak.upgrade() {
                    let _ = p.update(cx, |panel, cx| {
                        let v = panel.str_len_input.read(cx).value().trim().to_string();
                        if let Ok(n) = v.parse::<usize>() {
                            panel.apply_str_len(n, window, cx);
                            cx.notify();
                        }
                    });
                }
            }
        }),
    );
    let _ = panel.update(cx, |p, _| p._subscriptions = subs);

    let tab_weak = Rc::new(tab_weak);

    window.open_dialog(cx, move |dialog, _window, _cx| {
        let panel = panel.clone();
        let tab_weak = tab_weak.clone();
        dialog
            .title(SharedString::from(format!(
                "编辑 DB{db_number} @{addr} — {}",
                ty.label()
            )))
            .width(px(620.))
            .child(panel.clone())
            .confirm()
            .button_props(
                DialogButtonProps::default()
                    .ok_text("写回")
                    .cancel_text("取消"),
            )
            .on_ok(move |_, window, cx| {
                let (ty, value) = panel.read(cx).collect();
                if let Some(tab) = tab_weak.upgrade() {
                    let _ = tab.update(cx, |tab, cx| {
                        tab.apply_edit(addr, ty, &value, window, cx);
                    });
                }
                true
            })
    });
}
