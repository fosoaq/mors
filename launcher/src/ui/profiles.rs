//! The Profiles page: the list at the left, the chosen profile at the right (its keys, what is
//! always on, the server it turns on at, its own HUD layout). The files are the shared ones
//! (`mors_core::share`), so choosing a profile here changes the open game too. The profiles from Mors
//! come from GitHub (signed); a profile the player changed is never overwritten.

use super::{
    Ask, Launcher, Page,
    field::Field,
    pages::{self, section},
    t,
    theme::*,
};
use gpui::{
    App, ClickEvent, Context, ExternalPaths, FontWeight, MouseButton, PathPromptOptions, SharedString, Window, div,
    prelude::*, px, rgb,
};
use mors_core::share::Profile;
use mors_launcher::{
    i18n::{tr, trf},
    net,
    profiles::{self, key_words},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct ProfilesState {
    pub list: Vec<Profile>,
    pub sel: Option<String>,
    pub synced: Option<Instant>,
    pub syncing: bool,
    pub error: Option<String>,
    /// The "···" menu of the chosen profile.
    pub menu: bool,
    /// The profile whose earlier versions are listed in a sheet.
    pub versions: Option<String>,
    pub renaming: bool,
    pub rename: Field,
    pub server: Field,
    server_for: Option<String>,
}

impl ProfilesState {
    pub fn new(cx: &mut App) -> Self {
        ProfilesState {
            list: Vec::new(),
            sel: None,
            synced: None,
            syncing: false,
            error: None,
            menu: false,
            versions: None,
            renaming: false,
            rename: Field::new(cx, "Name", false),
            server: Field::new(cx, "Server address", false),
            server_for: None,
        }
    }
}

/// What a profile holds: the modules on from the start and those on keys (name, key, hold).
struct Summary {
    always: Vec<String>,
    keys: Vec<(String, String, bool)>,
}

fn summary(p: &Profile) -> Summary {
    let mods = profiles::modules();
    let states = profiles::states(&p.text);
    let shown = |i: usize| !mods[i].hidden && mods[i].id != "click_gui";
    let mut keys: Vec<(String, String, bool)> = states
        .iter()
        .enumerate()
        .filter(|(i, s)| !s.on && shown(*i))
        .filter_map(|(i, s)| s.bind.as_ref().map(|(k, hold)| (mods[i].name.clone(), key_words(k), *hold)))
        .collect();
    keys.sort();
    let mut always: Vec<String> =
        states.iter().enumerate().filter(|(i, s)| s.on && shown(*i)).map(|(i, _)| mods[i].name.clone()).collect();
    always.sort();
    Summary { always, keys }
}

fn origin(p: &Profile) -> SharedString {
    t(if p.from_mors && p.changed {
        "From Mors, changed by you"
    } else if p.from_mors {
        "From Mors"
    } else {
        "Yours|profile"
    })
}

fn desktop(fallback: &std::path::Path) -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(|h| PathBuf::from(h).join("Desktop"))
        .filter(|d| d.is_dir())
        .unwrap_or_else(|| fallback.to_owned())
}

impl Launcher {
    pub fn profiles_reload(&mut self) {
        match net::shared().profiles() {
            Ok(list) => {
                self.profiles.list = list;
                self.profiles.error = None;
            }
            Err(e) => self.profiles.error = Some(e),
        }
    }

    /// Profiles from Mors, fresh from GitHub (on start, every check, and on request).
    pub fn profiles_sync(&mut self, cx: &mut Context<Self>) {
        if self.profiles.syncing || !self.settings.profiles_auto && self.profiles.synced.is_some() {
            return;
        }
        self.profiles.syncing = true;
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async { profiles::sync(net::shared()) }).await;
            let _ = this.update(cx, |this, cx| {
                this.profiles.syncing = false;
                match r {
                    Ok(n) => {
                        this.profiles.synced = Some(Instant::now());
                        this.profiles.error = None;
                        if n > 0 {
                            this.toast(trf("Profiles from Mors updated: {n}", &[("n", &n.to_string())]));
                        }
                    }
                    Err(e) => this.profiles.error = Some(e),
                }
                this.reload_shared(cx);
            });
        })
        .detach();
    }

    /// The chosen profile: the one clicked, else the one in use.
    fn prof_selected(&self) -> Option<Profile> {
        let all = &self.profiles.list;
        self.profiles
            .sel
            .as_ref()
            .and_then(|n| all.iter().find(|p| p.name == *n))
            .or_else(|| all.iter().find(|p| p.current))
            .or(all.first())
            .cloned()
    }

    fn prof_use(&mut self, name: &str, cx: &mut Context<Self>) {
        match net::shared().use_profile(name) {
            Ok(()) => self.toast(trf("{name} is on, in the open game too", &[("name", name)])),
            Err(e) => self.toast(tr(&e).into_owned()),
        }
        self.reload_shared(cx);
    }

    fn prof_error(&mut self, e: String) {
        self.toast(tr(&e).into_owned());
    }

    /// A copy of the profile in use, ready to be named.
    fn prof_new(&mut self, cx: &mut Context<Self>) {
        let from = self.profiles.list.iter().find(|p| p.current).or(self.profiles.list.first()).map(|p| p.name.clone());
        let Some(from) = from else { return };
        match net::shared().copy_profile(&from, &tr("New profile")) {
            Ok(name) => {
                self.profiles.sel = Some(name.clone());
                self.profiles.rename.text = name;
                self.profiles.renaming = true;
                self.reload_shared(cx);
            }
            Err(e) => self.prof_error(e),
        }
    }

    pub fn profiles_import_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let mut last = None;
        for file in paths {
            match net::shared().import_profile(file) {
                Ok(name) => {
                    self.toast(trf("Imported {name}", &[("name", &name)]));
                    last = Some(name);
                }
                Err(e) => self.prof_error(e),
            }
        }
        if let Some(name) = last {
            self.profiles.sel = Some(name);
            self.set_page(Page::Profiles);
        }
        self.reload_shared(cx);
    }

    fn profiles_import(&mut self, cx: &mut Context<Self>) {
        let rx =
            cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: None });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    this.profiles_import_paths(&paths, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn prof_export(&mut self, name: String, cx: &mut Context<Self>) {
        let text = match net::shared().export_profile(&name) {
            Ok(t) => t,
            Err(e) => return self.prof_error(e),
        };
        let rx = cx.prompt_for_new_path(&desktop(&self.home.root), Some(&format!("{name}.mors")));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let r = cx
                    .background_executor()
                    .spawn(async move { std::fs::write(&path, text).map(|_| path).map_err(|e| e.to_string()) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    match r {
                        Ok(path) => this.toast(trf(
                            "{file} saved. Passwords, keys and friends stay out of it",
                            &[("file", &path.file_name().unwrap_or_default().to_string_lossy())],
                        )),
                        Err(e) => this.toast(e),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn prof_rename(&mut self, from: &str, cx: &mut Context<Self>) {
        let to = self.profiles.rename.text.trim().to_owned();
        self.profiles.renaming = false;
        if to.is_empty() || to == from {
            return;
        }
        match net::shared().rename_profile(from, &to) {
            Ok(()) => self.profiles.sel = Some(to),
            Err(e) => self.prof_error(e),
        }
        self.reload_shared(cx);
    }

    fn prof_servers(&mut self, name: &str, cx: &mut Context<Self>) {
        let list: Vec<String> = self
            .profiles
            .server
            .text
            .split([',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if let Err(e) = net::shared().set_profile_servers(name, &list) {
            self.prof_error(e);
        }
        self.reload_shared(cx);
    }

    pub fn profiles_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.profiles.list.is_empty() && self.profiles.error.is_none() {
            self.profiles_reload();
        }
        let chosen = self.prof_selected();
        if let Some(p) = &chosen {
            // The server field shows the chosen profile's; it is written back as it is typed.
            if self.profiles.server_for.as_deref() != Some(p.name.as_str()) {
                self.profiles.server_for = Some(p.name.clone());
                self.profiles.server.text = p.servers.join(", ");
                self.profiles.renaming = false;
            }
        }
        let top =
            pages::top("Profiles")
                .child(div().flex_1())
                .child(icon_text_button("prof-folder", "folder-open", t("Open folder")).on_click(
                    cx.listener(|_, _: &ClickEvent, _, cx| cx.open_with_system(&net::shared().profiles_dir())),
                ))
                .child(
                    icon_text_button("prof-import", "download", t("Import"))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.profiles_import(cx))),
                )
                .child(pages::main_button("prof-new", t("New|profile")).child(icon("plus", 15., ON_ACCENT)).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.prof_new(cx);
                        cx.notify();
                    }),
                ));
        let items = self
            .profiles
            .list
            .clone()
            .into_iter()
            .map(|p| self.prof_row(&p, chosen.as_ref().is_some_and(|c| c.name == p.name), cx).into_any_element());
        let list =
            pages::list("prof-list").w(px(330.)).flex_none().children(items).when(self.profiles.list.is_empty(), |d| {
                let why = self
                    .profiles
                    .error
                    .clone()
                    .map(|e| tr(&e).into_owned())
                    .unwrap_or_else(|| tr("None yet.").into_owned());
                d.child(div().p(px(16.)).child(text(13., DIM).child(why)))
            });
        let side = match chosen {
            Some(p) => self.prof_side(p, window, cx).into_any_element(),
            None => div().flex_1().into_any_element(),
        };
        pages::win(top, list, side).on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
            this.profiles_import_paths(paths.paths(), cx);
            cx.notify();
        }))
    }

    fn prof_row(&mut self, p: &Profile, selected: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let group = SharedString::from(format!("pf-{}", p.name));
        let (n1, n2) = (p.name.clone(), p.name.clone());
        let tail = if p.current {
            pages::current().into_any_element()
        } else {
            pages::use_button(format!("pfu-{}", p.name))
                .when(!selected, |d| d.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.profiles.sel = Some(n2.clone());
                    this.prof_use(&n2, cx);
                }))
                .into_any_element()
        };
        pages::item(format!("pfrow-{}", p.name), selected, group)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .child(
                        text(15.5, INK)
                            .font_weight(FontWeight::MEDIUM)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(p.name.clone()),
                    )
                    .child(text(13.5, DIM).child(origin(p))),
            )
            .child(tail)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.profiles.sel = Some(n1.clone());
                this.profiles.menu = false;
                cx.notify();
            }))
    }

    fn prof_side(&mut self, p: Profile, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = summary(&p);
        let about = profiles::about(&p.text);
        let (n_use, n_export, n_rename, n_server) = (p.name.clone(), p.name.clone(), p.name.clone(), p.name.clone());
        let title = if self.profiles.renaming {
            let from = n_rename.clone();
            let f = self
                .input("prof-rename", |l| &mut l.profiles.rename, None, |_, _| {}, |_, _| {}, window, cx)
                .bg(rgb(BG()));
            div()
                .flex_1()
                .child(f.on_key_down(cx.listener(move |this, ev: &gpui::KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "enter" {
                        this.prof_rename(&from, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                })))
                .into_any_element()
        } else {
            text(24., INK)
                .font_weight(FontWeight::SEMIBOLD)
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .child(p.name.clone())
                .into_any_element()
        };
        let more = div()
            .relative()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(tip(icon_button("prof-more", "more", 34.).bg(rgb(S2())), t("More")).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.profiles.menu = !this.profiles.menu;
                    cx.notify();
                },
            )))
            .when(self.profiles.menu, |d| {
                d.child(
                    gpui::deferred(div().absolute().top(px(38.)).right_0().child(self.prof_menu(&p, cx)))
                        .with_priority(1),
                )
            });
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(title)
            .child(if p.current {
                pages::current().mr(px(6.)).into_any_element()
            } else {
                pages::main_button("prof-use", t("Use"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.prof_use(&n_use, cx)))
                    .into_any_element()
            })
            .child(
                icon_text_button("prof-export", "upload", t("Export"))
                    .bg(rgb(S2()))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.prof_export(n_export.clone(), cx))),
            )
            .child(more);
        let keys =
            div().flex().flex_wrap().gap_x(px(22.)).gap_y(px(10.)).children(s.keys.iter().map(|(name, key, hold)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(keycap(t(key)))
                    .child(text(14., INK).child(name.clone()))
                    .when(*hold, |d| d.child(text(12., FAINT).child(t("hold"))))
            }));
        let chips =
            div().flex().flex_wrap().gap(px(7.)).children(s.always.iter().map(|n| {
                div().px(px(10.)).py(px(4.)).rounded(px(7.)).bg(rgb(S2())).text_size(px(14.)).child(n.clone())
            }));
        let server = self
            .input("prof-server", |l| &mut l.profiles.server, None, |_, _| {}, |_, _| {}, window, cx)
            .bg(rgb(BG()))
            .on_key_down(cx.listener(move |this, ev: &gpui::KeyDownEvent, _, cx| {
                // After the field's own handler: the text is what was typed by now.
                let _ = ev;
                let name = n_server.clone();
                cx.defer(move |_| {});
                this.prof_servers(&name, cx);
            }));
        let own_hud = p.own_hud;
        let n_hud = p.name.clone();
        let option = |title: &'static str, sub: &'static str, control: gpui::AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .py(px(10.))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(text(14., INK).child(t(title)))
                        .child(text(13., DIM).child(t(sub))),
                )
                .child(control)
        };
        let panel = div()
            .id("prof-side")
            .flex_1()
            .min_w(px(0.))
            .overflow_y_scroll()
            .rounded(px(16.))
            .bg(rgb(S1()))
            .p(px(24.))
            .flex()
            .flex_col()
            .child(head)
            .when(!about.is_empty(), |d| d.child(div().pt(px(6.)).child(text(14., DIM).child(about))))
            .child(section("On keys"))
            .child(if s.keys.is_empty() {
                text(14., FAINT).child(t("Nothing.")).into_any_element()
            } else {
                keys.into_any_element()
            })
            .child(section("Always on"))
            .child(if s.always.is_empty() {
                text(14., FAINT).child(t("Nothing.")).into_any_element()
            } else {
                chips.into_any_element()
            })
            .child(div().h(px(16.)))
            .child(option(
                "Turns on by itself on a server",
                "Back to the previous one when you leave",
                div().w(px(230.)).child(server).into_any_element(),
            ))
            .child(option(
                "Own HUD layout",
                "Off: the HUD is the same in every profile",
                switch("prof-hud", own_hud)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Err(e) = net::shared().set_profile_hud(&n_hud, !own_hud) {
                            this.prof_error(e);
                        }
                        this.reload_shared(cx);
                    }))
                    .into_any_element(),
            ));
        panel
    }

    fn prof_menu(&mut self, p: &Profile, cx: &mut Context<Self>) -> impl IntoElement {
        let (n_rename, n_copy, n_versions, n_last) = (p.name.clone(), p.name.clone(), p.name.clone(), p.name.clone());
        let from_mors = p.from_mors;
        menu(250.)
            .child(menu_item("pm-rename").child(icon("pencil", 15., DIM)).child(t("Rename")).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.profiles.menu = false;
                    this.profiles.rename.text = n_rename.clone();
                    this.profiles.renaming = true;
                    cx.notify();
                },
            )))
            .child(menu_item("pm-copy").child(icon("copy", 15., DIM)).child(t("Make a copy")).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.profiles.menu = false;
                    match net::shared().copy_profile(&n_copy, &format!("{n_copy} copy")) {
                        Ok(name) => this.profiles.sel = Some(name),
                        Err(e) => this.prof_error(e),
                    }
                    this.reload_shared(cx);
                },
            )))
            .child(menu_item("pm-versions").child(icon("history", 15., DIM)).child(t("Earlier versions")).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.profiles.menu = false;
                    this.profiles.versions = Some(n_versions.clone());
                    cx.notify();
                }),
            ))
            .child(if from_mors {
                menu_item("pm-back")
                    .child(icon("undo-2", 15., DIM))
                    .child(t("Back to Mors' version"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.profiles.menu = false;
                        let name = n_last.clone();
                        this.ask = Some(Ask::new(
                            "Take Mors' version of “{name}” back?",
                            &name.clone(),
                            "Your changes become an earlier version, so you can bring them back.",
                            "Take it back",
                            move |this, cx| {
                                match net::shared().back_to_mors(&name) {
                                    Ok(()) => this.toast(tr("Back to Mors' version").into_owned()),
                                    Err(e) => this.prof_error(e),
                                }
                                this.reload_shared(cx);
                            },
                        ));
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                menu_item("pm-delete")
                    .text_color(rgb(BAD))
                    .child(icon("trash-2", 15., BAD))
                    .child(t("Delete"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.profiles.menu = false;
                        let name = n_last.clone();
                        this.ask = Some(Ask::new(
                            "Delete the profile “{name}”?",
                            &name.clone(),
                            "Its modules, keys and settings go with it. Export it first if you may want it back.",
                            "Delete",
                            move |this, cx| {
                                if let Err(e) = net::shared().delete_profile(&name) {
                                    this.prof_error(e);
                                }
                                this.profiles.sel = None;
                                this.reload_shared(cx);
                            },
                        ));
                        cx.notify();
                    }))
                    .into_any_element()
            })
    }

    /// A profile's earlier versions over the window: each can be brought back.
    pub fn profile_versions_sheet(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.profiles.versions.clone().unwrap_or_default();
        let versions = net::shared().profile_versions(&name);
        let rows = versions.iter().map(|&at| {
            let when = SystemTime::UNIX_EPOCH + Duration::from_secs(at);
            let (n,) = (name.clone(),);
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .py(px(8.))
                .child(text(14., INK).flex_1().child(super::play::ago(when)))
                .child(button(format!("pv-{at}"), t("Bring back")).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        match net::shared().restore_profile(&n, at) {
                            Ok(()) => {
                                this.toast(tr("Brought back. The present one is an earlier version now.").into_owned())
                            }
                            Err(e) => this.prof_error(e),
                        }
                        this.profiles.versions = None;
                        this.reload_shared(cx);
                    },
                )))
        });
        let _ = UNIX_EPOCH;
        let sheet = super::sheet(460.)
            .relative()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(text(20., INK).font_weight(FontWeight::SEMIBOLD).child(t("Earlier versions")))
                    .child(div().flex_1())
                    .child(tip(icon_button("pv-close", "x", 30.), t("Close · Esc")).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.profiles.versions = None;
                            cx.notify();
                        },
                    ))),
            )
            .child(div().id("pv-list").max_h(px(380.)).overflow_y_scroll().flex().flex_col().children(rows).when(
                versions.is_empty(),
                |d| {
                    d.child(
                        text(14., DIM).child(t("None yet. The profile keeps its earlier versions as you change it.")),
                    )
                },
            ));
        div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(sheet)
    }
}
