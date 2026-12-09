//! The look: graphite (or another palette of Settings → Appearance), three raised shades instead of borders, one amber accent (the black hole's
//! disk), Onest for every word and Unbounded for the MORS logo. Sentence case everywhere.

use std::sync::atomic::{AtomicUsize, Ordering};
use gpui::{div, prelude::*, px, rgb, rgba, svg, AppContext, Div, FontWeight, SharedString, Stateful, Svg};

/// The window's ground and its shades, one set per palette: the page, the window's bar and the
/// pages' column around it, fields/lists/menus, selected rows/chips/quiet buttons, hover/thumbnails.
/// Settings → Appearance; Graphite is the default.
pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    pub bg: u32,
    pub chrome: u32,
    pub s1: u32,
    pub s2: u32,
    pub s3: u32,
}

pub const PALETTES: [Palette; 6] = [
    Palette { id: "graphite", name: "Graphite", bg: 0x0c0c0e, chrome: 0x111114, s1: 0x16161a, s2: 0x1f1f24, s3: 0x29292f },
    Palette { id: "oled", name: "OLED black", bg: 0x000000, chrome: 0x0a0a0c, s1: 0x0e0e10, s2: 0x17171a, s3: 0x202024 },
    Palette { id: "warm", name: "Warm night", bg: 0x0d0b09, chrome: 0x13100d, s1: 0x191512, s2: 0x231e19, s3: 0x2d2721 },
    Palette { id: "horizon", name: "Event horizon", bg: 0x100a07, chrome: 0x170f0a, s1: 0x1d140e, s2: 0x281c14, s3: 0x33251b },
    Palette { id: "space", name: "Deep space", bg: 0x070910, chrome: 0x0b0e16, s1: 0x10131c, s2: 0x181c27, s3: 0x212633 },
    Palette { id: "dusk", name: "Dusk", bg: 0x0b0a10, chrome: 0x100e16, s1: 0x15131d, s2: 0x1e1b28, s3: 0x282433 },
];

static PALETTE: AtomicUsize = AtomicUsize::new(0);

/// Picks the palette by its id (an unknown one: Graphite).
pub fn set_palette(id: &str) {
    PALETTE.store(PALETTES.iter().position(|p| p.id == id).unwrap_or(0), Ordering::Relaxed);
}

pub fn palette() -> &'static Palette {
    &PALETTES[PALETTE.load(Ordering::Relaxed)]
}

#[allow(non_snake_case)]
pub fn BG() -> u32 {
    palette().bg
}
#[allow(non_snake_case)]
pub fn CHROME() -> u32 {
    palette().chrome
}
#[allow(non_snake_case)]
pub fn S1() -> u32 {
    palette().s1
}
#[allow(non_snake_case)]
pub fn S2() -> u32 {
    palette().s2
}
#[allow(non_snake_case)]
pub fn S3() -> u32 {
    palette().s3
}
pub const INK: u32 = 0xecebe8;
pub const DIM: u32 = 0x8a8884;
pub const FAINT: u32 = 0x55534f;
pub const ACCENT: u32 = 0xff9a4d;
pub const ACCENT_HI: u32 = 0xffb27a;
pub const ON_ACCENT: u32 = 0x140b04;
pub const GOOD: u32 = 0x7fcf9c;
pub const WARN: u32 = 0xe6b25e;
pub const BAD: u32 = 0xff7a70;

pub const UI: &str = "Onest";
pub const LOGO: &str = "Unbounded";
#[cfg(target_os = "macos")]
pub const MONO: &str = "Menlo";
#[cfg(windows)]
pub const MONO: &str = "Consolas";
#[cfg(all(unix, not(target_os = "macos")))]
pub const MONO: &str = "DejaVu Sans Mono";

pub fn text(size: f32, color: u32) -> Div {
    div().text_size(px(size)).text_color(rgb(color))
}

pub fn logo(size: f32) -> Div {
    div()
        .font_family(LOGO)
        .font_weight(FontWeight::BOLD)
        .text_size(px(size))
        .text_color(rgb(INK))
        .child("MORS")
}

pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg().path(format!("icons/{name}.svg")).size(px(size)).flex_none().text_color(rgb(color))
}

/// The one amber button on a screen.
pub fn primary(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .h(px(46.))
        .min_w(px(176.))
        .px(px(26.))
        .rounded(px(11.))
        .bg(rgb(ACCENT))
        .text_color(rgb(ON_ACCENT))
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(15.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(ACCENT_HI)))
        .child(label.into())
}

/// The primary button's place while it can't be pressed for its main job (busy, playing).
pub fn quiet_big(id: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .h(px(46.))
        .min_w(px(176.))
        .px(px(26.))
        .rounded(px(11.))
        .bg(rgb(S2()))
        .text_color(rgb(INK))
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(15.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(10.))
}

/// A filled secondary button.
pub fn button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .px(px(13.))
        .py(px(8.))
        .rounded(px(9.))
        .bg(rgb(S2()))
        .text_color(rgb(INK))
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(13.))
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(S3())))
        .child(label.into())
}

/// Text that acts: dim, ink on hover.
pub fn link(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .px(px(8.))
        .py(px(6.))
        .rounded(px(8.))
        .text_color(rgb(DIM))
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(13.))
        .flex()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .hover(|s| s.text_color(rgb(INK)))
        .child(label.into())
}

/// One choice of a row of choices (tabs, filters).
pub fn tab(id: impl Into<SharedString>, label: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .px(px(12.))
        .py(px(6.))
        .rounded(px(9.))
        .text_size(px(13.5))
        .font_weight(FontWeight::MEDIUM)
        .flex()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .when(on, |d| d.bg(rgb(S2())).text_color(rgb(INK)))
        .when(!on, |d| d.text_color(rgb(DIM)).hover(|s| s.text_color(rgb(INK))))
        .child(label.into())
}

/// A tab with an icon before its words; the icon lights with the words on hover.
pub fn icon_tab(id: impl Into<SharedString>, name: &'static str, label: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    let id: SharedString = id.into();
    let group = SharedString::from(format!("g-{id}"));
    div()
        .id(gpui::ElementId::Name(id))
        .group(group.clone())
        .px(px(12.))
        .py(px(6.))
        .rounded(px(9.))
        .text_size(px(13.5))
        .font_weight(FontWeight::MEDIUM)
        .flex()
        .items_center()
        .gap(px(7.))
        .cursor_pointer()
        .when(on, |d| d.bg(rgb(S2())).text_color(rgb(INK)))
        .when(!on, |d| d.text_color(rgb(DIM)).hover(|s| s.text_color(rgb(INK))))
        .child(
            icon(name, 14., if on { ACCENT } else { FAINT }).when(!on, |i| i.group_hover(group, |s| s.text_color(rgb(INK)))),
        )
        .child(label.into())
}

pub fn switch(id: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .w(px(32.))
        .h(px(19.))
        .flex_none()
        .rounded_full()
        .bg(rgb(if on { ACCENT } else { S3() }))
        .cursor_pointer()
        .relative()
        .child(
            div()
                .absolute()
                .top(px(3.5))
                .left(px(if on { 16.5 } else { 3.5 }))
                .size(px(12.))
                .rounded_full()
                .bg(rgb(if on { ON_ACCENT } else { DIM })),
        )
}

/// A raised surface for menus and sheets.
pub fn menu(width: f32) -> Div {
    // Occluding: a press on the menu never reaches what lies under it (the layer that closes it).
    div()
        .occlude()
        .w(px(width))
        .p(px(6.))
        .rounded(px(12.))
        .bg(rgb(S1()))
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(1.))
}

pub fn menu_item(id: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .px(px(10.))
        .py(px(8.))
        .rounded(px(8.))
        .flex()
        .items_center()
        .gap(px(10.))
        .text_size(px(13.))
        .text_color(rgb(INK))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(S2())))
}

/// A label and a note under it, for menu items and setting rows.
pub fn two_lines(title: impl Into<SharedString>, note: Option<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .child(div().child(title.into()))
        .when_some(note, |d, n| d.child(text(11.5, DIM).child(n)))
}

/// A thin amber progress bar.
pub fn progress(share: f32, width: f32) -> Div {
    div()
        .w(px(width))
        .h(px(2.))
        .rounded(px(2.))
        .bg(rgb(S3()))
        .child(div().h_full().w(px(width * share.clamp(0., 1.))).rounded(px(2.)).bg(rgb(ACCENT)))
}

pub fn dim_rgba(color: u32, alpha: u8) -> gpui::Rgba {
    rgba(color << 8 | alpha as u32)
}

/// A square button with only an icon (its words in a tooltip).
pub fn icon_button(id: impl Into<SharedString>, name: &'static str, size: f32) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .size(px(size))
        .flex_none()
        .rounded(px(size * 0.26))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(S2())))
        .child(icon(name, (size * 0.5).round(), DIM))
}

/// A filled button with an icon before its words.
pub fn icon_text_button(id: impl Into<SharedString>, name: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .h(px(34.))
        .px(px(12.))
        .rounded(px(9.))
        .bg(rgb(S1()))
        .text_color(rgb(INK))
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(13.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(S2())))
        .child(icon(name, 15., DIM))
        .child(label.into())
}

/// A choice that opens a menu: its value and a chevron.
pub fn dropdown(id: impl Into<SharedString>, value: impl Into<SharedString>, open: bool) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .h(px(34.))
        .min_w(px(150.))
        .pl(px(12.))
        .pr(px(10.))
        .rounded(px(9.))
        .bg(rgb(if open { S3() } else { S2() }))
        .text_color(rgb(INK))
        .text_size(px(13.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(S3())))
        .child(value.into())
        .child(icon("chevron-down", 12., FAINT))
}

/// A key as a keycap: `R`, `Right Shift`, `Mouse 4`.
pub fn keycap(label: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .px(px(7.))
        .h(px(22.))
        .min_w(px(22.))
        .rounded(px(6.))
        .bg(rgb(S2()))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(INK))
        .child(label.into())
}

/// A number with its name over it (the Play page's facts).
pub fn fact(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(text(12., FAINT).child(label.into()))
        .child(text(17., INK).font_weight(FontWeight::SEMIBOLD).child(value.into()))
}

/// A small word on a shade, beside a name (Native, Modrinth, a category).
pub fn pill(label: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .text_size(px(11.))
        .text_color(rgb(DIM))
        .bg(rgb(S2()))
        .rounded(px(6.))
        .px(px(7.))
        .py(px(1.))
        .child(label.into())
}

/// An amber pill for Mors' own first-party mods.
pub fn accent_pill(label: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(ACCENT))
        .bg(dim_rgba(ACCENT, 0x22))
        .rounded(px(6.))
        .px(px(7.))
        .py(px(1.))
        .child(label.into())
}

/// The words a control shows on hover.
pub struct Tip(pub SharedString);

impl gpui::Render for Tip {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(300.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(8.))
            .bg(rgb(S2()))
            .shadow_lg()
            .font_family(UI)
            .text_size(px(12.))
            .line_height(px(17.))
            .text_color(rgb(INK))
            .child(self.0.clone())
    }
}

/// `el` with `words` shown on hover.
pub fn tip<E: gpui::StatefulInteractiveElement>(el: E, words: impl Into<SharedString>) -> E {
    let words: SharedString = words.into();
    el.tooltip(move |_, cx| cx.new(|_| Tip(words.clone())).into())
}
