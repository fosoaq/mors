//! A one-line text field: typing, Backspace, paste, Escape clears, Enter submits.

use super::theme::*;
use gpui::{
    AnimationExt, App, Div, FocusHandle, KeyDownEvent, SharedString, Stateful, Window, div, prelude::*, px, rgb,
};

pub struct Field {
    pub text: String,
    pub focus: FocusHandle,
    placeholder: &'static str,
    secret: bool,
}

pub enum Key {
    Changed,
    Enter,
    Ignored,
}

impl Field {
    pub fn new(cx: &mut App, placeholder: &'static str, secret: bool) -> Field {
        Field { text: String::new(), focus: cx.focus_handle(), placeholder, secret }
    }

    pub fn key(&mut self, ev: &KeyDownEvent, cx: &mut App) -> Key {
        let k = &ev.keystroke;
        if k.modifiers.platform || k.modifiers.control {
            if k.key == "v" {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    self.text.push_str(text.lines().next().unwrap_or("").trim_end());
                    return Key::Changed;
                }
            }
            if k.key == "backspace" {
                self.text.clear();
                return Key::Changed;
            }
            return Key::Ignored;
        }
        match k.key.as_str() {
            "enter" => Key::Enter,
            "backspace" => {
                self.text.pop();
                Key::Changed
            }
            "escape" => {
                if self.text.is_empty() {
                    Key::Ignored
                } else {
                    self.text.clear();
                    Key::Changed
                }
            }
            _ => match &k.key_char {
                Some(ch) if ch.chars().all(|c| !c.is_control()) && !(self.secret && ch.trim().is_empty()) => {
                    self.text.push_str(ch);
                    Key::Changed
                }
                _ => Key::Ignored,
            },
        }
    }

    /// The field's box; the caller adds `on_key_down` and focus on click.
    pub fn view(&self, id: &'static str, window: &Window, icon_name: Option<&'static str>) -> Stateful<Div> {
        let focused = self.focus.is_focused(window);
        let shown: SharedString = if self.text.is_empty() {
            gpui::SharedString::from(mors_launcher::i18n::tr(self.placeholder).into_owned())
        } else if self.secret {
            let n = self.text.chars().count();
            let tail: String = self.text.chars().skip(n.saturating_sub(4)).collect();
            format!("{}{tail}", "•".repeat(n.saturating_sub(4).min(28))).into()
        } else {
            self.text.clone().into()
        };
        let empty = self.text.is_empty();
        let words = div()
            .flex_none()
            .whitespace_nowrap()
            .text_size(px(13.))
            .when(self.secret, |d| d.font_family(MONO))
            .text_color(rgb(if empty { FAINT } else { INK }))
            .child(shown);
        div()
            .id(id)
            .track_focus(&self.focus)
            .h(px(36.))
            .px(px(12.))
            .rounded(px(9.))
            .bg(rgb(if focused { S2() } else { S1() }))
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_text()
            .overflow_hidden()
            .when_some(icon_name, |d, i| d.child(icon(i, 15., FAINT)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    // The caret stands where the next letter goes: before the hint, after the words.
                    .when(focused && empty, |d| d.child(caret(id)))
                    .child(words)
                    .when(focused && !empty, |d| d.child(caret(id))),
            )
    }
}

/// The blinking caret.
fn caret(id: &'static str) -> impl IntoElement {
    div().flex_none().w(px(1.5)).h(px(16.)).mx(px(1.)).bg(rgb(ACCENT)).with_animation(
        gpui::ElementId::Name(format!("{id}-caret").into()),
        gpui::Animation::new(std::time::Duration::from_millis(1060)).repeat(),
        |d, t| d.opacity(if t < 0.55 { 1. } else { 0. }),
    )
}

impl super::Launcher {
    /// A field wired to the window: a click puts the caret in, typing calls `changed`, Enter `enter`.
    pub fn input(
        &mut self,
        id: &'static str,
        which: fn(&mut super::Launcher) -> &mut Field,
        icon_name: Option<&'static str>,
        changed: fn(&mut super::Launcher, &mut gpui::Context<super::Launcher>),
        enter: fn(&mut super::Launcher, &mut gpui::Context<super::Launcher>),
        window: &mut Window,
        cx: &mut gpui::Context<super::Launcher>,
    ) -> Stateful<Div> {
        which(self)
            .view(id, window, icon_name)
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                window.focus(&which(this).focus, cx);
                cx.notify();
            }))
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, _, cx| {
                match which(this).key(ev, cx) {
                    Key::Enter => {
                        enter(this, cx);
                        cx.stop_propagation();
                    }
                    Key::Changed => {
                        changed(this, cx);
                        cx.stop_propagation();
                    }
                    Key::Ignored => {}
                }
                cx.notify();
            }))
    }
}
