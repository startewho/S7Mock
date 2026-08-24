//! DB value table (gpui-component `Table`): shows ALL 0..1999 addresses
//! virtually. Columns 地址 | HEX | bit 勾选 | 类型/值（定义组跨行着色，
//! 组首行显示解码值）。行选择通过 `TableEvent` 回写 DbTab；双击直接编辑。

use gpui::{
    App, Context, InteractiveElement, ParentElement, SharedString, Styled, WeakEntity, Window, div,
    prelude::*, px,
};
use gpui_component::{
    ActiveTheme, Sizable as _,
    button::{Button, ButtonVariants as _, DropdownButton},
    checkbox::Checkbox,
    h_flex,
    input::Input,
    menu::PopupMenuItem,
    table::{Column, Table, TableState},
    v_flex,
};

use crate::entity::db_tab::DbTab;
use crate::model::{DB_SIZE, S7Type};

/// Table delegate reading live data from the owning DbTab entity.
pub struct DbTableDelegate {
    tab: WeakEntity<DbTab>,
    columns: Vec<Column>,
}

impl DbTableDelegate {
    pub fn new(tab: WeakEntity<DbTab>) -> Self {
        let columns = vec![
            Column::new("addr", "地址").width(px(68.)).fixed_left(),
            Column::new("hex", "HEX").width(px(70.)).resizable(false),
            Column::new("bits", "bit 7..0").width(px(200.)),
            Column::new("type", "数据类型")
                .width(px(150.))
                .movable(false),
            Column::new("value", "当前类型值")
                .width(px(220.))
                .movable(false),
        ];
        Self { tab, columns }
    }

    fn tab<'a>(&self, cx: &'a App) -> Option<&'a DbTab> {
        let tab = self.tab.upgrade()?;
        Some(tab.read(cx))
    }
}

impl gpui_component::table::TableDelegate for DbTableDelegate {
    fn columns_count(&self, _cx: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _cx: &App) -> usize {
        DB_SIZE
    }

    fn column(&self, col_ix: usize, _cx: &App) -> &Column {
        &self.columns[col_ix]
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
            .w_full()
            .px_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(self.columns[col_ix].name.clone())
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> gpui::Stateful<gpui::Div> {
        let bg = if let Some(tab) = self.tab(cx) {
            if tab.model.group_at(row_ix as u16).is_some() {
                cx.theme().primary.opacity(0.08)
            } else {
                cx.theme().transparent
            }
        } else {
            cx.theme().transparent
        };
        div().id(("row", row_ix)).bg(bg).text_xs()
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let a = row_ix as u16;
        let Some(tab) = self.tab(cx) else {
            return div().into_any_element();
        };

        let byte = tab.read_bytes(a, 1).first().copied().unwrap_or(0);
        let group = tab.model.group_at(a);
        let selected = tab.model.selected == a;

        match col_ix {
            0 => div()
                .px_1()
                .w_full()
                .h_full()
                .flex()
                .items_center()
                .text_color(if selected {
                    cx.theme().primary
                } else {
                    cx.theme().muted_foreground
                })
                .child(format!("{a}"))
                .into_any_element(),
            1 => div()
                .px_1()
                .w_full()
                .h_full()
                .flex()
                .gap_1()
                .items_center()
                .child(format!("{byte:02X}"))
                .into_any_element(),
            2 => bit_cell(&self.tab, a, byte).into_any_element(),
            3 => {
                // 数据类型列：非 String 用下拉直接改类型；String 需单击/双击弹框修改。
                if let Some((start, _end)) = group {
                    if start == a {
                        let t = tab.model.types.get(&start).copied().unwrap_or_default();
                        let weak = self.tab.clone();
                        if matches!(t, S7Type::Str(_)) {
                            div()
                                .px_1()
                                .w_full()
                                .h_full()
                                .flex()
                                .items_center()
                                .child(
                                    Button::new(SharedString::from(format!("str-{a}")))
                                        .ghost()
                                        .xsmall()
                                        .label(format!("{} · 修改", t.label()))
                                        .on_click(move |_, window, cx| {
                                            if let Some(t) = weak.upgrade() {
                                                let _ = t.update(cx, |tab, cx| {
                                                    tab.request_string_define(start, window, cx);
                                                });
                                            }
                                        }),
                                )
                                .into_any_element()
                        } else {
                            type_dropdown(&self.tab, start, t).into_any_element()
                        }
                    } else {
                        div()
                            .px_1()
                            .w_full()
                            .h_full()
                            .flex()
                            .items_center()
                            .child("· · ·")
                            .into_any_element()
                    }
                } else {
                    // 未定义：默认 Byte，仍可下拉选择任意固定长度类型。
                    type_dropdown(&self.tab, a, S7Type::Byte).into_any_element()
                }
            }
            _ => {
                // 当前类型值列：定义组起始行显示解码值（非 HEX）。
                let text = if let Some((start, _end)) = group {
                    if start == a {
                        let t = tab.model.types.get(&start).copied().unwrap_or_default();
                        let l = match t {
                            S7Type::Str(n) => n + 2,
                            _ => t.byte_len(),
                        };
                        let bs = tab.read_bytes(start, l);
                        let mut v = t.decode(&bs);
                        if v.chars().count() > 20 {
                            v = v.chars().take(20).collect::<String>();
                            v.push('…');
                        }
                        v
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                div()
                    .px_1()
                    .w_full()
                    .h_full()
                    .flex()
                    .items_center()
                    .text_color(if text.is_empty() {
                        cx.theme().transparent
                    } else {
                        cx.theme().primary
                    })
                    .child(text)
                    .into_any_element()
            }
        }
    }

    fn render_last_empty_col(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        h_flex().w_1().h_full().flex_shrink_0()
    }
}

/// One row of 8 bit checkboxes writing the byte at `a` via the DbTab entity.
fn bit_cell(tab_weak: &WeakEntity<DbTab>, a: u16, byte: u8) -> impl IntoElement {
    h_flex()
        .px_1()
        .gap_0p5()
        .w_full()
        .items_center()
        .h_full()
        .children((0..8).rev().map(|bit| {
            let checked = byte & (1 << bit) != 0;
            let tab_weak = tab_weak.clone();
            Checkbox::new(SharedString::from(format!("b{bit}-{a}")))
                .checked(checked)
                .on_click(move |_checked, window, cx| {
                    if let Some(tab) = tab_weak.upgrade() {
                        let _ = tab.update(cx, |tab, cx| tab.toggle_bit(a, bit, window, cx));
                    }
                })
        }))
}

/// Fixed-length type dropdown for a table row (String excluded).
fn type_dropdown(tab_weak: &WeakEntity<DbTab>, addr: u16, current: S7Type) -> impl IntoElement {
    let weak = tab_weak.clone();
    let down = DropdownButton::new(SharedString::from(format!("dd-{addr}")))
        .button(
            Button::new(SharedString::from(format!("ddb-{addr}")))
                .ghost()
                .xsmall()
                .label(current.label()),
        )
        .small()
        .dropdown_menu(move |menu, _window, _cx| {
            let mut menu = menu;
            for label in ["Bit", "Byte", "Word", "DWord", "Int", "DInt", "Real"] {
                let weak = weak.clone();
                let ty = crate::app::type_from_label(label, 0).unwrap();
                let checked = current == ty;
                menu = menu.item(PopupMenuItem::new(label).checked(checked).on_click(
                    move |_, window, cx| {
                        if let Some(tab) = weak.upgrade() {
                            let _ = tab.update(cx, |tab, cx| {
                                tab.set_type_inline(addr, ty, window, cx);
                            });
                        }
                    },
                ));
            }
            menu
        });
    div()
        .px_1()
        .w_full()
        .h_full()
        .flex()
        .items_center()
        .child(down)
}

// ---------------------------------------------------------------------------
// page assembly (runs in the DbTab entity context)
// ---------------------------------------------------------------------------

pub fn render(tab: &mut DbTab, _window: &mut Window, cx: &mut Context<DbTab>) -> impl IntoElement {
    let addr = tab.addr();
    let cur_type = tab.selected_type();
    let len = tab.selected_len();

    v_flex()
        .flex_1()
        .min_h_0()
        .child(top_bar(tab, cx, addr, cur_type, len))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .child(Table::new(&tab.table_state).large()),
        )
}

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
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("地址"),
                )
                .child(div().w(px(100.)).child(Input::new(&tab.addr_input)))
                .child(
                    Button::new("nudge-m10")
                        .ghost()
                        .xsmall()
                        .label("-10")
                        .on_click(
                            cx.listener(|tab, _, window, cx| tab.nudge_addr(-10, window, cx)),
                        ),
                )
                .child(
                    Button::new("nudge-m1")
                        .ghost()
                        .xsmall()
                        .label("-1")
                        .on_click(cx.listener(|tab, _, window, cx| tab.nudge_addr(-1, window, cx))),
                )
                .child(
                    Button::new("nudge-p1")
                        .ghost()
                        .xsmall()
                        .label("+1")
                        .on_click(cx.listener(|tab, _, window, cx| tab.nudge_addr(1, window, cx))),
                )
                .child(
                    Button::new("nudge-p10")
                        .ghost()
                        .xsmall()
                        .label("+10")
                        .on_click(cx.listener(|tab, _, window, cx| tab.nudge_addr(10, window, cx))),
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
                        .child(format!("类型 {} · 占用长度 {} 字节", cur_type.label(), len)),
                ),
        )
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().primary)
                        .child(format!("数据类型: {}", cur_type.label())),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("（在列表中选中行可直接下拉修改；String 需弹框设定长度）"),
                )
                .when(is_string, |this| {
                    this.child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("String 长度"),
                    )
                    .child(
                        div()
                            .w(px(76.))
                            .child(Input::new(&tab.str_len_input).small()),
                    )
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
