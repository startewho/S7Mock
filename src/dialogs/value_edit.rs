//! 「编辑值」弹框：打开时按目标地址的**数据类型自动读取** len 字节并解码展示；
//! 支持 Bit 位勾选 / String 文本 / 其余类型 HEX 输入，确认后回写共享
//! `DataStore`（客户端即时可见）。

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{Context, SharedString, Styled, WeakEntity, Window, div, px, prelude::*};
use gpui_component::{
    ActiveTheme, Sizable as _, WindowExt as _,
    checkbox::Checkbox,
    dialog::DialogButtonProps,
    input::{Input, InputState},
    h_flex, v_flex,
};

use crate::app::{hex_str, parse_hex};
use crate::entity::db_tab::DbTab;
use crate::model::S7Type;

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
    let muted = cx.theme().muted_foreground;
    let primary = cx.theme().primary;

    // Bit state (only meaningful for Bit type).
    let mut bits = [false; 8];
    if let Some(b) = bytes.first() {
        for i in 0..8 {
            bits[i] = b & (1 << i) != 0;
        }
    }
    let bits_state: Rc<RefCell<[bool; 8]>> = Rc::new(RefCell::new(bits));

    let hex_input = Rc::new(cx.new(|cx| {
        InputState::new(window, cx).default_value(hex_str(&bytes))
    }));
    let text_input = Rc::new(cx.new(|cx| {
        InputState::new(window, cx).default_value(decoded.clone())
    }));
    let tab_weak = Rc::new(tab_weak);

    let is_bit = ty == S7Type::Bit;
    let is_str = matches!(ty, S7Type::Str(_));
    let len = bytes.len();

    window.open_dialog(cx, move |dialog, _window, _cx| {
        let bits_state = bits_state.clone();
        let hex_input = hex_input.clone();
        let text_input = text_input.clone();
        let tab_weak = tab_weak.clone();

        dialog
            .title(SharedString::from(format!(
                "编辑 DB{db_number} @{addr} — {}",
                ty.label()
            )))
            .width(px(540.))
            .child(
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
                                    .child(if is_bit {
                                        let b = bytes.first().copied().unwrap_or(0);
                                        format!("0x{b:02X} = {b:08b}")
                                    } else {
                                        decoded.clone()
                                    }),
                            ),
                    )
                    .child(if is_bit {
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().w(px(110.)).text_sm().text_color(muted).child("位值 (勾选)"))
                            .children((0..8).rev().map(|bit| {
                                let bits_state = bits_state.clone();
                                let checked = bits_state.borrow()[bit];
                                v_flex()
                                    .gap_1()
                                    .items_center()
                                    .child(
                                        Checkbox::new(SharedString::from(format!("vbit-{bit}")))
                                            .checked(checked)
                                            .on_click(move |&v, _, _| {
                                                bits_state.borrow_mut()[bit] = v;
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .child(format!("b{bit}")),
                                    )
                            }))
                    } else if is_str {
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().w(px(110.)).text_sm().text_color(muted).child("字符串"))
                            .child(div().w(px(300.)).child(Input::new(&text_input).small()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(format!("最大 {str_len} 字符")),
                            )
                    } else {
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().w(px(110.)).text_sm().text_color(muted).child("HEX"))
                            .child(div().w(px(320.)).child(Input::new(&hex_input).small()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(format!("{len} 字节，空格可省")),
                            )
                    }),
            )
            .confirm()
            .button_props(DialogButtonProps::default().ok_text("写回").cancel_text("取消"))
            .on_ok(move |_, _window, cx| {
                let payload: Vec<u8> = if is_bit {
                    let s = bits_state.borrow();
                    let mut b = 0u8;
                    for i in 0..8 {
                        if s[i] {
                            b |= 1 << i;
                        }
                    }
                    vec![b]
                } else if is_str {
                    let text = text_input.read(cx).value().to_string();
                    let max = str_len.min(254) as u8;
                    let chars: Vec<u8> = text.bytes().take(max as usize).collect();
                    let mut out = vec![0u8; max as usize + 2];
                    out[0] = max;
                    out[1] = chars.len() as u8;
                    out[2..2 + chars.len()].copy_from_slice(&chars);
                    out
                } else {
                    let text = hex_input.read(cx).value().to_string();
                    let b = parse_hex(&text);
                    if b.len() != len {
                        return true; // byte count mismatch -> ignore, close
                    }
                    b
                };

                if let Some(tab) = tab_weak.upgrade() {
                    let _ = tab.update(cx, |tab, cx| {
                        tab.write_bytes(addr, &payload);
                        cx.notify();
                    });
                }
                true
            })
    });
}