//! Settings, over any page: sections on the left with their icons, a search that finds rows across
//! them, every change saved at once. The launcher's own (settings.json) beside the game's, which
//! Horizon's program keeps (`settings`, `game-args`, `instance launch`, `data`, `storage`).

use super::{field::Key, t, theme::*, Launcher, Page, REPO_LINK, TOKEN_LINK};
use gpui::{div, prelude::*, px, rgb, ClickEvent, Context, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, SharedString, Window};
use mors_launcher::{
    cli, disk, flow,
    i18n::{self, tr, trf},
    keychain,
    settings::{GameWindow, HoleLayout, Language, TitleSize, WhilePlaying},
    stats,
};
use serde_json::Value;

pub const SECTIONS: [(&str, &str); 10] = [
    ("General", "sliders-horizontal"),
    ("Appearance", "palette"),
    ("Accounts", "user"),
    ("Updates", "refresh-cw"),
    ("Game", "gamepad-2"),
    ("Network", "globe"),
    ("Storage", "hard-drive"),
    ("Data & privacy", "shield"),
    ("GitHub access", "keyboard"),
    ("About", "info"),
];
pub const ACCOUNTS: usize = 2;

/// What Horizon's program keeps, read when Settings opens.
#[derive(Default)]
pub struct CliSettings {
    pub loaded: bool,
    pub settings: Option<Value>,
    pub launch: Option<Value>,
    pub data: Option<Value>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Language,
    WhilePlaying,
    Accounts,
    AutoInstall,
    LauncherAuto,
    Launcher,
    ProfilesAuto,
    KeepVersions,
    Prune,
    CheckNow,
    GameArgs,
    Architecture,
    Wrapper,
    Env,
    PreLaunch,
    PostExit,
    Shortcut,
    Proxy,
    Disk,
    CacheLimit,
    Folder,
    Ping,
    Collection,
    Token,
    About,
    GameWindow,
    GameSize,
    HoleLayout,
    HoleArt,
    WholePage,
    TitleSize,
    Palette,
}

impl Row {
    const ALL: [Row; 32] = [
        Row::Language,
        Row::WhilePlaying,
        Row::Accounts,
        Row::AutoInstall,
        Row::LauncherAuto,
        Row::ProfilesAuto,
        Row::KeepVersions,
        Row::Prune,
        Row::Launcher,
        Row::CheckNow,
        Row::GameWindow,
        Row::GameSize,
        Row::GameArgs,
        Row::Architecture,
        Row::Wrapper,
        Row::Env,
        Row::PreLaunch,
        Row::PostExit,
        Row::Shortcut,
        Row::Proxy,
        Row::Disk,
        Row::CacheLimit,
        Row::Folder,
        Row::Ping,
        Row::Collection,
        Row::Token,
        Row::About,
        Row::HoleLayout,
        Row::HoleArt,
        Row::WholePage,
        Row::TitleSize,
        Row::Palette,
    ];

    fn section(self) -> usize {
        match self {
            Row::Language | Row::WhilePlaying => 0,
            Row::HoleLayout | Row::HoleArt | Row::WholePage | Row::TitleSize | Row::Palette => 1,
            Row::Accounts => 2,
            Row::AutoInstall | Row::LauncherAuto | Row::Launcher | Row::ProfilesAuto | Row::KeepVersions | Row::Prune | Row::CheckNow => 3,
            Row::GameWindow | Row::GameSize | Row::GameArgs | Row::Architecture | Row::Wrapper | Row::Env | Row::PreLaunch | Row::PostExit | Row::Shortcut => 4,
            Row::Proxy => 5,
            Row::Disk | Row::CacheLimit | Row::Folder => 6,
            Row::Ping | Row::Collection => 7,
            Row::Token => 8,
            Row::About => 9,
        }
    }

    fn words(self) -> (&'static str, &'static str) {
        match self {
            Row::Language => ("Language", "The launcher's; the game has its own"),
            Row::WhilePlaying => ("While the game runs", "What the launcher's window does"),
            Row::Accounts => ("Microsoft accounts", "The one that plays, the others, adding and signing out"),
            Row::AutoInstall => ("Install new versions of Mors by themselves", "While the launcher is open: downloaded beside the game, installed once it is closed"),
            Row::LauncherAuto => ("Update the launcher by itself", "Downloaded in the background, installed when you close the launcher"),
            Row::Launcher => ("Launcher version", "A newer launcher: its download, installing it, what changed"),
            Row::ProfilesAuto => ("Keep the profiles from Mors up to date", "A profile you changed is never overwritten"),
            Row::KeepVersions => ("Versions kept after an update", "The one in use is always kept"),
            Row::Prune => ("Delete old game builds", "Horizon's program removes builds no one uses after an install"),
            Row::CheckNow => ("Check for updates now", "The launcher also checks every five minutes"),
            Row::GameArgs => ("Game arguments", "Passed to the game as they are; Enter saves"),
            Row::Architecture => ("Game architecture", "Auto picks your computer's own"),
            Row::Wrapper => ("Wrapper command", "The game runs through it, for example nice -n 5; Enter saves"),
            Row::Env => ("Environment variables", "NAME=value NAME2=value; Enter saves"),
            Row::PreLaunch => ("Before the game starts", "A shell command; the game starts only if it succeeds; Enter saves"),
            Row::PostExit => ("After the game exits", "A shell command; Enter saves"),
            Row::Shortcut => ("Desktop shortcut", "An app on the desktop that plays Mors in one click"),
            Row::Proxy => ("Proxy", "http://host:port or socks5://host:port for the launcher's downloads; empty for none; Enter saves"),
            Row::Disk => ("Disk space", "What Mors keeps on this computer"),
            Row::CacheLimit => ("Cache limit", "Older caches go once they take more than this"),
            Row::Folder => ("Data folder", "Mors' builds, Minecraft's files, downloads and the game's worlds"),
            Row::Ping => (
                "Count me in as playing now",
                "While you play, the game sends Horizon an anonymous ping once a minute, so launchers can show how many play. It holds a random number made at start, the Horizon version and your OS; never your account, servers or anything you do.",
            ),
            Row::Collection => ("Horizon's data collection", "Off until you allow a kind; nothing leaves without it"),
            Row::Token => ("Access token", "GitLab's or GitHub's, needed while Mors' repository is private"),
            Row::About => ("Versions", "The launcher, Horizon's program, fonts and their licences"),
            Row::GameWindow => ("Game window", "How the game opens; F11 in the game still switches full screen"),
            Row::GameSize => ("Window size", "In points; the default is wide, 21:9, three quarters of the screen"),
            Row::HoleLayout => ("The black hole on Play", "Where the picture sits in a window of the usual size"),
            Row::HoleArt => ("The black hole's picture", "Views out of NASA's 8K frames of the same black hole"),
            Row::WholePage => ("Behind the whole page in a big window", "From 1800 × 1000 points, full screen on most monitors; a smaller window keeps the choice above"),
            Row::TitleSize => ("Size of the Mors title", "The name and version over the Play button"),
            Row::Palette => ("Background colour", "The window's black and its shades, on every page"),
        }
    }

    /// The dropdown it opens, if any.
    fn menu_key(self) -> &'static str {
        match self {
            Row::Language => "language",
            Row::WhilePlaying => "while",
            Row::KeepVersions => "keep",
            Row::Architecture => "arch",
            Row::CacheLimit => "cache",
            Row::GameWindow => "game-window",
            Row::GameSize => "game-size",
            Row::HoleLayout => "hole-layout",
            Row::HoleArt => "hole-art",
            Row::TitleSize => "title-size",
            Row::Palette => "palette",
            _ => "",
        }
    }
}

impl Launcher {
    fn settings_cli(&self) -> Option<cli::Cli> {
        let c = self.home.load().cli.filter(|c| c.present())?;
        Some(cli::Cli::new(c.program, &self.home))
    }

    /// Reads what Horizon's program keeps (once per opening, and after a change).
    pub fn load_cli_settings(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.settings_cli() else { return };
        self.cli_settings.loaded = true;
        cx.spawn(async move |this, cx| {
            let (s, l, d) = cx
                .background_executor()
                .spawn(async move {
                    let json = |args: &[&str]| c.run_quiet(args).ok().and_then(|o| serde_json::from_str::<Value>(&o).ok());
                    (
                        json(&["settings", "--json"]),
                        json(&["instance", "launch", cli::INSTANCE, "--json"]),
                        json(&["data", "status", "--json"]),
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let cs = &mut this.cli_settings;
                cs.settings = s.or(cs.settings.take());
                cs.launch = l.or(cs.launch.take());
                cs.data = d.or(cs.data.take());
                let get = |v: &Option<Value>, k: &str| v.as_ref().and_then(|v| v[k].as_str()).unwrap_or_default().to_owned();
                if this.game_args.text.is_empty() {
                    this.game_args.text = get(&this.cli_settings.settings, "game_args");
                }
                if this.proxy.text.is_empty() {
                    this.proxy.text = get(&this.cli_settings.settings, "proxy");
                }
                if this.wrapper.text.is_empty() {
                    this.wrapper.text = get(&this.cli_settings.launch, "wrapper");
                }
                if this.pre_launch.text.is_empty() {
                    this.pre_launch.text = get(&this.cli_settings.launch, "pre_launch");
                }
                if this.post_exit.text.is_empty() {
                    this.post_exit.text = get(&this.cli_settings.launch, "post_exit");
                }
                if this.env_vars.text.is_empty() {
                    if let Some(Value::Object(env)) = this.cli_settings.launch.as_ref().map(|l| l["env"].clone()) {
                        this.env_vars.text = env.iter().map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or_default())).collect::<Vec<_>>().join(" ");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs one of Horizon's program's setting commands, then reads them again.
    fn cli_set(&mut self, args: Vec<String>, saved: &'static str, cx: &mut Context<Self>) {
        let Some(c) = self.settings_cli() else {
            self.toast(tr("Install Mors first.").into_owned());
            return;
        };
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    let a: Vec<&str> = args.iter().map(String::as_str).collect();
                    c.run_quiet(&a)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(_) => this.toast(tr(saved).into_owned()),
                    Err(e) => this.toast(e),
                }
                this.load_cli_settings(cx);
            });
        })
        .detach();
    }

    pub fn settings_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.cli_settings.loaded {
            self.load_cli_settings(cx);
        }
        let q = self.settings_search.text.trim().to_lowercase();
        let rows: Vec<Row> = Row::ALL
            .into_iter()
            .filter(|r| *r != Row::GameSize || self.settings.game_window == GameWindow::Window)
            .filter(|r| {
                if q.is_empty() {
                    return r.section() == self.settings_section;
                }
                let (a, b) = r.words();
                format!("{} {} {} {a} {b}", tr(a), tr(b), tr(SECTIONS[r.section()].0)).to_lowercase().contains(&q)
            })
            .collect();
        let nav = SECTIONS
            .iter()
            .enumerate()
            .map(|(i, (s, ic))| {
                let on = q.is_empty() && i == self.settings_section;
                div()
                    .id(("sec", i))
                    .h(px(34.))
                    .px(px(10.))
                    .rounded(px(9.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(13.))
                    .cursor_pointer()
                    .text_color(rgb(if on { INK } else { DIM }))
                    .when(on, |d| d.bg(rgb(S2())))
                    .hover(|s| s.text_color(rgb(INK)).bg(rgb(S2())))
                    .child(icon(ic, 15., if on { ACCENT } else { FAINT }))
                    .child(t(s))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.settings_section = i;
                        this.settings_search.text.clear();
                        this.settings_menu = None;
                        cx.notify();
                    }))
            })
            .collect::<Vec<_>>();
        let title: SharedString = if q.is_empty() { t(SECTIONS[self.settings_section].0) } else { t("Found") };
        let body = rows.iter().map(|&r| self.setting_row(r, window, cx)).collect::<Vec<_>>();
        let nothing = body.is_empty();
        let height = (f32::from(window.viewport_size().height) - 80.).min(620.);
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
                    .w(px(920.))
                    .h(px(height))
                    .rounded(px(18.))
                    .bg(rgb(S1()))
                    .shadow_lg()
                    .overflow_hidden()
                    .flex()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .w(px(232.))
                            .flex_none()
                            .bg(rgb(CHROME()))
                            .pt(px(18.))
                            .px(px(12.))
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
                            .pt(px(22.))
                            .pb(px(24.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                tip(icon_button("settings-close", "x", 32.), t("Close · Esc"))
                                    .absolute()
                                    .top(px(14.))
                                    .right(px(14.))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.settings_open = false;
                                        this.settings_menu = None;
                                        cx.notify();
                                    })),
                            )
                            .child(text(20., INK).font_weight(FontWeight::SEMIBOLD).mb(px(8.)).child(title))
                            .when(nothing, |d| d.child(text(13., DIM).child(t("No setting has that name. Try another word."))))
                            .children(body),
                    ),
            )
    }

    /// A dropdown in a setting row: its value, and when open its choices (label, chosen, what a click does).
    fn setting_choice(
        &mut self,
        row: Row,
        value: SharedString,
        choices: Vec<(SharedString, bool, Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)>)>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let key = row.menu_key();
        let open = self.settings_menu == Some(key);
        let mut wrap = div().relative().child(dropdown(format!("sd-{key}"), value, open).min_w(px(190.)).on_click(cx.listener(
            move |this, _: &ClickEvent, _, cx| {
                this.settings_menu = if this.settings_menu == Some(key) { None } else { Some(key) };
                cx.notify();
            },
        )));
        if open {
            let items = choices
                .into_iter()
                .enumerate()
                .map(|(i, (label, chosen, act))| {
                    menu_item(format!("sdi-{key}-{i}"))
                        .child(label)
                        .child(div().flex_1())
                        .when(chosen, |d| d.child(icon("check", 14., ACCENT)))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            act(this, cx);
                            this.settings_menu = None;
                            cx.notify();
                        }))
                })
                .collect::<Vec<_>>();
            wrap = wrap.child(gpui::deferred(div().absolute().top(px(38.)).right_0().child(menu(220.).occlude().children(items))).with_priority(2));
        }
        wrap.into_any_element()
    }

    /// A one-line field in a setting row; Enter runs `save`.
    fn setting_field(
        &mut self,
        id: &'static str,
        which: fn(&mut Launcher) -> &mut super::field::Field,
        save: fn(&mut Launcher, &mut Context<Launcher>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        div()
            .w(px(280.))
            .child(
                which(self)
                    .view(id, window, None)
                    .bg(rgb(BG()))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        window.focus(&which(this).focus, cx);
                        cx.notify();
                    }))
                    .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, _, cx| {
                        match which(this).key(ev, cx) {
                            Key::Enter => {
                                save(this, cx);
                                cx.stop_propagation();
                            }
                            Key::Changed => cx.stop_propagation(),
                            Key::Ignored => {}
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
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
        let cli_bool = |this: &Launcher, k: &str| this.cli_settings.settings.as_ref().and_then(|s| s[k].as_bool()).unwrap_or(true);
        match row {
            Row::Language => {
                let cur = self.settings.language;
                let label = |l: Language| -> SharedString {
                    match l {
                        Language::System => t("As the system"),
                        Language::En => "English".into(),
                        Language::Ru => "Русский".into(),
                    }
                };
                let choices = [Language::System, Language::En, Language::Ru]
                    .into_iter()
                    .map(|l| {
                        let act: Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)> = Box::new(move |this, _| {
                            this.settings.language = l;
                            i18n::set_language(l);
                            this.save_settings();
                        });
                        (label(l), l == cur, act)
                    })
                    .collect();
                line(self.setting_choice(row, label(cur), choices, cx))
            }
            Row::WhilePlaying => {
                let cur = self.settings.while_playing;
                let label = |w: WhilePlaying| -> SharedString {
                    match w {
                        WhilePlaying::Minimize => t("Minimize the window"),
                        WhilePlaying::Hide => t("Hide the window"),
                        WhilePlaying::Stay => t("Keep it open"),
                    }
                };
                let choices = [WhilePlaying::Stay, WhilePlaying::Minimize, WhilePlaying::Hide]
                    .into_iter()
                    .map(|w| {
                        let act: Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)> = Box::new(move |this, _| {
                            this.settings.while_playing = w;
                            this.save_settings();
                        });
                        (label(w), w == cur, act)
                    })
                    .collect();
                line(self.setting_choice(row, label(cur), choices, cx))
            }
            Row::Accounts => self.accounts_rows(cx),
            Row::AutoInstall => line(
                switch("s-auto", self.settings.auto_install)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.settings.auto_install = !this.settings.auto_install;
                        this.update_failed = None;
                        this.after_check(cx);
                        this.save_settings();
                        cx.notify();
                    }))
                    .into_any_element(),
            ),
            Row::LauncherAuto => line(
                switch("s-launcher-auto", self.settings.launcher_auto)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.settings.launcher_auto = !this.settings.launcher_auto;
                        this.save_settings();
                        this.launcher_step(cx);
                        cx.notify();
                    }))
                    .into_any_element(),
            ),
            Row::Launcher => self.launcher_row(cx),
            Row::ProfilesAuto => line(
                switch("s-profiles-auto", self.settings.profiles_auto)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.settings.profiles_auto = !this.settings.profiles_auto;
                        this.save_settings();
                        cx.notify();
                    }))
                    .into_any_element(),
            ),
            Row::KeepVersions => {
                let cur = self.settings.keep_versions;
                let choices = [1usize, 2, 3, 5]
                    .into_iter()
                    .map(|n| {
                        let act: Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)> = Box::new(move |this, cx| {
                            this.settings.keep_versions = n;
                            this.save_settings();
                            this.cli_set(vec!["settings".into(), "keep-versions".into(), n.to_string()], "Saved.", cx);
                        });
                        (SharedString::from(n.to_string()), n == cur, act)
                    })
                    .collect();
                line(self.setting_choice(row, cur.to_string().into(), choices, cx))
            }
            Row::Prune => {
                let on = cli_bool(self, "prune_old_versions");
                line(
                    switch("s-prune", on)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.cli_set(vec!["settings".into(), "prune-old-versions".into(), if on { "off" } else { "on" }.into()], "Saved.", cx);
                        }))
                        .into_any_element(),
                )
            }
            Row::CheckNow => line(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(div().max_w(px(230.)).child(self.check_view()))
                    .child(
                        icon_text_button("s-check", "refresh-cw", t("Check"))
                            .when(self.checking, |d| d.opacity(0.35).cursor_default())
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.check_by_hand(cx))),
                    )
                    .into_any_element(),
            ),
            Row::GameArgs => line(self.setting_field("s-args", |l| &mut l.game_args, |this, cx| {
                let v = this.game_args.text.clone();
                this.cli_set(vec!["game-args".into(), v], "Saved. The game starts with them next time.", cx);
            }, window, cx)),
            Row::Architecture => {
                let cur = self.cli_settings.settings.as_ref().and_then(|s| s["game_architecture"].as_str()).unwrap_or("auto").to_owned();
                let label = |a: &str| -> SharedString {
                    match a {
                        "arm64" => "Apple silicon (arm64)".into(),
                        "x64" => "Intel (x64)".into(),
                        _ => t("Auto"),
                    }
                };
                let choices = ["auto", "arm64", "x64"]
                    .into_iter()
                    .map(|a| {
                        let act: Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)> = Box::new(move |this, cx| {
                            this.cli_set(vec!["settings".into(), "game-architecture".into(), a.into()], "Saved.", cx);
                        });
                        (label(a), a == cur, act)
                    })
                    .collect();
                line(self.setting_choice(row, label(&cur), choices, cx))
            }
            Row::Wrapper => line(self.setting_field("s-wrapper", |l| &mut l.wrapper, |this, cx| {
                let v = this.wrapper.text.clone();
                this.cli_set(vec!["instance".into(), "launch".into(), cli::INSTANCE.into(), "--wrapper".into(), v], "Saved.", cx);
            }, window, cx)),
            Row::Env => line(self.setting_field("s-env", |l| &mut l.env_vars, |this, cx| {
                let v = this.env_vars.text.clone();
                this.cli_set(vec!["instance".into(), "launch".into(), cli::INSTANCE.into(), "--env".into(), v], "Saved.", cx);
            }, window, cx)),
            Row::PreLaunch => line(self.setting_field("s-pre", |l| &mut l.pre_launch, |this, cx| {
                let v = this.pre_launch.text.clone();
                this.cli_set(vec!["instance".into(), "launch".into(), cli::INSTANCE.into(), "--pre-launch".into(), v], "Saved.", cx);
            }, window, cx)),
            Row::PostExit => line(self.setting_field("s-post", |l| &mut l.post_exit, |this, cx| {
                let v = this.post_exit.text.clone();
                this.cli_set(vec!["instance".into(), "launch".into(), cli::INSTANCE.into(), "--post-exit".into(), v], "Saved.", cx);
            }, window, cx)),
            Row::Shortcut => line(
                icon_text_button("s-shortcut", "monitor", t("Make it"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.cli_set(vec!["instance".into(), "shortcut".into(), cli::INSTANCE.into()], "The shortcut is on the desktop.", cx);
                    }))
                    .into_any_element(),
            ),
            Row::Proxy => line(self.setting_field("s-proxy", |l| &mut l.proxy, |this, cx| {
                let v = this.proxy.text.trim().to_owned();
                let v = if v.is_empty() { "default".to_owned() } else { v };
                this.cli_set(vec!["settings".into(), "proxy".into(), v], "Saved.", cx);
            }, window, cx)),
            Row::Disk => self.disk_rows(cx),
            Row::CacheLimit => {
                let cur = self.cli_settings.settings.as_ref().and_then(|s| s["cache_limit_gib"].as_u64()).unwrap_or(25);
                let label = |n: u64| -> SharedString {
                    if n == 0 {
                        t("No limit")
                    } else {
                        trf("{n} GB", &[("n", &n.to_string())]).into()
                    }
                };
                let choices = [10u64, 25, 50, 100, 0]
                    .into_iter()
                    .map(|n| {
                        let act: Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)> = Box::new(move |this, cx| {
                            this.cli_set(vec!["settings".into(), "cache-limit-gib".into(), n.to_string()], "Saved.", cx);
                        });
                        (label(n), n == cur, act)
                    })
                    .collect();
                line(self.setting_choice(row, label(cur), choices, cx))
            }
            Row::Folder => {
                let root = self.home.root.clone();
                let open = root.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .py(px(10.))
                    .child(div().flex_1().min_w(px(0.)).child(two_lines(t(title), Some(root.display().to_string().into()))))
                    .child(icon_text_button("s-folder", "folder-open", t("Open")).on_click(move |_: &ClickEvent, _, cx| cx.open_with_system(&open)))
                    .child(icon_text_button("s-move", "folder-input", t("Move…")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.move_data(cx))))
                    .into_any_element()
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
            Row::Collection => self.collection_rows(cx),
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
                    .child(link("s-token-new", t("Make one on GitLab")).on_click(|_: &ClickEvent, _, cx| cx.open_url(TOKEN_LINK)))
                    .into_any_element()
            }
            Row::About => self.about_rows(cx),
            Row::GameWindow => {
                let cur = self.settings.game_window;
                let label = |w: GameWindow| -> SharedString {
                    match w {
                        GameWindow::Window => t("In a window"),
                        GameWindow::Maximized => t("A window as big as the screen"),
                        GameWindow::Fullscreen => t("Full screen"),
                    }
                };
                let choices = [GameWindow::Window, GameWindow::Maximized, GameWindow::Fullscreen]
                    .into_iter()
                    .map(|w| {
                        let act: Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)> = Box::new(move |this, _| {
                            this.settings.game_window = w;
                            this.save_settings();
                        });
                        (label(w), w == cur, act)
                    })
                    .collect();
                line(self.setting_choice(row, label(cur), choices, cx))
            }
            Row::GameSize => self.game_size_row(row, window, cx),
            Row::HoleLayout => {
                let cur = self.settings.hole_place;
                let label = |l: HoleLayout| -> SharedString {
                    match l {
                        HoleLayout::Banner => t("A strip on top"),
                        HoleLayout::Tall => t("Half the page"),
                        HoleLayout::None => t("No picture"),
                    }
                };
                let choices = [HoleLayout::Tall, HoleLayout::Banner, HoleLayout::None]
                    .into_iter()
                    .map(|l| {
                        let act: Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)> = Box::new(move |this, _| {
                            this.settings.hole_place = l;
                            this.save_settings();
                        });
                        (label(l), l == cur, act)
                    })
                    .collect();
                line(self.setting_choice(row, label(cur), choices, cx))
            }
            Row::HoleArt => {
                let cur = self.settings.hole_picture.clone();
                let arts = super::play::HOLE_ARTS;
                let now = arts.iter().find(|a| a.0 == cur).unwrap_or(&arts[0]).1;
                let choices = arts
                    .iter()
                    .map(|&(id, name, _)| {
                        let act: Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)> = Box::new(move |this, _| {
                            this.settings.hole_picture = id.into();
                            this.save_settings();
                        });
                        (t(name), id == cur, act)
                    })
                    .collect();
                line(self.setting_choice(row, t(now), choices, cx))
            }
            Row::WholePage => {
                let now = self.whole_page_now(window);
                let off = self.settings.hole_place == HoleLayout::None;
                let note: SharedString = if off {
                    t("Off while the picture is set to none")
                } else if now {
                    t("On now: this window is big enough")
                } else {
                    t(note)
                };
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(18.))
                    .py(px(10.))
                    .child(div().flex_1().min_w(px(0.)).child(two_lines(t(title), Some(note))))
                    .child(
                        switch("s-whole", self.settings.whole_page)
                            .when(off, |d| d.opacity(0.4))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.settings.whole_page = !this.settings.whole_page;
                                this.save_settings();
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            }
            Row::TitleSize => {
                let cur = self.settings.title_size;
                let label = |s: TitleSize| -> SharedString {
                    match s {
                        TitleSize::Standard => t("Standard"),
                        TitleSize::Larger => t("Larger"),
                        TitleSize::Huge => t("Huge"),
                        TitleSize::Absurd => t("Absurdly big"),
                    }
                };
                let choices = TitleSize::ALL
                    .into_iter()
                    .map(|s| {
                        let act: Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)> = Box::new(move |this, _| {
                            this.settings.title_size = s;
                            this.save_settings();
                        });
                        (label(s), s == cur, act)
                    })
                    .collect();
                line(self.setting_choice(row, label(cur), choices, cx))
            }
            Row::Palette => {
                let cur = palette().id;
                let choices = PALETTES
                    .iter()
                    .map(|p| {
                        let id = p.id;
                        let act: Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)> = Box::new(move |this, _| {
                            this.settings.colours = id.into();
                            set_palette(id);
                            this.save_settings();
                        });
                        (t(p.name), p.id == cur, act)
                    })
                    .collect();
                line(self.setting_choice(row, t(palette().name), choices, cx))
            }
        }
    }

    /// The game window's size: the wide default, the usual sizes, or the player's own.
    fn game_size_row(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        const SIZES: [[u32; 2]; 6] = [[1280, 720], [1600, 900], [1920, 1080], [2560, 1080], [2560, 1440], [3440, 1440]];
        let (title, note) = row.words();
        let cur = self.settings.game_size;
        let screen = cx.primary_display().map(|d| d.visible_bounds().size);
        let (sw, sh) = screen.map_or((1440., 900.), |s| (f32::from(s.width), f32::from(s.height)));
        let (aw, ah) = super::play::auto_game_size(sw, sh);
        let auto = trf("Wide, {w} × {h}", &[("w", &aw.to_string()), ("h", &ah.to_string())]);
        let custom = cur.is_some_and(|c| !SIZES.contains(&c)) || self.game_size_custom;
        let value: SharedString = match cur {
            None if !custom => auto.clone().into(),
            Some(c) if !custom => format!("{} × {}", c[0], c[1]).into(),
            _ => t("My own"),
        };
        let mut choices: Vec<(SharedString, bool, Box<dyn Fn(&mut Launcher, &mut Context<Launcher>)>)> = Vec::new();
        choices.push((auto.into(), cur.is_none() && !custom, Box::new(|this, _| {
            this.settings.game_size = None;
            this.game_size_custom = false;
            this.save_settings();
        })));
        for c in SIZES {
            choices.push((format!("{} × {}", c[0], c[1]).into(), cur == Some(c) && !custom, Box::new(move |this, _| {
                this.settings.game_size = Some(c);
                this.game_size_custom = false;
                this.save_settings();
            })));
        }
        choices.push((t("My own…"), custom, Box::new(|this, _| {
            this.game_size_custom = true;
            let [w, h] = this.settings.game_size.unwrap_or([1720, 720]);
            this.game_w.text = w.to_string();
            this.game_h.text = h.to_string();
        })));
        let choice = self.setting_choice(row, value, choices, cx);
        let save = |this: &mut Launcher, cx: &mut Context<Launcher>| {
            let w = this.game_w.text.trim().parse::<u32>().ok().filter(|w| (640..=8192).contains(w));
            let h = this.game_h.text.trim().parse::<u32>().ok().filter(|h| (360..=8192).contains(h));
            match (w, h) {
                (Some(w), Some(h)) => {
                    this.settings.game_size = Some([w, h]);
                    this.save_settings();
                    this.toast(tr("Saved. The game opens this big next time.").into_owned());
                }
                _ => this.toast(tr("A width of 640 to 8192 and a height of 360 to 8192, please.").into_owned()),
            }
            cx.notify();
        };
        let fields = custom.then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().w(px(96.)).child(self.small_field("s-game-w", |l| &mut l.game_w, save, window, cx)))
                .child(text(13., DIM).child("×"))
                .child(div().w(px(96.)).child(self.small_field("s-game-h", |l| &mut l.game_h, save, window, cx)))
                .child(text(11.5, FAINT).child(t("Enter saves")))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .py(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(18.))
                    .child(div().flex_1().min_w(px(0.)).child(two_lines(t(title), Some(t(note)))))
                    .child(choice),
            )
            .children(fields)
            .into_any_element()
    }

    /// A short field (a number); Enter runs `save`.
    fn small_field(
        &mut self,
        id: &'static str,
        which: fn(&mut Launcher) -> &mut super::field::Field,
        save: fn(&mut Launcher, &mut Context<Launcher>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        which(self)
            .view(id, window, None)
            .bg(rgb(BG()))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                window.focus(&which(this).focus, cx);
                cx.notify();
            }))
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, _, cx| {
                match which(this).key(ev, cx) {
                    Key::Enter => {
                        save(this, cx);
                        cx.stop_propagation();
                    }
                    Key::Changed => cx.stop_propagation(),
                    Key::Ignored => {}
                }
                cx.notify();
            }))
            .into_any_element()
    }

    /// Measures what Mors keeps, in the background, unless the numbers are fresh.
    fn read_disk(&mut self, cx: &mut Context<Self>) {
        if self.disk_reading || self.disk.as_ref().is_some_and(|(at, _)| at.elapsed().as_secs() < 5) {
            return;
        }
        self.disk_reading = true;
        let home = self.home.clone();
        cx.spawn(async move |this, cx| {
            let report = cx.background_executor().spawn(async move { disk::report(&home) }).await;
            let _ = this.update(cx, |this, cx| {
                this.disk = Some((std::time::Instant::now(), report));
                this.disk_reading = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn disk_rows(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        self.read_disk(cx);
        let report = self.disk.as_ref().map(|(_, r)| *r);
        let size = |n: Option<u64>| n.map_or_else(|| tr("Reading…").into_owned(), bytes);
        let clearable = report.map(|r| r.kinds.iter().sum::<u64>());
        let row = |name: &'static str, note: &'static str, size: String, end: gpui::AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(10.))
                .bg(rgb(BG()))
                .child(div().flex_1().min_w(px(0.)).child(two_lines(t(name), Some(t(note)))))
                .child(text(12.5, DIM).child(size))
                .child(end)
        };
        let mut col = div().py(px(10.)).flex().flex_col().gap(px(8.)).child(two_lines(
            t("Disk space"),
            clearable.map(|n| trf("{size} can be cleared", &[("size", &bytes(n))]).into()),
        ));
        col = col.child(row(
            "Installed versions",
            "Each is removed on the Versions page",
            size(report.map(|r| r.versions)),
            link("disk-versions", t("Manage"))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.settings_open = false;
                    this.set_page(Page::Versions);
                    cx.notify();
                }))
                .into_any_element(),
        ));
        for (i, kind) in disk::KINDS.into_iter().enumerate() {
            let (name, note) = match kind {
                disk::Kind::GameCache => ("Game cache", "Made again when the game next starts"),
                disk::Kind::BuildFiles => ("Build files", "Only building mods needs them"),
                disk::Kind::Leftovers => ("Leftovers", "Old builds, downloads and half-deleted folders"),
            };
            let n = report.map(|r| r.kinds[i]);
            let end = if self.disk_job == Some(kind) {
                text(12.5, DIM).child(t("Clearing…")).into_any_element()
            } else {
                // Empty folders count as nothing: nothing to press for.
                link(format!("clear-{i}"), t("Clear"))
                    .when(n.is_none_or(|n| n == 0), |d| d.opacity(0.3))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if n.is_none_or(|n| n == 0) {
                            return;
                        }
                        if this.playing {
                            this.disk_error = Some(tr("Close the game first.").into_owned());
                        } else if this.busy || this.updating.is_some() || this.launcher_downloading() || !this.mods.jobs.is_empty() {
                            this.disk_error = Some(tr("Wait: the launcher is busy with another step.").into_owned());
                        } else {
                            this.disk_job = Some(kind);
                            this.start(cx, move |h, tx| flow::clear_disk(h, tx, kind));
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            };
            col = col.child(row(name, note, size(n), end));
        }
        col.children(self.disk_error.clone().map(|e| text(12.5, BAD).line_height(px(18.)).child(e))).into_any_element()
    }

    fn collection_rows(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let choices = self.cli_settings.data.as_ref().map(|d| d["choices"].clone()).unwrap_or(Value::Null);
        let mut col = div().py(px(10.)).flex().flex_col().gap(px(6.)).child(two_lines(
            t("Horizon's data collection"),
            Some(t("Off until you allow a kind; nothing leaves without it")),
        ));
        for (kind, words, note) in [
            ("performance", "Performance", "Frame times and load times, no names"),
            ("crashes", "Crash reports", "What the game printed when it crashed, paths taken out"),
            ("bugs", "Bug reports", "Only the ones you write and send"),
            ("benchmarks", "Benchmarks", "Results of benchmark runs you start"),
        ] {
            let on = choices[kind].as_bool().unwrap_or(false);
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(18.))
                    .py(px(6.))
                    .child(div().flex_1().child(two_lines(t(words), Some(t(note)))))
                    .child(switch(format!("dc-{kind}"), on).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.cli_set(vec!["data".into(), if on { "deny" } else { "allow" }.into(), kind.into()], "Saved.", cx);
                    }))),
            );
        }
        col.into_any_element()
    }

    fn about_rows(&mut self, _cx: &mut Context<Self>) -> gpui::AnyElement {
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
        ];
        let credits = [
            "The black hole: NASA's Goddard Space Flight Center / J. Schnittman and B. Powell (SVS 14576)",
            "Fonts: Onest and Unbounded, SIL Open Font License",
            "Icons: Lucide, ISC License",
            "The Wardrobe's 3D player: Horizon's cosmetics code, LGPL 3.0 or later",
            "Mors is free software under the GPL 3.0 or later",
        ];
        let logs = self.home.root.join("horizon").join("launcher").join("run-records");
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .py(px(10.))
            .children(lines.into_iter().filter(|l| !l.is_empty()).map(|l| text(13., INK).child(l)))
            .child(div().h(px(8.)))
            .children(credits.into_iter().map(|c| text(12.5, DIM).child(t(c))))
            .child(
                div()
                    .pt(px(10.))
                    .flex()
                    .gap(px(6.))
                    .child(icon_text_button("about-star", "star", t("Star on GitHub")).on_click(|_: &ClickEvent, _, cx| cx.open_url(REPO_LINK)))
                    .child(icon_text_button("about-logs", "scroll-text", t("Launcher logs")).on_click(move |_: &ClickEvent, _, cx| cx.open_with_system(&logs))),
            )
            .into_any_element()
    }

    fn accounts_rows(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let rows = self.accounts.clone().into_iter().map(|a| {
            let (u1, u2, u3) = (a.uuid.clone(), a.uuid.clone(), a.uuid.clone());
            let acc_name = a.name.clone();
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
                .child(self.head(&a.uuid, 34.))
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
                .child(
                    icon_text_button(format!("s-out-{u3}"), "log-out", t("Remove")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.ask_sign_out(u3.clone(), &acc_name);
                        cx.notify();
                    })),
                )
        }).collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .children(rows)
            .child(
                div().pt(px(8.)).flex().child(icon_text_button("s-add", "plus", t("Add an account")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.settings_open = false;
                    this.sign_in(cx);
                }))),
            )
            .into_any_element()
    }

    /// Moves the data folder somewhere else (a folder the player picks), then restarts.
    fn move_data(&mut self, cx: &mut Context<Self>) {
        if self.playing || self.busy || self.updating.is_some() || self.launcher_downloading() {
            self.toast(tr("Wait until the game and the launcher's work are done.").into_owned());
            return;
        }
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some(t("Move here")) });
        let home = self.home.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(parent) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                this.busy = true;
                this.status = "Moving the data folder…".into();
                cx.notify();
            });
            let r = cx.background_executor().spawn(async move { mors_launcher::home::relocate(&home, &parent, &mut |_| {}) }).await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                this.status.clear();
                match r {
                    Ok(_) => match mors_launcher::selfupdate::relaunch() {
                        Ok(()) => cx.quit(),
                        Err(e) => this.toast(e),
                    },
                    Err(e) => this.toast(e),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn bytes(n: u64) -> String {
    let ru = i18n::is_ru();
    if n >= 1 << 30 {
        format!("{:.1} {}", n as f64 / (1u64 << 30) as f64, if ru { "ГБ" } else { "GB" })
    } else if n >= 1 << 20 {
        format!("{:.0} {}", n as f64 / (1u64 << 20) as f64, if ru { "МБ" } else { "MB" })
    } else {
        format!("{} {}", stats::thousands(n / 1024), if ru { "КБ" } else { "KB" })
    }
}
