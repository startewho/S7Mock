//! DB value list (virtualized, shows ALL 0..1999 addresses): columns
//! 地址 | HEX | bit 勾选 | 类型/值（定义组跨行着色，组首行显示解码值）.
//! Row click selects; the value-edit dialog writes back per type.

use gpui::{
    Context, InteractiveElement, ParentElement, SharedString, Styled, Window, div, px, prelude::*,
};
use gpui_component::{
    ActiveTheme, Sizable as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::Input,
    select::Select,
    v_virtual_list,
    h_flex, v_flex,
};

use crate::entity::db_tab::{DbTab, ROW_HEIGHT};
use crate::model::S7Type;

pub fn render(tab: &mut DbTab, _window: &mut Window, cx: &mut Context<DbTab>) -> impl IntoElement {
    let addr = tab.addr();
    let cur_type = tab.selected_type();
    let len = tab.selected_len();

    v_flex()
        .flex_1()
        .min_h_0()
        .child(top_bar(tab, cx, addr, cur_type, len))
        .child(header_row(cx))
        .child(value_list(tab, cx))
}

// ---------------------------------------------------------------------------
// top bar
// ---------------------------------------------------------------------------

fn top_bar(
    tab: &mut DbTab,
    cx: &mut Context<DbTab>,
    addr: u16,
    cur_type: S7Type,
    len: usize,
) -> impl IntoElement {
    let db = tab.db_number;
    let is_string = matches!(cur_type, S7Type::Str(_));
    v_flex()
        .px_2()
        .py_1()
        .gap_1()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(div().text_sm().text_color(cx.theme().muted_foreground).child("地址"))
                .child(div().w(px(100.)).child(Input::new(&tab.addr_input).small()))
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
                            "类型 {} · 占用长度 {} 字节",
                            cur_type.label(),
                            len
                        )),
                ),
        )
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(div().text_sm().text_color(cx.theme().muted_foreground).child("数据类型"))
                .child(
                    div()
                        .w(px(140.))
                        .child(Select::new(&tab.type_select).placeholder("选择类型")),
                )
                .when(is_string, |this| {
                    this.child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("String 长度"),
                    )
                    .child(div().w(px(76.)).child(Input::new(&tab.str_len_input).small()))
                })
                .child(div().flex_1())
                .child(
                    Button::new("btn-edit-value")
                        .primary()
                        .small()
                        .label("编辑选中行…")
                        .on_click(cx.listener(|tab, _, window, cx| {
                            tab.open_edit_dialog(tab.model.selected, window, cx);
                        })),
                )
                .child(
                    Button::new("btn-define-type")
                        .ghost()
                        .small()
                        .label("定义/修改类型…")
                        .on_click(cx.listener(|tab, _, window, cx| {
                            tab.open_define_dialog(window, cx);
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
                ),
        )
}

// ---------------------------------------------------------------------------
// list header + virtual list
// ---------------------------------------------------------------------------

fn header_row(cx: &mut Context<DbTab>) -> impl IntoElement {
    h_flex()
        .h(px(26.))
        .px_1()
        .gap_2()
        .items_center()
        .bg(cx.theme().secondary)
        .border_b_1()
        .border_color(cx.theme().border)
        .child(div().w(px(64.)).text_xs().text_color(cx.theme().muted_foreground).child("地址"))
        .child(div().w(px(52.)).text_xs().text_color(cx.theme().muted_foreground).child("HEX"))
        .child(div().w(px(136.)).text_xs().text_color(cx.theme().muted_foreground).child("bit 7..0"))
        .child(div().flex_1().text_xs().text_color(cx.theme().muted_foreground).child("类型 / 值（定义组跨行显示）"))
}

fn value_list(tab: &mut DbTab, cx: &mut Context<DbTab>) -> impl IntoElement {
    let item_sizes = tab.item_sizes.clone();
    let handle = tab.list_handle.clone();
    v_virtual_list(
        cx.entity(),
        "db-value-list",
        item_sizes,
        |tab, range, window, cx| {
            range
                .map(|ix| row(tab, ix as u16, window, cx))
                .collect::<Vec<gpui::AnyElement>>()
        },
    )
    .track_scroll(&handle)
    .flex_1()
    .min_h_0()
}

// ---------------------------------------------------------------------------
// row
// ---------------------------------------------------------------------------

fn row(tab: &DbTab, a: u16, _window: &mut Window, cx: &mut Context<DbTab>) -> gpui::AnyElement {
    let byte = tab.read_bytes(a, 1).first().copied().unwrap_or(0);
    let group = tab.model.group_at(a);
    let selected = tab.model.selected == a;

    let (bg, value_text) = if let Some((start, _end)) = group {
        let tint = cx.theme().primary.opacity(if selected { 0.22 } else { 0.07 });
        if start == a {
            let t = tab.model.types.get(&start).copied().unwrap_or_default();
            let l = match t {
                S7Type::Str(n) => n + 2,
                _ => t.byte_len(),
            };
            let bs = tab.read_bytes(start, l);
            let mut v = t.decode(&bs);
            if v.chars().count() > 26 {
                v = v.chars().take(26).collect::<String>();
                v.push('…');
            }
            (tint, format!("{} {}", t.label(), v))
        } else {
            (tint, "· · ·".into())
        }
    } else if selected {
        (cx.theme().primary.opacity(0.18), String::new())
    } else {
        (cx.theme().transparent, String::new())
    };

    h_flex()
        .id(SharedString::from(format!("dbrow-{a}")))
        .h(px(ROW_HEIGHT))
        .px_1()
        .gap_2()
        .items_center()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.3))
        .bg(bg)
        .hover(|this| this.bg(cx.theme().secondary))
        .on_click(cx.listener(move |tab, _, window, cx| tab.select_address(a, window, cx)))
        .child(div().w(px(64.)).text_xs().text_color(cx.theme().muted_foreground).child(format!("{a}")))
        .child(
            div()
                .w(px(52.))
                .text_xs()
                .font_family("Consolas")
                .child(format!("{byte:02X}")),
        )
        .child(bits_cell(a, byte, cx))
        .child(
            div()
                .flex_1()
                .text_xs()
                .text_color(if group.is_some() {
                    cx.theme().primary
                } else {
                    cx.theme().muted_foreground
                })
                .child(value_text),
        )
        .into_any_element()
}

fn bits_cell(a: u16, byte: u8, cx: &mut Context<DbTab>) -> impl IntoElement {
    h_flex()
        .w(px(136.))
        .gap_1()
        .children((0..8).rev().map(|bit| {
            let checked = byte & (1 << bit) != 0;
            Checkbox::new(SharedString::from(format!("b{bit}-{a}")))
                .checked(checked)
                .on_click(cx.listener(move |tab, _checked, window, cx| {
                    tab.toggle_bit(a, bit, window, cx);
                }))
        }))
}