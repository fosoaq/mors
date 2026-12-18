//! The pieces Accounts, Proxies and Profiles share (the mockups' `.win`, `.it`, `.side`, `.seg`).

use super::{t, theme::*};
use gpui::{Div, FontWeight, SharedString, Stateful, div, prelude::*, px, rgb};

/// The page: a title row on top, the list and the side below.
pub fn win(top: Div, list: impl IntoElement, side: impl IntoElement) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .px(px(36.))
        .pt(px(28.))
        .pb(px(28.))
        .gap(px(20.))
        .child(top)
        .child(div().flex_1().min_h(px(0.)).flex().gap(px(24.)).child(list).child(side))
}

/// The title row: the page's name, then whatever goes in it.
pub fn top(title: &'static str) -> Div {
    div().flex().items_center().gap(px(12.)).child(text(22., INK).font_weight(FontWeight::SEMIBOLD).child(t(title)))
}

/// The list's scrolling column.
pub fn list(id: &'static str) -> gpui::Stateful<Div> {
    div().id(id).flex_1().min_w(px(0.)).overflow_y_scroll().flex().flex_col().gap(px(2.))
}

/// A row of the list.
pub fn item(id: impl Into<SharedString>, selected: bool, group: SharedString) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .group(group)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(14.))
        .w_full()
        .h(px(58.))
        .pl(px(12.))
        .pr(px(14.))
        .rounded(px(11.))
        .cursor_pointer()
        .when(selected, |d| d.bg(rgb(S2())))
        .when(!selected, |d| d.hover(|s| s.bg(rgb(S1()))))
}

/// The panel at the right.
pub fn side() -> Div {
    div().w(px(340.)).flex_none().rounded(px(16.)).bg(rgb(S1())).p(px(20.)).flex().flex_col()
}

/// An accent button of the page's size.
pub fn main_button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .h(px(34.))
        .px(px(14.))
        .rounded(px(9.))
        .bg(rgb(ACCENT))
        .text_color(rgb(ON_ACCENT))
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(13.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(ACCENT_HI)))
        .child(label.into())
}

/// A small button inside a row ("Use").
pub fn use_button(id: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .h(px(30.))
        .px(px(14.))
        .rounded(px(8.))
        .bg(rgb(S3()))
        .text_color(rgb(INK))
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(13.))
        .flex()
        .flex_none()
        .items_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(ACCENT)).text_color(rgb(ON_ACCENT)))
        .child(t("Use"))
}

/// "Current", with its tick.
pub fn current() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(ACCENT))
        .child(icon("check", 14., ACCENT))
        .child(t("Current"))
}

/// A row of choices on one plate.
pub fn seg() -> Div {
    div().flex().flex_none().items_center().gap(px(2.)).p(px(3.)).rounded(px(10.)).bg(rgb(S2()))
}

/// One choice of a `seg`.
pub fn seg_item(id: impl Into<SharedString>, label: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .px(px(13.))
        .py(px(5.))
        .rounded(px(7.))
        .text_size(px(13.))
        .cursor_pointer()
        .when(on, |d| d.bg(rgb(S3())).text_color(rgb(INK)))
        .when(!on, |d| d.text_color(rgb(DIM)).hover(|s| s.text_color(rgb(INK))))
        .child(label.into())
}

/// A small heading over a block ("On keys").
pub fn section(words: &'static str) -> Div {
    div().pt(px(22.)).pb(px(10.)).child(text(13., DIM).font_weight(FontWeight::MEDIUM).child(t(words)))
}

/// A label over a field.
pub fn labelled(label: impl Into<SharedString>, field: impl IntoElement) -> Div {
    div().flex().flex_col().gap(px(6.)).pb(px(14.)).child(text(12.5, DIM).child(label.into())).child(field)
}

/// A line of dim words.
pub fn note(words: impl Into<SharedString>) -> Div {
    text(13., DIM).child(words.into())
}
