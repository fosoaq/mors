//! The Mors launcher's window: a GitHub token once, then Install / Update / Play, the account,
//! and what Horizon's program says.

use gpui::{
    actions, div, point, prelude::*, px, rgb, rgba, size, App, Bounds, ClickEvent, Context, FocusHandle,
    FontWeight, KeyBinding, KeyDownEvent, SharedString, TitlebarOptions, Window, WindowBounds,
    WindowOptions,
};
use mors_launcher::{
    flow::{self, Event},
    home::Home,
    keychain,
};
use std::borrow::Cow;

actions!(mors, [Quit]);

const LOGO_FONT: &[u8] = include_bytes!("../assets/fonts/Unbounded-Bold.ttf");
const UI_FONT: &[u8] = include_bytes!("../assets/fonts/Manrope-regular.ttf");
const UI_FONT_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Manrope-semibold.ttf");
const TOKEN_LINK: &str = "https://github.com/settings/personal-access-tokens/new";

// OLED: true black, one warm accent: the black hole's disk (the title screen's NASA panorama).
const BG: u32 = 0x000000;
const PANEL: u32 = 0x0b0b0f;
const LINE: u32 = 0x1c1d24;
const INK: u32 = 0xeceef4;
const DIM: u32 = 0x8a8d9a;
const ACCENT: u32 = 0xff9a4d;
const BAD: u32 = 0xff6b7a;

#[derive(PartialEq)]
enum Screen {
    Token,
    Main,
}

struct Launcher {
    home: Home,
    screen: Screen,
    token: String,
    token_focus: FocusHandle,
    busy: bool,
    playing: bool,
    status: String,
    error: Option<String>,
    log: Vec<String>,
    progress: Option<(String, u64, u64)>,
    code: Option<(String, String)>,
    account: Option<String>,
    installed: Option<String>,
    newest: Option<(String, bool)>,
}

impl Launcher {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = Home::locate();
        let screen = if keychain::get(&home).is_some() { Screen::Main } else { Screen::Token };
        let token_focus = cx.focus_handle();
        if screen == Screen::Token {
            window.focus(&token_focus, cx);
        }
        let mut this = Launcher {
            home,
            screen,
            token: String::new(),
            token_focus,
            busy: false,
            playing: false,
            status: String::new(),
            error: None,
            log: Vec::new(),
            progress: None,
            code: None,
            account: None,
            installed: None,
            newest: None,
        };
        if this.screen == Screen::Main {
            this.start(cx, flow::look);
        }
        this
    }

    /// Runs `step` on a worker thread and shows what it reports.
    fn start(&mut self, cx: &mut Context<Self>, step: fn(&Home, &flow::Tx)) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        self.progress = None;
        let (tx, rx) = async_channel::unbounded();
        let home = self.home.clone();
        std::thread::spawn(move || step(&home, &tx));
        cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let done = matches!(event, Event::Done(_));
                if this.update(cx, |this, cx| {
                    this.apply(event);
                    cx.notify();
                })
                .is_err()
                    || done
                {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn apply(&mut self, event: Event) {
        match event {
            Event::Log(line) => {
                self.log.push(line);
                let extra = self.log.len().saturating_sub(200);
                self.log.drain(..extra);
            }
            Event::Status(s) => self.status = s,
            Event::Progress(what, done, total) => self.progress = Some((what, done, total)),
            Event::Code(link, code) => self.code = Some((link, code)),
            Event::Account(a) => {
                self.account = a;
                self.code = None;
            }
            Event::Release { version, installed } => self.newest = Some((version, installed)),
            Event::Installed(v) => self.installed = v,
            Event::Playing(p) => self.playing = p,
            Event::Done(result) => {
                self.busy = false;
                self.progress = None;
                self.code = None;
                match result {
                    Ok(()) => {
                        if self.screen == Screen::Token {
                            self.screen = Screen::Main;
                            self.token.clear();
                            self.busy = false;
                        }
                    }
                    Err(e) => self.error = Some(e),
                }
            }
        }
    }

    fn save_token(&mut self, cx: &mut Context<Self>) {
        let token = self.token.trim().to_owned();
        if token.is_empty() || self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let (tx, rx) = async_channel::unbounded();
        let home = self.home.clone();
        std::thread::spawn(move || flow::save_token(&home, &token, &tx));
        cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let done = matches!(&event, Event::Done(Ok(())));
                let over = matches!(&event, Event::Done(_));
                let _ = this.update(cx, |this, cx| {
                    this.apply(event);
                    if done {
                        this.busy = false;
                        this.start(cx, flow::look);
                    }
                    cx.notify();
                });
                if over {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn type_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if k.modifiers.platform || k.modifiers.control {
            if k.key == "v" {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    self.token.push_str(text.lines().next().unwrap_or("").trim());
                }
            }
            return;
        }
        match k.key.as_str() {
            "enter" => self.save_token(cx),
            "backspace" => {
                self.token.pop();
            }
            "escape" => self.token.clear(),
            _ => {
                if let Some(ch) = &k.key_char {
                    if ch.chars().all(|c| !c.is_control() && !c.is_whitespace()) {
                        self.token.push_str(ch);
                    }
                }
            }
        }
    }

    fn primary(&self) -> Option<(&'static str, fn(&Home, &flow::Tx))> {
        if self.busy || self.playing {
            return None;
        }
        match (&self.installed, &self.newest) {
            (None, _) => Some(("Install", flow::install)),
            (Some(_), Some((_, false))) => Some(("Update", flow::install)),
            (Some(_), _) if self.account.is_none() => Some(("Sign in", flow::sign_in)),
            (Some(_), _) => Some(("Play", flow::play)),
        }
    }
}

fn logo(size: f32) -> gpui::Div {
    div()
        .font_family("Unbounded")
        .font_weight(FontWeight::BOLD)
        .text_size(px(size))
        .text_color(rgb(INK))
        .child("MORS")
}

fn button(id: &'static str, label: impl Into<SharedString>, primary: bool) -> gpui::Stateful<gpui::Div> {
    let base = div()
        .id(id)
        .px(px(if primary { 34. } else { 14. }))
        .py(px(if primary { 13. } else { 7. }))
        .rounded(px(10.))
        .cursor_pointer()
        .text_size(px(if primary { 15. } else { 12. }))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label.into());
    if primary {
        base.bg(rgb(ACCENT)).text_color(rgb(BG)).hover(|s| s.bg(rgb(0xffb27a)))
    } else {
        base.bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(LINE))
            .text_color(rgb(INK))
            .hover(|s| s.border_color(rgb(ACCENT)))
    }
}

impl Launcher {
    fn token_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let focused = self.token_focus.is_focused(window);
        let shown = if self.token.is_empty() {
            "github_pat_…".to_string()
        } else {
            let n = self.token.chars().count();
            let tail: String = self.token.chars().skip(n.saturating_sub(4)).collect();
            format!("{}{tail}", "•".repeat(n.saturating_sub(4).min(28)))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .max_w(px(520.))
            .child(logo(34.))
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(rgb(INK))
                    .child("Mors lives in a private GitHub repository. Paste a token that can read fosoaq/mors."),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(DIM))
                    .child("A fine-grained token: Repository access → only fosoaq/mors, Permissions → Contents: Read-only. It is kept in the macOS keychain."),
            )
            .child(
                div()
                    .id("token-field")
                    .track_focus(&self.token_focus)
                    .px(px(14.))
                    .py(px(11.))
                    .rounded(px(10.))
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(if focused { ACCENT } else { LINE }))
                    .text_size(px(13.))
                    .font_family("Menlo")
                    .text_color(rgb(if self.token.is_empty() { DIM } else { INK }))
                    .cursor_text()
                    .child(shown)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        window.focus(&this.token_focus, cx);
                        cx.notify();
                    }))
                    .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                        this.type_key(ev, cx);
                        cx.stop_propagation();
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .items_center()
                    .child(
                        button("save-token", if self.busy { "Checking…" } else { "Save" }, true)
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_token(cx))),
                    )
                    .child(
                        button("make-token", "Create a token on GitHub", false)
                            .on_click(|_: &ClickEvent, _, cx: &mut App| cx.open_url(TOKEN_LINK)),
                    ),
            )
    }

    fn main_screen(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let version = match (&self.installed, &self.newest) {
            (Some(v), Some((n, false))) => format!("Mors {v} installed · {n} is out"),
            (Some(v), _) => format!("Mors {v}"),
            (None, Some((n, _))) => format!("Mors {n} is ready to install"),
            (None, None) => "Mors is not installed".into(),
        };
        let account = match &self.account {
            Some(name) => div().text_color(rgb(INK)).child(name.clone()),
            None => div().text_color(rgb(DIM)).child("No account"),
        };
        let mut center = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(14.))
            .child(logo(54.))
            .child(div().text_size(px(13.)).text_color(rgb(DIM)).child(version));
        if let Some((link, code)) = self.code.clone() {
            let open = link.clone();
            center = center.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .p(px(16.))
                    .rounded(px(12.))
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(LINE))
                    .child(div().text_size(px(12.)).text_color(rgb(DIM)).child(format!("Open {link} and enter")))
                    .child(
                        div()
                            .font_family("Menlo")
                            .text_size(px(26.))
                            .text_color(rgb(ACCENT))
                            .child(code.clone()),
                    )
                    .child(
                        button("open-link", "Open the page (code copied)", false).on_click(
                            move |_: &ClickEvent, _, cx: &mut App| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(code.clone()));
                                cx.open_url(&open);
                            },
                        ),
                    ),
            );
        }
        center = match self.primary() {
            Some((label, step)) => center.child(
                button("primary", label, true)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.start(cx, step))),
            ),
            None => center.child(
                div()
                    .px(px(34.))
                    .py(px(13.))
                    .rounded(px(10.))
                    .bg(rgb(PANEL))
                    .text_color(rgb(DIM))
                    .text_size(px(15.))
                    .child(if self.playing { "Playing" } else { "Working…" }),
            ),
        };
        if let Some((what, done, total)) = &self.progress {
            let share = if *total > 0 { *done as f32 / *total as f32 } else { 0. };
            center = center.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .w(px(340.))
                    .child(
                        div().text_size(px(11.)).text_color(rgb(DIM)).child(format!(
                            "{what} · {:.0} of {:.0} MB",
                            *done as f64 / 1e6,
                            *total as f64 / 1e6
                        )),
                    )
                    .child(
                        div()
                            .h(px(4.))
                            .w_full()
                            .rounded(px(2.))
                            .bg(rgb(LINE))
                            .child(div().h_full().w(px(340. * share)).rounded(px(2.)).bg(rgb(ACCENT))),
                    ),
            );
        }
        if !self.status.is_empty() {
            center = center.child(div().text_size(px(12.)).text_color(rgb(DIM)).child(self.status.clone()));
        }
        if let Some(e) = &self.error {
            center = center.child(div().max_w(px(560.)).text_size(px(12.)).text_color(rgb(BAD)).child(e.clone()));
        }
        let lines: Vec<_> = self
            .log
            .iter()
            .rev()
            .take(6)
            .rev()
            .map(|l| div().whitespace_nowrap().overflow_hidden().child(l.clone()))
            .collect();
        div()
            .flex()
            .flex_col()
            .size_full()
            .justify_between()
            .child(
                div()
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(12.))
                    .child(account)
                    .when(self.account.is_some() && !self.busy, |d| {
                        d.child(
                            button("sign-in", "Other account", false)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.start(cx, flow::sign_in))),
                        )
                    })
                    .child(button("token", "Token", false).on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        if !this.busy {
                            this.screen = Screen::Token;
                            window.focus(&this.token_focus, cx);
                            cx.notify();
                        }
                    }))),
            )
            .child(center)
            .child(
                div()
                    .h(px(96.))
                    .p(px(10.))
                    .rounded(px(10.))
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(LINE))
                    .overflow_hidden()
                    .font_family("Menlo")
                    .text_size(px(10.5))
                    .text_color(rgba(0x8a8d9acc))
                    .flex()
                    .flex_col()
                    .justify_end()
                    .children(lines),
            )
    }
}

impl Render for Launcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.screen {
            Screen::Token => div()
                .flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(self.token_screen(window, cx)),
            Screen::Main => self.main_screen(cx),
        };
        div()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .font_family("Manrope")
            .pt(px(40.))
            .px(px(24.))
            .pb(px(20.))
            .child(body)
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.text_system()
            .add_fonts(vec![Cow::Borrowed(LOGO_FONT), Cow::Borrowed(UI_FONT), Cow::Borrowed(UI_FONT_SEMIBOLD)])
            .expect("the fonts load");
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
        cx.on_window_closed(|cx: &mut App, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(760.), px(520.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Mors".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(14.), px(14.))),
                }),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Launcher::new(window, cx)),
        )
        .expect("the window opens");
        cx.activate(true);
    });
}
