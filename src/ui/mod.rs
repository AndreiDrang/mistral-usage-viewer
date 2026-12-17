pub mod billing;
pub mod pricing;
pub mod root;
pub mod setup;
pub mod text_input;
pub mod usage_table;

pub use root::RootView;

use gpui::{div, prelude::*, px, rgb, App, Div, MouseButton, MouseUpEvent, SharedString, Window};

pub fn button(
    label: &'static str,
    on_click: impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static,
) -> impl gpui::IntoElement {
    div()
        .id(label)
        .px(px(12.))
        .py(px(8.))
        .bg(rgb(0x2563eb))
        .text_color(rgb(0xffffff))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(0x1d4ed8)))
        .on_mouse_up(MouseButton::Left, on_click)
        .child(label)
}

pub fn section(title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .p(px(16.))
        .bg(rgb(0xffffff))
        .border_1()
        .border_color(rgb(0xe2e8f0))
        .rounded(px(8.))
        .child(
            div()
                .text_size(px(18.))
                .text_color(rgb(0x0f172a))
                .child(title),
        )
}

pub fn muted(content: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(0x64748b))
        .child(content.into())
}

pub fn field(label: &'static str, input: text_input::TextInputEntity) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(0x334155))
                .child(label),
        )
        .child(input)
}

pub fn link(label: &'static str, url: &'static str) -> impl gpui::IntoElement {
    div()
        .id(label)
        .text_color(rgb(0x2563eb))
        .cursor_pointer()
        .hover(|style| style.text_color(rgb(0x1d4ed8)))
        .on_mouse_up(
            MouseButton::Left,
            move |_: &MouseUpEvent, _: &mut Window, cx: &mut App| cx.open_url(url),
        )
        .child(label)
}
