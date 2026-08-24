//! 「编辑值」弹框：打开时按目标地址的**数据类型自动读取** len 字节并解码
//! 展示当前值。支持 **BIT / HEX 模式切换**：
//! - BIT：值内每个字节一行 8 个 Checkbox；
//! - HEX：String → 文本输入（直接按字符）；其余类型 → HEX 输入。
//! 确定后 `collect()` 组包并回写共享 `DataStore`（客户端即时可见）。

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, Context, Entity, ParentElement, Render, SharedString, Styled, WeakEntity, Window, div, px,
    prelude::*,
};
use gpui_component::{
    ActiveTheme, Sizable as _, WindowExt as _,
    button::Button,
    checkbox::Checkbox,
    dialog::DialogButtonProps,
    input::{Input, InputState},
    h_flex, v_flex,
};

use crate::app::{hex_str, parse_hex};
use crate::entity::db_tab::DbTab;
use crate::model::S7Type;

/// Presentation mode inside the value-edit dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueMode {
    Bit,
    Hex,
}

impl ValueMode {
    fn label(&self) -> &'static str {
        match self {
            ValueMode::Bit => "BIT",
            ValueMode::Hex => "HEX",
        }
    }
    fn toggle(&self) -> Self {
        match self {
            ValueMode::Bit => ValueMode::Hex,
            ValueMode::Hex => ValueMode::Bit,
        }
    }
}

/// Dialog body as its own entity so the BIT/HEX switch can re-render.
pub struct ValueEditPanel {
    pub mode: ValueMode,
    pub ty: S7Type,
    pub addr: u16,
    pub db_number: u16,
    pub str_len: usize,
    pub len: usize,
    pub bits: Rc<RefCell<Vec<[bool; 8]>>>,
    pub hex_input: Entity<InputState>,
    pub text_input: Entity<InputState>,
    pub initial_hex: String,
    pub initial_text: String,
}

impl ValueEditPanel {
    fn toggle(&mut self, cx: &mut Context<Self>) {
        self.mode = self.mode.toggle();
        cx.notify();
    }

    /// Assemble bytes from the current input state.
    pub fn collect(&self, cx: &App) -> Option<Vec<u8>> {
        match self.mode {
            ValueMode::Bit => {
                let bits = self.bits.borrow();
                let mut out = Vec::with_capacity(bits.len());
                for byte_bits in bits.iter() {
                    let mut b = 0u8;
                    for i in 0..8 {
                        if byte_bits[i] {
                            b |= 1 << i;
                        }
                    }
                    out.push(b);
                }
                Some(out)
            }
            ValueMode::Hex => {
                if matches!(self.ty, S7Type::Str(_)) {
                    let text = self.text_input.read(cx).value().to_string();
                    let max = self.str_len.min(254) as u8;
                    let chars: Vec<u8> = text.bytes().take(max as usize).collect();
                    let mut out = vec![0u8; max as usize + 2];
                    out[0] = max;
                    out[1] = chars.len() as u8;
                    out[2..2 + chars.len()].copy_from_slice(&chars);
                    Some(out)
                } else {
                    let text = self.hex_input.read(cx).value().to_string();
                    let bytes = parse_hex(&text);
                    (bytes.len() == self.len).then_some(bytes)
                }
            }
        }
    }
}

impl Render for ValueEditPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let bit_mode = self.mode == ValueMode::Bit;
        let is_str = matches!(self.ty, S7Type::Str(_));

        v_flex()
            .gap_3()
            .py_2()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .w(px(110.))
                            .text_sm()
                            .text_color(muted)
                            .child("当前值 (自动读取)"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(primary)
                            .child(self.initial_text.clone()),
                    ),
            )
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
                        Button::new("mode-toggle")
                            .small()
                            .label(format!("{} ⇄ {}", ValueMode::Bit.label(), ValueMode::Hex.label()))
                            .on_click(cx.listener(|panel, _, _window, cx| panel.toggle(cx))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(if bit_mode {
                                "位模式：每字节一行 8 个勾选".to_string()
                            } else if is_str {
                                format!("字符串模式：最大 {} 字符", self.str_len)
                            } else {
                                format!("HEX 模式：{} 字节，空格可省", self.len)
                            }),
                    ),
            )
            .child(if bit_mode {
                v_flex().gap_2().children((0..self.len).map(|bi| {
                    let bits = self.bits.clone();
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .w(px(110.))
                                .text_xs()
                                .text_color(muted)
                                .child(if self.len > 1 {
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
                }))
            } else if is_str {
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().w(px(110.)).text_sm().text_color(muted).child("字符串"))
                    .child(div().w(px(320.)).child(Input::new(&self.text_input).small()))
            } else {
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().w(px(110.)).text_sm().text_color(muted).child("HEX"))
                    .child(div().w(px(320.)).child(Input::new(&self.hex_input).small()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(format!("{} 字节", self.len)),
                    )
            })
    }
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
    let is_bit_ty = ty == S7Type::Bit;
    if is_bit_ty {
        if let Some(b) = bytes.first() {
            for i in 0..8 {
                bits[0][i] = b & (1 << i) != 0;
            }
        }
    }
    let bits = Rc::new(RefCell::new(bits));

    let initial_hex = hex_str(&bytes);
    let initial_text = if is_bit_ty {
        let b = bytes.first().copied().unwrap_or(0);
        format!("0x{b:02X} = {b:08b}")
    } else {
        decoded
    };

    let panel = cx.new(|cx| ValueEditPanel {
        mode: if is_bit_ty { ValueMode::Bit } else { ValueMode::Hex },
        ty,
        addr,
        db_number,
        str_len,
        len,
        bits,
        hex_input: cx.new(|cx| InputState::new(window, cx).default_value(initial_hex.clone())),
        text_input: cx.new(|cx| InputState::new(window, cx).default_value(initial_text.clone())),
        initial_hex,
        initial_text,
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
            .width(px(560.))
            .child(panel.clone())
            .confirm()
            .button_props(DialogButtonProps::default().ok_text("写回").cancel_text("取消"))
            .on_ok(move |_, _window, cx| {
                let payload = panel.read(cx).collect(cx);
                if let Some(bytes) = payload {
                    if let Some(tab) = tab_weak.upgrade() {
                        let _ = tab.update(cx, |tab, cx| {
                            tab.write_bytes(addr, &bytes);
                            cx.notify();
                        });
                    }
                }
                true
            })
    });
}