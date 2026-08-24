//! DB editor: 4 fixed tabs (DB1..DB4, 2000 bytes each), address selection
//! with auto type/length, Bit / HEX value editing, definitions table and a
//! nearby-addresses grid.

use gpui::{App, Context, InteractiveElement, ParentElement, Styled, Window, div, px, prelude::*};
use gpui_component::{
    ActiveTheme,
    button::Button,
    checkbox::Checkbox,
    input::Input,
    select::Select,
    tab::{Tab, TabBar},
    h_flex, v_flex,
};

use crate::app::{App as S7App, hex_str};
use crate::model::{EditMode, S7Type, DB_COUNT, DB_SIZE};

pub fn render(app: &mut S7App, window: &mut Window, cx: &mut Context<S7App>) -> impl IntoElement {
    let db_idx = app.active_db;
    let db_num = app.db_number(db_idx);
    let addr = app.dbs[db_idx].selected;
    let cur_type = app.dbs[db_idx].type_at(addr).unwrap_or_default();
    let mode = if cur_type == S7Type::Bit {
        app.dbs[db_idx].mode
    } else {
        EditMode::Hex
    };
    let len = match cur_type {
        S7Type::Str(_) => app.dbs[db_idx].string_len + 2,
        _ => cur_type.byte_len(),
    };
    let bytes = app.read_bytes(db_idx, addr, len);

    v_flex()
        .flex_1()
        .min_h_0()
        .child(
            TabBar::new("db-tabs").children((0..DB_COUNT).map(|i| {
                Tab::new()
                    .label(format!("DB{}", i + 1))
                    .selected(i == db_idx)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.set_active_db(i, window, cx);
                    }))
            })),
        )
        .child(
            div()
                .id("db-editor-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_3()
                .v_flex()
                .gap_3()
                .child(address_bar(app, cx, db_num, addr, cur_type, len))
                .child(type_bar(app, cx, db_num, addr, cur_type))
                .child(editor(app, window, cx, db_idx, addr, cur_type, mode, len, &bytes))
                .child(definitions(app, window, cx, db_idx, db_num, addr)),
        )
}

// ---------------------------------------------------------------------------
// address bar
// ---------------------------------------------------------------------------

fn address_bar(
    app: &S7App,
    cx: &mut Context<S7App>,
    db_num: u16,
    addr: u16,
    cur_type: S7Type,
    len: usize,
) -> impl IntoElement {
    h_flex()
        .gap_2()
        .items_center()
        .child(div().text_sm().text_color(cx.theme().muted_foreground).child("地址"))
        .child(div().w(px(110.)).child(Input::new(&app.addr_input).small()))
        .child(
            Button::new("nudge-m10").ghost().xsmall().label("-10").on_click(
                cx.listener(|app, _, window, cx| app.nudge_addr(-10, window, cx)),
            ),
        )
        .child(
            Button::new("nudge-m1").ghost().xsmall().label("-1").on_click(
                cx.listener(|app, _, window, cx| app.nudge_addr(-1, window, cx)),
            ),
        )
        .child(
            Button::new("nudge-p1").ghost().xsmall().label("+1").on_click(
                cx.listener(|app, _, window, cx| app.nudge_addr(1, window, cx)),
            ),
        )
        .child(
            Button::new("nudge-p10").ghost().xsmall().label("+10").on_click(
                cx.listener(|app, _, window, cx| app.nudge_addr(10, window, cx)),
            ),
        )
        .child(div().flex_1())
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().primary)
                .child(cur_type.format_addr(db_num as usize, addr as usize)),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "类型 {} · 占用长度 {} 字节 · DB{} @{} ~ @{}",
                    cur_type.label(),
                    len,
                    db_num,
                    addr,
                    addr.saturating_add(len as u16).saturating_sub(1)
                )),
        )
}

// ---------------------------------------------------------------------------
// type bar
// ---------------------------------------------------------------------------

fn type_bar(
    app: &S7App,
    cx: &mut Context<S7App>,
    _db_num: u16,
    addr: u16,
    cur_type: S7Type,
) -> impl IntoElement {
    let is_string = matches!(cur_type, S7Type::Str(_));
    h_flex()
        .gap_2()
        .items_center()
        .child(div().text_sm().text_color(cx.theme().muted_foreground).child("数据类型"))
        .child(
            div()
                .w(px(150.))
                .child(Select::new(&app.type_select).placeholder("选择类型")),
        )
        .when(is_string, |this| {
            this.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("String 长度"),
            )
            .child(div().w(px(80.)).child(Input::new(&app.str_len_input).small()))
        })
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "当前: {}",
                    if app.dbs[app.active_db].definition_at(addr).is_some() {
                        cur_type.label()
                    } else {
                        "未定义 (Byte)".to_string()
                    }
                )),
        )
        .child(div().flex_1())
        .child(
            Button::new("btn-mode")
                .ghost()
                .small()
                .label(format!("编辑模式: {}", mode_label(app)))
                .on_click(cx.listener(|app, _, window, cx| {
                    app.toggle_mode(window, cx);
                })),
        )
        .child(
            Button::new("btn-clear-type")
                .ghost()
                .small()
                .label("清除类型")
                .on_click(cx.listener(move |app, _, window, cx| {
                    app.clear_type(addr, window, cx);
                })),
        )
}

fn mode_label(app: &S7App) -> String {
    let db = &app.dbs[app.active_db];
    let addr = db.selected;
    let t = db.type_at(addr).unwrap_or_default();
    if t == S7Type::Bit {
        db.mode.label().to_string()
    } else {
        EditMode::Hex.label().to_string()
    }
}

// ---------------------------------------------------------------------------
// value editor
// ---------------------------------------------------------------------------

fn editor(
    app: &mut S7App,
    _window: &mut Window,
    cx: &mut Context<S7App>,
    db_idx: usize,
    addr: u16,
    cur_type: S7Type,
    mode: EditMode,
    _len: usize,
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
                            Checkbox::new(format!("bit-{bit}")).checked(checked).on_click(
                                cx.listener(move |app, _checked, window, cx| {
                                    app.toggle_bit(bit, window, cx);
                                }),
                            ),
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
                .child(div().w(px(460.)).child(Input::new(&app.hex_input).small()))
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
                .child(format!("写入 DB{} @{}（字节地址）", db_idx + 1, addr)),
        )
}

// ---------------------------------------------------------------------------
// definitions + nearby values
// ---------------------------------------------------------------------------

fn definitions(
    app: &mut S7App,
    window: &mut Window,
    cx: &mut Context<S7App>,
    db_idx: usize,
    db_num: u16,
    selected: u16,
) -> impl IntoElement {
    let defs: Vec<(u16, S7Type)> = app.dbs[db_idx]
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
                    .overflow_x_scroll()
                    .id("def-table")
                    .child(
                        v_flex()
                            .gap_1()
                            .children(defs.iter().map(|&(a, t)| {
                                let len = t.byte_len();
                                let bytes = app.read_bytes(db_idx, a, len);
                                h_flex()
                                    .id(format!("def-{}-{}-{}", db_idx, a, t.label()))
                                    .gap_2()
                                    .items_center()
                                    .px_1()
                                    .py_0p5()
                                    .rounded_sm()
                                    .hover(|this| this.bg(cx.theme().surface))
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.select_addr(a, window, cx);
                                    }))
                                    .child(
                                        div()
                                            .w(px(150.))
                                            .text_xs()
                                            .text_color(cx.theme().primary)
                                            .child(t.format_addr(db_num as usize, a as usize)),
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
                                        Button::new(format!("del-{}", a))
                                            .ghost()
                                            .xsmall()
                                            .label("删除")
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.clear_type(a, window, cx);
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
                .overflow_x_scroll()
                .id("nearby-table")
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .children(nearby.iter().map(|&a| {
                            let t = app.dbs[db_idx].type_at(a).unwrap_or_default();
                            let b = app.read_bytes(db_idx, a, 1).first().copied().unwrap_or(0);
                            let is_sel = a == selected;
                            let type_label = if matches!(t, S7Type::Str(_)) {
                                "Str".to_string()
                            } else {
                                t.label()
                            };
                            div()
                                .id(format!("near-{}-{}", db_idx, a))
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
                                .hover(|this| this.bg(cx.theme().surface))
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.select_addr(a, window, cx);
                                }))
                                .v_flex()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("@{}", a)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .child(format!("{} {:02X}", type_label, b)),
                                )
                        })),
                ),
        )
        .child(div().h_2())
}