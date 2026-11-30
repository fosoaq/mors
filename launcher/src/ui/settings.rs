//! Settings, over any page: sections on the left, a search that finds rows across them, every
//! change saved at once.

use super::{field::Key, t, theme::*, Launcher, TOKEN_LINK};
use gpui::{div, prelude::*, px, rgb, ClickEvent, Context, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, SharedString, Window};
use mors_launcher::{
    cli, flow,
    i18n::{self, tr, trf},
    keychain,
    settings::{Language, WhilePlaying},
};

pub const SECTIONS: [&str; 8] = ["Accounts", "Updates", "Game", "Launcher", "Data", "Storage", "GitHub access", "About"];

#[derive(Clone, Copy)]
enum Row {
    Accounts,
    AutoInstall,
    KeepVersions,
    CheckNow,
    WhilePlaying,
    GameArgs,
    Language,
    Ping,
    Folder,
    Token,
    About,
}

impl Row {
    fn section(self) -> usize {
        match self {
            Row::Accounts => 0,
            Row::AutoInstall | Row::KeepVersions | Row::CheckNow => 1,
            Row::WhilePlaying | Row::GameArgs => 2,
            Row::Language => 3,
            Row::Ping => 4,
            Row::Folder => 5,
            Row::Token => 6,
            Row::About => 7,
        }
    }

    fn words(self) -> (&'static str, &'static str) {
        match self {
            Row::Accounts => ("Microsoft accounts", "The one that plays, the others, adding and signing out"),
            Row::AutoInstall => ("Install new versions by themselves", "A new Mors installs in the background while the launcher is open"),
            Row::KeepVersions => ("Versions kept after an update", "The one in use is always kept"),
            Row::CheckNow => ("Check for updates now", "The launcher also checks every five minutes"),
            Row::WhilePlaying => ("While the game runs", "What the launcher's window does"),
            Row::GameArgs => ("Game arguments", "Passed to the game as they are; Enter saves"),
            Row::Language => ("Language", "The launcher's; the game has its own"),
            Row::Ping => (
                "Count me in as playing now",
                "While you play, the game sends Horizon an anonymous ping once a minute, so launchers can show how many play. It holds a random number made at start, the Horizon version and your OS; never your account, servers or anything you do.",
            ),
            Row::Folder => ("Data folder", "Mors' builds, Minecraft's files, downloads and the game's instance"),
            Row::Token => ("GitHub token", "Needed while Mors' repository is private"),
            Row::About => ("Versions", "The launcher, Horizon's program, fonts and their licences"),
        }
    }

    const ALL: [Row; 11] = [
        Row::Accounts,
        Row::AutoInstall,
        Row::KeepVersions,
        Row::CheckNow,
        Row::WhilePlaying,
        Row::GameArgs,
        Row::Language,
        Row::Ping,
        Row::Folder,
        Row::Token,
        Row::About,
    ];
}

impl Launcher {
    pub fn settings_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let q = self.settings_search.text.trim().to_lowercase();
        let rows: Vec<Row> = Row::ALL
            .into_iter()
            .filter(|r| {
                if q.is_empty() {
                    return r.section() == self.settings_section;
                }
                let (a, b) = r.words();
                format!("{} {} {}", tr(a), tr(b), tr(SECTIONS[r.section()])).to_lowercase().contains(&q)
            })
            .collect();
        let nav = SECTIONS.iter().enumerate().map(|(i, s)| {
            let on = q.is_empty() && i == self.settings_section;
            div()
                .id(("sec", i))
                .px(px(10.))
                .py(px(7.))
                .rounded(px(8.))
                .text_size(px(13.))
                .cursor_pointer()
                .text_color(rgb(if on { INK } else { DIM }))
                .when(on, |d| d.bg(rgb(S2)))
                .hover(|s| s.text_color(rgb(INK)))
                .child(t(s))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.settings_section = i;
                    this.settings_search.text.clear();
                    cx.notify();
                }))
        }).collect::<Vec<_>>();
        let title: SharedString = if q.is_empty() { t(SECTIONS[self.settings_section]) } else { t("Found") };
        let body = rows.iter().map(|&r| self.setting_row(r, window, cx)).collect::<Vec<_>>();
        let nothing = body.is_empty();
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("settings")
                    .w(px(900.))
                    .h(px(580.))
                    .rounded(px(18.))
                    .bg(rgb(S1))
                    .shadow_lg()
                    .overflow_hidden()
                    .flex()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .w(px(230.))
                            .flex_none()
                            .bg(rgb(0x0b0b0d))
                            .pt(px(20.))
                            .px(px(14.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div().mb(px(10.)).child(
                                    self.settings_search
                                        .view("settings-search", window, Some("search"))
                                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                            window.focus(&this.settings_search.focus, cx);
                                            cx.notify();
                                        }))
                                        .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                                            if let Key::Changed | Key::Enter = this.settings_search.key(ev, cx) {
                                                cx.stop_propagation();
                                            }
                                            cx.notify();
                                        })),
                                ),
                            )
                            .children(nav),
                    )
                    .child(
                        div()
                            .id("settings-body")
                            .flex_1()
                            .min_w(px(0.))
                            .relative()
                            .px(px(34.))
                            .pt(px(24.))
                            .pb(px(24.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .id("settings-close")
                                    .absolute()
                                    .top(px(14.))
                                    .right(px(16.))
                                    .size(px(30.))
                                    .rounded(px(8.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(rgb(S2)))
                                    .child(icon("close", 15., DIM))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.settings_open = false;
                                        cx.notify();
                                    })),
                            )
                            .child(text(20., INK).font_weight(FontWeight::SEMIBOLD).mb(px(8.)).child(title))
                            .when(nothing, |d| d.child(text(13., DIM).child(t("No setting has that name. Try another word."))))
                            .children(body),
                    ),
            )
    }

    fn setting_row(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let (title, note) = row.words();
        let label = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(div().child(t(title)))
            .child(text(11.5, DIM).w_full().child(t(note)));
        let line = |control: gpui::AnyElement| {
            div().w_full().flex().items_center().gap(px(18.)).py(px(10.)).text_size(px(13.)).child(label).child(control).into_any_element()
        };
        match row {
            Row::Accounts => self.accounts_rows(cx),
            Row::AutoInstall => line(
                switch("s-auto", self.settings.auto_install)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.settings.auto_install = !this.settings.auto_install;
                        this.save_settings();
                        cx.notify();
                    }))
                    .into_any_element(),
            ),
            Row::KeepVersions => line(
                button("s-keep", self.settings.keep_versions.to_string())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.settings.keep_versions = this.settings.keep_versions % 5 + 1;
                        this.save_settings();
                        cx.notify();
                    }))
                    .into_any_element(),
            ),
            Row::CheckNow => line(
                button("s-check", t("Check"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.check_now(cx);
                        this.toast(tr("Asking GitHub…").into_owned());
                    }))
                    .into_any_element(),
            ),
            Row::WhilePlaying => {
                let label = match self.settings.while_playing {
                    WhilePlaying::Minimize => "Minimize the window",
                    WhilePlaying::Hide => "Hide the window",
                    WhilePlaying::Stay => "Keep it open",
                };
                line(
                    button("s-while", t(label))
                        .child(icon("chevron-down", 12., FAINT))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.settings.while_playing = match this.settings.while_playing {
                                WhilePlaying::Minimize => WhilePlaying::Hide,
                                WhilePlaying::Hide => WhilePlaying::Stay,
                                WhilePlaying::Stay => WhilePlaying::Minimize,
                            };
                            this.save_settings();
                            cx.notify();
                        }))
                        .into_any_element(),
                )
            }
            Row::GameArgs => line(
                div()
                    .w(px(260.))
                    .child(
                        self.game_args
                            .view("s-args", window, None)
                            .bg(rgb(BG))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                window.focus(&this.game_args.focus, cx);
                                this.load_game_args(cx);
                                cx.notify();
                            }))
                            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                                match this.game_args.key(ev, cx) {
                                    Key::Enter => {
                                        this.save_game_args(cx);
                                        cx.stop_propagation();
                                    }
                                    Key::Changed => cx.stop_propagation(),
                                    Key::Ignored => {}
                                }
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            ),
            Row::Language => {
                let label = match self.settings.language {
                    Language::System => tr("As the system").into_owned(),
                    Language::En => "English".into(),
                    Language::Ru => "Русский".into(),
                };
                line(
                    button("s-lang", label)
                        .child(icon("chevron-down", 12., FAINT))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.settings.language = match this.settings.language {
                                Language::System => Language::En,
                                Language::En => Language::Ru,
                                Language::Ru => Language::System,
                            };
                            i18n::set_language(this.settings.language);
                            this.save_settings();
                            window.refresh();
                            cx.notify();
                        }))
                        .into_any_element(),
                )
            }
            Row::Ping => line(
                switch("s-ping", self.settings.ping)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.settings.ping = !this.settings.ping;
                        this.save_settings();
                        cx.notify();
                    }))
                    .into_any_element(),
            ),
            Row::Folder => {
                let root = self.home.root.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(18.))
                    .py(px(10.))
                    .child(div().flex_1().min_w(px(0.)).child(two_lines(t(title), Some(root.display().to_string().into()))))
                    .child(link("s-folder", t("Open")).on_click(move |_: &ClickEvent, _, cx| cx.open_with_system(&root)))
                    .into_any_element()
            }
            Row::Token => {
                let has = keychain::get(&self.home).is_some();
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .py(px(10.))
                    .child(div().flex_1().min_w(px(0.)).child(two_lines(
                        t(title),
                        Some(if has { t("Kept in the system keychain") } else { t("None") }),
                    )))
                    .child(button("s-token", t("Replace")).on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.settings_open = false;
                        this.needs_token = true;
                        window.focus(&this.token.focus, cx);
                        cx.notify();
                    })))
                    .child(link("s-token-new", t("Make one on GitHub")).on_click(|_: &ClickEvent, _, cx| cx.open_url(TOKEN_LINK)))
                    .into_any_element()
            }
            Row::About => {
                let state = self.home.load();
                let lines = [
                    trf("Launcher {v}", &[("v", env!("CARGO_PKG_VERSION"))]),
                    match &self.installed {
                        Some(v) => trf("Mors {v}", &[("v", v)]),
                        None => tr("Mors is not installed").into_owned(),
                    },
                    match &state.cli {
                        Some(c) => trf("Horizon's program {v}", &[("v", &c.version)]),
                        None => String::new(),
                    },
                    match &state.client {
                        Some(c) => trf("Horizon {v}", &[("v", &c.horizon[..c.horizon.len().min(7)])]),
                        None => String::new(),
                    },
                    tr("Fonts: Onest and Unbounded, SIL Open Font License").into_owned(),
                    tr("Mors is free software under the GPL 3.0 or later").into_owned(),
                ];
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .py(px(10.))
                    .children(lines.into_iter().filter(|l| !l.is_empty()).map(|l| text(13., DIM).child(l)))
                    .into_any_element()
            }
        }
    }

    fn accounts_rows(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let rows = self.accounts.clone().into_iter().map(|a| {
            let (u1, u2, u3) = (a.uuid.clone(), a.uuid.clone(), a.uuid.clone());
            let note = if a.expired() {
                t("Microsoft · session ended")
            } else if a.selected {
                t("Microsoft · plays")
            } else {
                "Microsoft".into()
            };
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .py(px(8.))
                .child(self.head(&a.uuid, 32.))
                .child(div().flex_1().child(two_lines(a.name.clone(), Some(note))))
                .when(!a.selected && !a.expired(), |d| {
                    d.child(link(format!("s-use-{u1}"), t("Play as this one")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let u = u1.clone();
                        this.quiet(cx, move |h, tx| flow::account_do(h, tx, "select", &u));
                    })))
                })
                .when(a.expired(), |d| {
                    d.child(button(format!("s-ref-{u2}"), t("Sign in again")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let u = u2.clone();
                        this.start(cx, move |h, tx| flow::account_do(h, tx, "refresh", &u));
                    })))
                })
                .child(link(format!("s-out-{u3}"), t("Sign out")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let u = u3.clone();
                    this.quiet(cx, move |h, tx| flow::account_do(h, tx, "sign-out", &u));
                })))
        }).collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .children(rows)
            .child(
                div().pt(px(8.)).flex().child(button("s-add", t("Add an account")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.settings_open = false;
                    this.start(cx, flow::sign_in);
                }))),
            )
            .into_any_element()
    }

    fn cli(&self) -> Option<cli::Cli> {
        let c = self.home.load().cli.filter(|c| c.present())?;
        Some(cli::Cli::new(c.program, &self.home))
    }

    fn load_game_args(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.cli() else { return };
        if !self.game_args.text.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let args = cx.background_executor().spawn(async move { c.game_args() }).await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(a) = args {
                    if this.game_args.text.is_empty() {
                        this.game_args.text = a;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_game_args(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.cli() else { return };
        let args = self.game_args.text.clone();
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { c.set_game_args(&args) }).await;
            let _ = this.update(cx, |this, cx| {
                this.toast(match r {
                    Ok(()) => tr("Saved. The game starts with them next time.").into_owned(),
                    Err(e) => e,
                });
                cx.notify();
            });
        })
        .detach();
    }
}
