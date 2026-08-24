//! Render helpers for the [`crate::entity::db_tab::DbTab`] entity: address
//! bar, type bar, value editor (BIT / HEX) and the definitions table plus
//! nearby-addresses grid.

use gpui::{Context, InteractiveElement, ParentElement, SharedString, Styled, Window, div, px, prelude::*};
use gpui_component::{
    Sizable as _,
    ActiveTheme,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::Input,
    select::Select,
    h_flex, v_flex,
};

use crate::entity::db_tab::DbTab;
use crate::model::{EditMode, S7Type, DB_SIZE};
use crate::app::hex_str;

pub fn render(tab: &mut DbTab, window: &mut Window, cx: &mut Context<DbTab>) -> impl IntoElement {
    let addr = tab.addr();
    let cur_type = tab.selected_type();
    let mode = if cur_type == S7Type::Bit {
        tab.model.mode
    } else {
        EditMode::Hex
    };
    let len = tab.selected_len();
    let bytes = tab.read_bytes(addr, len);

    v_flex()
        .flex_1()
        .min_h_0()
        .child(
            div()
                .id("db-tab-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_3().flex().flex_col()
                .gap_3()
                .child(address_bar(tab, cx, cur_type, len))
                .child(type_bar(tab, cx, cur_type))
                .child(editor(tab, cx, cur_type, mode, &bytes))
                .child(definitions(tab, window, cx, addr)),
        )
}

// ---------------------------------------------------------------------------
// address bar
// ---------------------------------------------------------------------------

fn address_bar(
    tab: &DbTab,
    cx: &mut Context<DbTab>,
    cur_type: S7Type,
    len: usize,
) -> impl IntoElement {
    let addr = tab.addr();
    let db = tab.db_number;
    h_flex()
        .gap_2()
        .items_center()
        .child(div().text_sm().text_color(cx.theme().muted_foreground).child("地址"))
        .child(div().w(px(110.)).child(Input::new(&tab.addr_input).small()))
        .child(
            Button::new("nudge-m10").ghost().xsmall().label("-10").on_click(
                cx.listener(|tab, _, window, cx| tab.nudge_addr(-10, window, cx)),
            ),
        )
        .child(
            Button::new("nudge-m1").ghost().xsmall().label("-1").on_click(
                cx.listener(|tab, _, window, cx| tab.nudge_addr(-1, window, cx)),
            ),
        )
        .child(
            Button::new("nudge-p1").ghost().xsmall().label("+1").on_click(
                cx.listener(|tab, _, window, cx| tab.nudge_addr(1, window, cx)),
            ),
        )
        .child(
            Button::new("nudge-p10").ghost().xsmall().label("+10").on_click(
                cx.listener(|tab, _, window, cx| tab.nudge_addr(10, window, cx)),
            ),
        )
        .child(div().flex_1())
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().primary)
                .child(cur_type.format_addr(db as usize, addr as usize)),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "类型 {} · 占用长度 {} 字节 · DB{} @{} ~ @{}",
                    cur_type.label(),
                    len,
                    db,
                    addr,
                    addr.saturating_add(len as u16).saturating_sub(1)
                )),
        )
}

// ---------------------------------------------------------------------------
// type bar
// ---------------------------------------------------------------------------

fn type_bar(tab: &DbTab, cx: &mut Context<DbTab>, cur_type: S7Type) -> impl IntoElement {
    let is_string = matches!(cur_type, S7Type::Str(_));
    let addr = tab.addr();
    h_flex()
        .gap_2()
        .items_center()
        .child(div().text_sm().text_color(cx.theme().muted_foreground).child("数据类型"))
        .child(
            div()
                .w(px(150.))
                .child(Select::new(&tab.type_select).placeholder("选择类型")),
        )
        .when(is_string, |this| {
            this.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("String 长度"),
            )
            .child(div().w(px(80.)).child(Input::new(&tab.str_len_input).small()))
        })
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "当前: {}",
                    if tab.model.definition_at(addr).is_some() {
                        cur_type.label()
                    } else {
                        "未定义 (Byte)".to_string()
                    }
                )),
        )
        .child(div().flex_1())
        .child(
            Button::new("btn-open-define")
                .primary()
                .small()
                .label("编辑类型…")
                .on_click(cx.listener(|tab, _, window, cx| {
                    tab.open_define_dialog(window, cx);
                })),
        )
        .child(
            Button::new("btn-mode")
                .ghost()
                .small()
                .label(format!("编辑模式: {}", mode_label(tab)))
                .on_click(cx.listener(|tab, _, window, cx| {
                    tab.toggle_mode(window, cx);
                })),
        )
        .child(
            Button::new("btn-clear-type")
                .ghost()
                .small()
                .label("清除类型")
                .on_click(cx.listener(move |tab, _, window, cx| {
                    tab.clear_type(addr, window, cx);
                })),
        )
}

fn mode_label(tab: &DbTab) -> String {
    let t = tab.selected_type();
    if t == S7Type::Bit {
        tab.model.mode.label().to_string()
    } else {
        EditMode::Hex.label().to_string()
    }
}

// ---------------------------------------------------------------------------
// value editor
// ---------------------------------------------------------------------------

fn editor(
    tab: &DbTab,
    cx: &mut Context<DbTab>,
    cur_type: S7Type,
    mode: EditMode,
    bytes: &[u8],
) -> impl IntoElement {
    let byte = bytes.first().copied().unwrap_or(0);
    let bit_mode_on = mode == EditMode::Bit && cur_type == S7Type::Bit;
    v_flex()
        .p_2()
        .rounded_md()
        .border_1()
        .border_color(cx.theme().border)
        .gap_2()
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("编辑内容"),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(if bit_mode_on {
                            format!("字节 0x{byte:02X} · 二进制 {byte:08b}")
                        } else {
                            format!("解码: {}", cur_type.decode(bytes))
                        }),
                ),
        )
        .child(if bit_mode_on {
            h_flex()
                .gap_2()
                .items_center()
                .children((0..8).rev().map(|bit| {
                    let checked = byte & (1 << bit) != 0;
                    v_flex()
                        .gap_1()
                        .items_center()
                        .child(
                            Checkbox::new(SharedString::from(format!("bit-{bit}")))
                                .checked(checked)
                                .on_click(cx.listener(move |tab, _checked, window, cx| {
                                    tab.toggle_bit(bit, window, cx);
                                })),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("b{bit}")),
                        )
                }))
        } else {
            h_flex()
                .gap_2()
                .items_center()
                .child(div().text_sm().child("HEX"))
                .child(div().w(px(460.)).child(Input::new(&tab.hex_input).small()))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "输入 {} 字节的 16 进制（如 FF 00 D3，空格可省）",
                            bytes.len()
                        )),
                )
        })
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "写入 DB{} @{}（字节地址）",
                    tab.db_number,
                    tab.addr()
                )),
        )
}

// ---------------------------------------------------------------------------
// definitions + nearby values
// ---------------------------------------------------------------------------

fn definitions(
    tab: &mut DbTab,
    _window: &mut Window,
    cx: &mut Context<DbTab>,
    selected: u16,
) -> impl IntoElement {
    let defs: Vec<(u16, S7Type)> = tab
        .model
        .types
        .iter()
        .map(|(&a, &t)| (a, t))
        .collect();

    let start = selected.saturating_sub(8);
    let nearby: Vec<u16> = (start..=(start + 15).min((DB_SIZE - 1) as u16)).collect();

    v_flex()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!("地址-类型定义（{} 条）", defs.len())),
        )
        .when(!defs.is_empty(), |this| {
            this.child(
                div()
                    .w_full()
                    .id("def-table")
                    .overflow_x_scroll()
                    .child(
                        v_flex()
                            .gap_1()
                            .children(defs.iter().map(|&(a, t)| {
                                let len = t.byte_len();
                                let bytes = tab.read_bytes(a, len);
                                let db = tab.db_number;
                                h_flex()
                                    .id(SharedString::from(format!(
                                        "def-{}-{}-{}",
                                        db,
                                        a,
                                        t.label()
                                    )))
                                    .gap_2()
                                    .items_center()
                                    .px_1()
                                    .py_0p5()
                                    .rounded_sm()
                                    .hover(|this| this.bg(cx.theme().secondary))
                                    .on_click(cx.listener(move |tab, _, window, cx| {
                                        tab.select_addr(a, window, cx);
                                    }))
                                    .child(
                                        div()
                                            .w(px(150.))
                                            .text_xs()
                                            .text_color(cx.theme().primary)
                                            .child(t.format_addr(db as usize, a as usize)),
                                    )
                                    .child(div().w(px(90.)).text_xs().child(t.label()))
                                    .child(
                                        div()
                                            .w(px(60.))
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(format!("{} B", len)),
                                    )
                                    .child(div().w(px(160.)).text_xs().child(hex_str(&bytes)))
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(t.decode(&bytes)),
                                    )
                                    .child(
                                        Button::new(SharedString::from(format!("del-{}", a)))
                                            .ghost()
                                            .xsmall()
                                            .label("删除")
                                            .on_click(cx.listener(move |tab, _, window, cx| {
                                                tab.clear_type(a, window, cx);
                                            })),
                                    )
                            })),
                    ),
            )
        })
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("邻近地址"),
        )
        .child(
            div()
                .w_full()
                .id("nearby-table")
                .overflow_x_scroll()
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .children(nearby.iter().map(|&a| {
                            let t = tab.model.type_at(a).unwrap_or_default();
                            let b = tab.read_bytes(a, 1).first().copied().unwrap_or(0);
                            let is_sel = a == selected;
                            let type_label = if matches!(t, S7Type::Str(_)) {
                                "Str".to_string()
                            } else {
                                t.label()
                            };
                            div()
                                .id(SharedString::from(format!("near-{}-{}", tab.db_number, a)))
                                .min_w(px(86.))
                                .px_1()
                                .py_0p5()
                                .rounded_sm()
                                .border_1()
                                .border_color(if is_sel {
                                    cx.theme().primary
                                } else {
                                    cx.theme().border
                                })
                                .bg(if is_sel {
                                    cx.theme().primary.opacity(0.15)
                                } else {
                                    cx.theme().transparent
                                })
                                .hover(|this| this.bg(cx.theme().secondary))
                                .on_click(cx.listener(move |tab, _, window, cx| {
                                    tab.select_addr(a, window, cx);
                                }))
                                .flex().flex_col()
                                .flex().flex_col()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("@{}", a)),
                                )
                                .child(div().text_xs().child(format!("{} {:02X}", type_label, b)))
                        })),
                ),
        )
        .child(div().h_2())
}