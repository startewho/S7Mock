//! Generic confirmation dialog with a custom OK label/variant.

use std::rc::Rc;

use gpui::{App, ParentElement, SharedString, Styled, Window, div};
use gpui_component::{
    ActiveTheme, WindowExt as _,
    button::ButtonVariant,
    dialog::DialogButtonProps,
};

/// Open a confirmation dialog. `on_ok` runs the action and closes the dialog.
pub fn open_confirm_dialog(
    window: &mut Window,
    cx: &mut App,
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    ok_text: impl Into<SharedString>,
    ok_variant: ButtonVariant,
    on_ok: impl Fn(&mut Window, &mut App) + 'static,
) {
    let title = title.into();
    let message = message.into();
    let ok_text = ok_text.into();
    let on_ok = Rc::new(on_ok);
    window.open_dialog(cx, move |dialog, _window, cx| {
        let on_ok = on_ok.clone();
        dialog
            .title(title.clone())
            .child(
                div()
                    .py_2()
                    .text_sm()
                    .text_color(cx.theme().foreground)
                    .child(message.clone()),
            )
            .confirm()
            .button_props(
                DialogButtonProps::default()
                    .ok_text(ok_text.clone())
                    .ok_variant(ok_variant)
                    .cancel_text("取消"),
            )
            .on_ok(move |_, window, cx| {
                on_ok(window, cx);
                true
            })
    });
}