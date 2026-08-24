//! 「地址-类型定义」弹框：在目标 `DbTab` 的某地址上新建/修改数据类型
//! （地址 / 类型 / String 长度），确认后写回对应的 DbTab 实体。

use std::rc::Rc;

use gpui::{Context, Styled, WeakEntity, Window, div, prelude::*, px};
use gpui_component::{
    ActiveTheme, IndexPath, Sizable as _, WindowExt as _,
    dialog::DialogButtonProps,
    h_flex,
    input::{Input, InputState},
    select::{SearchableVec, Select, SelectState},
    v_flex,
};

use crate::app::type_from_label;
use crate::entity::db_tab::{DbTab, TYPE_ITEMS};

pub fn open_type_define_dialog(
    window: &mut Window,
    cx: &mut Context<DbTab>,
    tab_weak: WeakEntity<DbTab>,
    addr: u16,
    type_label: String,
    str_len: usize,
) {
    let muted = cx.theme().muted_foreground;

    let addr_input =
        Rc::new(cx.new(|cx| InputState::new(window, cx).default_value(addr.to_string())));

    let type_items: Vec<String> = TYPE_ITEMS.iter().map(|s| s.to_string()).collect();
    let type_select = Rc::new(cx.new(|cx| {
        let mut s = SelectState::new(
            SearchableVec::new(type_items),
            Some(IndexPath::default()),
            window,
            cx,
        );
        s.set_selected_value(&type_label, window, cx);
        s
    }));

    let str_len_input =
        Rc::new(cx.new(|cx| InputState::new(window, cx).default_value(str_len.to_string())));

    let tab_weak = Rc::new(tab_weak);

    window.open_dialog(cx, move |dialog, _window, _cx| {
        let addr_input = addr_input.clone();
        let type_select = type_select.clone();
        let str_len_input = str_len_input.clone();
        let tab_weak = tab_weak.clone();
        dialog
            .title("地址-类型定义")
            .width(px(500.))
            .child(
                v_flex()
                    .gap_3()
                    .py_2()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().w(px(90.)).text_sm().text_color(muted).child("地址"))
                            .child(div().w(px(110.)).child(Input::new(&addr_input).small()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("0..1999，输入非法时保持原地址"),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .w(px(90.))
                                    .text_sm()
                                    .text_color(muted)
                                    .child("数据类型"),
                            )
                            .child(
                                div().w(px(170.)).child(
                                    Select::new(&type_select).small().placeholder("选择类型"),
                                ),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .w(px(90.))
                                    .text_sm()
                                    .text_color(muted)
                                    .child("String 长度"),
                            )
                            .child(div().w(px(90.)).child(Input::new(&str_len_input).small()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("仅 String 使用（1..254），占用字节 = 长度 + 2"),
                            ),
                    ),
            )
            .confirm()
            .button_props(
                DialogButtonProps::default()
                    .ok_text("确定")
                    .cancel_text("取消"),
            )
            .on_ok(move |_, window, cx| {
                let addr_text = addr_input.read(cx).value().to_string();
                let a = addr_text
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .map(|v| v.min(1999))
                    .unwrap_or(addr);

                let label = type_select
                    .read(cx)
                    .selected_value()
                    .cloned()
                    .unwrap_or_else(|| "Byte".to_string());

                let sl = str_len_input
                    .read(cx)
                    .value()
                    .trim()
                    .parse::<usize>()
                    .unwrap_or(str_len)
                    .clamp(1, 254);

                if let Some(t) = type_from_label(&label, sl) {
                    if let Some(tab) = tab_weak.upgrade() {
                        let _ = tab.update(cx, |tab, cx| tab.apply_definition(a, t, window, cx));
                    }
                }
                true
            })
    });
}
