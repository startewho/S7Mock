//! 「编辑值」弹框：打开时按目标地址的**数据类型自动读取** len 字节并
//! 展示当前值（解码显示，非 16 进制）。支持：
//! - 同时修改数据类型（下拉，String 长度可设）；
//! - **BIT ⇄ HEX 分段切换**（segmented TabBar）：Byte/Bit 默认 BIT，其余默认 HEX；
//! - BIT：值内每个字节一行 8 个 Checkbox；HEX：String → 文本直接输入、其余 → HEX 输入。
//! 确定后 `collect()` 组包并连同类型回写共享 `DataStore`。

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, Context, Entity, ParentElement, Render, SharedString, Styled, WeakEntity, Window, div, px,
    prelude::*,
};
use gpui_component::{
    ActiveTheme, IndexPath, Selectable as _, Sizable as _, WindowExt as _,
    checkbox::Checkbox,
    dialog::DialogButtonProps,
    input::{Input, InputState},
    select::{SearchableVec, Select, SelectState},
    tab::{Tab, TabBar},
    h_flex, v_flex,
};

use crate::app::{hex_str, parse_hex, select_label, type_from_label};
use crate::entity::db_tab::{DbTab, TYPE_ITEMS};
use crate::model::S7Type;

/// Presentation mode inside the value-edit dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueMode {
    /// 数值模式：按当前类型直接输入值（Int/DInt 十进制、Real 浮点、
    /// Byte/Word/DWord 十进制或 0x 十六进制、String 文本、Bit 位勾选）。
    Value,
    Bit,
    Hex,
}

fn cur_len(ty: S7Type) -> usize {
    match ty {
        S7Type::Str(n) => n + 2,
        _ => ty.byte_len(),
    }
}

/// Parse a typed value text into the type's big-endian byte encoding.
fn parse_typed(ty: S7Type, text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    let (is_hex, digits) = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(rest) => (true, rest.to_string()),
        None => (false, text.to_string()),
    };
    if digits.is_empty() {
        return None;
    }
    let parse_unsigned = |digits: &str, bits: u32| -> Option<u64> {
        let v = if is_hex {
            u64::from_str_radix(digits, 16).ok()
        } else {
            digits.parse::<u64>().ok()
        }?;
        let mask = if bits == 64 { u64::MAX } else { (1u64 << bits) - 1 };
        Some(v & mask)
    };

    match ty {
        S7Type::Bit => None, // bit editing handled by the bits row
        S7Type::Byte => parse_unsigned(&digits, 8).map(|v| vec![v as u8]),
        S7Type::Word => parse_unsigned(&digits, 16).map(|v| v.to_be_bytes()[2..4].to_vec()),
        S7Type::DWord => parse_unsigned(&digits, 32).map(|v| v.to_be_bytes()[4..8].to_vec()),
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
        S7Type::Real => digits
            .parse::<f32>()
            .ok()
            .map(|v| v.to_be_bytes().to_vec()),
        S7Type::Str(_) => None, // string editing handled by the text input
    }
}

/// Default text for the typed value input, mirroring the decoded value.
fn typed_default(ty: S7Type, bytes: &[u8]) -> String {
    match ty {
        S7Type::Bit | S7Type::Str(_) => String::new(),
        S7Type::Byte | S7Type::Word | S7Type::DWord => {
            // 数值输入接受十进制或 0x 十六进制——默认给十进制
            let mut dec = ty.decode(bytes);
            if let Some(v) = dec.strip_prefix("0x") {
                dec = u64::from_str_radix(v, 16).map(|x| x.to_string()).unwrap_or(dec);
            }
            dec
        }
        _ => ty.decode(bytes),
    }
}

/// Dialog body as its own entity so type / mode switches can re-render.
pub struct ValueEditPanel {
    pub mode: ValueMode,
    pub ty: S7Type,
    pub addr: u16,
    pub db_number: u16,
    pub str_len: usize,
    /// Stored value bytes (read when the dialog opened).
    pub bytes: Vec<u8>,
    pub bits: Rc<RefCell<Vec<[bool; 8]>>>,
    pub ty_select: Entity<SelectState<SearchableVec<String>>>,
    pub value_input: Entity<InputState>,
    pub hex_input: Entity<InputState>,
    pub text_input: Entity<InputState>,
    pub str_len_input: Entity<InputState>,
}

impl ValueEditPanel {
    fn sync_len(&mut self) {
        let len = cur_len(self.ty);
        if self.bits.borrow().len() != len {
            self.bits.borrow_mut().resize(len, [false; 8]);
        }
    }

    /// Assemble (type, bytes) from the current input state; `None` when the
    /// input does not match the type's value range.
    pub fn collect(&self, cx: &App) -> Option<(S7Type, Vec<u8>)> {
        let ty = self.ty;
        let len = cur_len(ty);
        match self.mode {
            ValueMode::Value => {
                if let S7Type::Bit = ty {
                    let bits = self.bits.borrow();
                    let mut b = 0u8;
                    for i in 0..8 {
                        if bits[0][i] {
                            b |= 1u8 << i;
                        }
                    }
                    return Some((ty, vec![b]));
                }
                if let S7Type::Str(_) = ty {
                    let text = self.text_input.read(cx).value().to_string();
                    let max = self.str_len.min(254) as u8;
                    let chars: Vec<u8> = text.bytes().take(max as usize).collect();
                    let mut out = vec![0u8; max as usize + 2];
                    out[0] = max;
                    out[1] = chars.len() as u8;
                    out[2..2 + chars.len()].copy_from_slice(&chars);
                    return Some((ty, out));
                }
                let text = self.value_input.read(cx).value().to_string();
                parse_typed(ty, &text).map(|bytes| (ty, bytes))
            }
            ValueMode::Bit => {
                let bits = self.bits.borrow();
                let mut out = Vec::with_capacity(bits.len());
                for byte_bits in bits.iter() {
                    let mut b = 0u8;
                    for i in 0..8 {
                        if byte_bits[i] {
                            b |= 1u8 << i;
                        }
                    }
                    out.push(b);
                }
                Some((ty, out))
            }
            ValueMode::Hex => {
                if let S7Type::Str(_) = ty {
                    let text = self.text_input.read(cx).value().to_string();
                    let max = self.str_len.min(254) as u8;
                    let chars: Vec<u8> = text.bytes().take(max as usize).collect();
                    let mut out = vec![0u8; max as usize + 2];
                    out[0] = max;
                    out[1] = chars.len() as u8;
                    out[2..2 + chars.len()].copy_from_slice(&chars);
                    Some((ty, out))
                } else {
                    let text = self.hex_input.read(cx).value().to_string();
                    let bytes = parse_hex(&text);
                    (bytes.len() == len).then_some((ty, bytes))
                }
            }
        }
    }
}

impl Render for ValueEditPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;

        // Poll type select — type changes reshape the editor live.
        let label: Option<String> = self
            .ty_select
            .read_with(cx, |s, _| s.selected_value().cloned());
        if let Some(label) = label {
            if let Some(t) = type_from_label(&label, self.str_len) {
                if t != self.ty {
                    self.ty = t;
                    self.sync_len();
                    // keep the typed-value widgets aligned to the new type
                    if matches!(t, S7Type::Str(_)) {
                        let preview = t.decode(&self.bytes);
                        self.text_input
                            .update(cx, |s, cx| s.set_value(preview, window, cx));
                    }
                }
            }
        }

        // Poll string-length input.
        let sl: usize = self
            .str_len_input
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
            .unwrap_or(self.str_len)
            .clamp(1, 254);
        if sl != self.str_len {
            self.str_len = sl;
            self.sync_len();
        }

        let is_str = matches!(self.ty, S7Type::Str(_));
        let len = cur_len(self.ty);
        let mode_value = self.mode == ValueMode::Value;
        let bit_mode = self.mode == ValueMode::Bit;
        let decoded = self.ty.decode(&self.bytes);

        v_flex()
            .gap_3()
            .py_2()
            // 数据类型（可在弹框内一起修改）
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().w(px(110.)).text_sm().text_color(muted).child("数据类型"))
                    .child(
                        div()
                            .w(px(160.))
                            .child(Select::new(&self.ty_select).placeholder("选择类型")),
                    )
                    .when(is_str, |this| {
                        this.child(
                            div()
                                .text_sm()
                                .text_color(muted)
                                .child("String 长度"),
                        )
                        .child(div().w(px(76.)).child(Input::new(&self.str_len_input).small()))
                    }),
            )
            // 编辑模式（数值/BIT/HEX 分段切换）
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().w(px(110.)).text_sm().text_color(muted).child("编辑模式"))
                    .child(
                        TabBar::new("mode-tabs")
                            .segmented()
                            .children(vec![
                                Tab::new().label("数值").selected(self.mode == ValueMode::Value),
                                Tab::new().label("BIT").selected(self.mode == ValueMode::Bit),
                                Tab::new().label("HEX").selected(self.mode == ValueMode::Hex),
                            ])
                            .on_click(cx.listener(|panel, ix: &usize, _, cx| {
                                panel.mode = match *ix {
                                    0 => ValueMode::Value,
                                    1 => ValueMode::Bit,
                                    _ => ValueMode::Hex,
                                };
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(if mode_value {
                                "按类型直接输入值".to_string()
                            } else if bit_mode {
                                "位模式：每字节一行 8 个勾选".to_string()
                            } else if is_str {
                                format!("字符串模式：最大 {} 字符", self.str_len)
                            } else {
                                format!("HEX 模式：{} 字节，空格可省", len)
                            }),
                    ),
            )
            // 当前值（按当前类型的解码显示，而非 16 进制）
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().w(px(110.)).text_sm().text_color(muted).child("当前值"))
                    .child(
                        div()
                            .text_sm()
                            .text_color(primary)
                            .child(if is_str {
                                truncate_str(&decoded, 40)
                            } else {
                                decoded
                            }),
                    ),
            )
            // 输入区
            .child(input_area(
                self,
                mode_value,
                bit_mode,
                is_str,
                len,
                muted,
            ))
    }
}

fn input_area(
    panel: &ValueEditPanel,
    mode_value: bool,
    bit_mode: bool,
    is_str: bool,
    len: usize,
    muted: gpui::Hsla,
) -> impl IntoElement {
    if mode_value && !matches!(panel.ty, S7Type::Bit | S7Type::Str(_)) {
        // 数值模式：按类型直接输入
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
            .child(div().w(px(110.)).text_sm().text_color(muted).child("数值"))
            .child(div().w(px(320.)).child(Input::new(&panel.value_input).small()))
            .child(div().text_xs().text_color(muted).child(hint))
            .into_any_element()
    } else if mode_value && matches!(panel.ty, S7Type::Bit) {
        bits_row(&panel.bits, 0, len, muted).into_any_element()
    } else if mode_value && is_str {
        h_flex()
            .gap_2()
            .items_center()
            .child(div().w(px(110.)).text_sm().text_color(muted).child("字符串"))
            .child(div().w(px(320.)).child(Input::new(&panel.text_input).small()))
            .into_any_element()
    } else if bit_mode {
        v_flex()
            .gap_2()
            .children((0..len).map(|bi| bits_row(&panel.bits, bi, len, muted)))
            .into_any_element()
    } else if is_str {
        h_flex()
            .gap_2()
            .items_center()
            .child(div().w(px(110.)).text_sm().text_color(muted).child("字符串"))
            .child(div().w(px(320.)).child(Input::new(&panel.text_input).small()))
            .into_any_element()
    } else {
        h_flex()
            .gap_2()
            .items_center()
            .child(div().w(px(110.)).text_sm().text_color(muted).child("HEX"))
            .child(div().w(px(320.)).child(Input::new(&panel.hex_input).small()))
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(format!("{} 字节", len)),
            )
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

/// A labeled row of 8 bit checkboxes bound to `bits[bi]`.
fn bits_row(
    bits: &Rc<RefCell<Vec<[bool; 8]>>>,
    bi: usize,
    total: usize,
    muted: gpui::Hsla,
) -> impl IntoElement {
    let bits = bits.clone();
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
            let bits = bits.clone();
            let checked = bits.borrow()[bi][bit];
            v_flex()
                .gap_1()
                .items_center()
                .child(
                    Checkbox::new(SharedString::from(format!("b{bi}-{bit}")))
                        .checked(checked)
                        .on_click(move |&v, _, _| {
                            bits.borrow_mut()[bi][bit] = v;
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(format!("b{bit}")),
                )
        }))
}

// ---------------------------------------------------------------------------
// dialog opener
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn open_value_edit_dialog(
    window: &mut Window,
    cx: &mut Context<DbTab>,
    tab_weak: WeakEntity<DbTab>,
    addr: u16,
    ty: S7Type,
    bytes: Vec<u8>,
    decoded: String,
    str_len: usize,
    db_number: u16,
) {
    let len = bytes.len();

    let mut bits = vec![[false; 8]; len];
    for (bi, b) in bytes.iter().enumerate() {
        for i in 0..8 {
            bits[bi][i] = b & (1u8 << i) != 0;
        }
    }
    let bits = Rc::new(RefCell::new(bits));

    let initial_hex = hex_str(&bytes);
    let initial_text = decoded.clone();
    let initial_value = typed_default(ty, &bytes);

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
    let value_input =
        cx.new(|cx| InputState::new(window, cx).default_value(initial_value.clone()));
    let hex_input = cx.new(|cx| InputState::new(window, cx).default_value(initial_hex.clone()));
    let text_input = cx.new(|cx| InputState::new(window, cx).default_value(initial_text.clone()));
    let str_len_input =
        cx.new(|cx| InputState::new(window, cx).default_value(str_len.to_string()));

    // 默认「数值」模式：按类型直接输入（Bit → 位勾选；String → 文本）。
    let mode = ValueMode::Value;

    let panel = cx.new(|_cx| ValueEditPanel {
        mode,
        ty,
        addr,
        db_number,
        str_len,
        bytes,
        bits,
        ty_select,
        value_input,
        hex_input,
        text_input,
        str_len_input,
    });

    let tab_weak = Rc::new(tab_weak);

    window.open_dialog(cx, move |dialog, _window, _cx| {
        let panel = panel.clone();
        let tab_weak = tab_weak.clone();
        dialog
            .title(SharedString::from(format!(
                "编辑 DB{db_number} @{addr} — {}",
                ty.label()
            )))
            .width(px(600.))
            .child(panel.clone())
            .confirm()
            .button_props(DialogButtonProps::default().ok_text("写回").cancel_text("取消"))
            .on_ok(move |_, window, cx| {
                if let Some((ty, value)) = panel.read(cx).collect(cx) {
                    if let Some(tab) = tab_weak.upgrade() {
                        let _ = tab.update(cx, |tab, cx| {
                            tab.apply_edit(addr, ty, &value, window, cx);
                        });
                    }
                }
                true
            })
    });
}