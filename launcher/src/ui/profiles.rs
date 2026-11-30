//! The Profiles page: the profiles from Mors (kept up to date from GitHub) and the player's own,
//! which one the game starts with, and what each holds.

use super::{field::Key, t, theme::*, Launcher};
use gpui::{div, prelude::*, px, rgb, ClickEvent, Context, FontWeight, KeyDownEvent, PathPromptOptions, SharedString, Window};
use mors_launcher::{
    i18n::{tr, trf},
    keychain,
    profiles::{self, Profile},
};
use std::time::Instant;

#[derive(Default)]
pub struct ProfilesState {
    pub list: Vec<Profile>,
    pub current: String,
    pub selected: Option<String>,
    pub synced: Option<Instant>,
    pub syncing: bool,
    pub error: Option<String>,
    pub confirm_delete: bool,
    /// The category shown (None: all).
    pub category: Option<&'static str>,
    /// Every module, not only the ones the profile uses.
    pub all: bool,
    /// The module whose settings are open.
    pub expanded: Option<String>,
}

impl Launcher {
    pub fn profiles_reload(&mut self) {
        if let Some(i) = &self.instance {
            let (list, current) = profiles::local(&i.home);
            self.profiles.list = list;
            self.profiles.current = current;
        }
    }

    /// Profiles from Mors, fresh from GitHub (on start, every check, and on request).
    pub fn profiles_sync(&mut self, cx: &mut Context<Self>) {
        let (Some(i), Some(token)) = (self.instance.clone(), keychain::get(&self.home)) else { return };
        if self.profiles.syncing || !self.settings.profiles_auto && self.profiles.synced.is_some() {
            return;
        }
        self.profiles.syncing = true;
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { profiles::sync(&token, &i.home) }).await;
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
                this.profiles_reload();
                cx.notify();
            });
        })
        .detach();
    }

    pub fn profiles_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.profiles.list.is_empty() {
            self.profiles_reload();
        }
        let selected = self
            .profiles
            .selected
            .clone()
            .filter(|s| self.profiles.list.iter().any(|p| &p.name == s))
            .or_else(|| self.profiles.list.iter().find(|p| p.name == self.profiles.current).map(|p| p.name.clone()))
            .or_else(|| self.profiles.list.first().map(|p| p.name.clone()));
        let mut side = div().w(px(260.)).flex_none().pl(px(32.)).pr(px(14.)).pt(px(24.)).pb(px(20.)).flex().flex_col().gap(px(2.));
        for from_mors in [true, false] {
            let group: Vec<Profile> = self.profiles.list.iter().filter(|p| p.from_mors == from_mors).cloned().collect();
            let title: SharedString = if from_mors {
                match (self.profiles.syncing, self.profiles.synced) {
                    (true, _) => t("From Mors · updating…"),
                    (_, Some(at)) => trf("From Mors · checked {when}", &[("when", &super::play::ago(std::time::SystemTime::now() - at.elapsed()))]).into(),
                    _ => t("From Mors"),
                }
            } else {
                t("Mine")
            };
            side = side.child(text(12.5, FAINT).px(px(10.)).pt(px(if from_mors { 0. } else { 14. })).pb(px(6.)).child(title));
            if group.is_empty() {
                side = side.child(text(12.5, FAINT).px(px(10.)).py(px(4.)).child(if from_mors {
                    self.profiles.error.clone().map(|e| SharedString::from(tr(&e).into_owned())).unwrap_or_else(|| t("None yet"))
                } else {
                    t("None yet")
                }));
            }
            for p in group {
                let on = selected.as_deref() == Some(p.name.as_str());
                let active = p.name == self.profiles.current;
                let name = p.name.clone();
                side = side.child(
                    div()
                        .id(gpui::ElementId::Name(format!("prof-{}", p.name).into()))
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(9.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .when(on, |d| d.bg(rgb(S2)))
                        .hover(|s| s.bg(rgb(S2)))
                        .child(text(13.5, if on { INK } else { DIM }).child(p.title()))
                        .child(div().flex_1())
                        .when(active, |d| d.child(icon("check", 13., ACCENT)).child(text(11.5, ACCENT).child(t("active"))))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.profiles.selected = Some(name.clone());
                            this.profiles.confirm_delete = false;
                            cx.notify();
                        })),
                );
            }
        }
        side = side.child(div().flex_1()).child(
            div()
                .flex()
                .gap(px(2.))
                .child(link("prof-import", t("Import")).child(icon("download", 14., DIM)).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.profiles_import(cx))))
                .child(link("prof-check", t("Check for updates")).child(icon("refresh-cw", 14., DIM)).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.profiles.synced = None;
                    this.profiles_sync(cx);
                }))),
        );
        let p = selected.and_then(|s| self.profiles.list.iter().find(|p| p.name == s).cloned());
        div().size_full().flex().child(side).child(
            div()
                .id("prof-main")
                .flex_1()
                .min_w(px(0.))
                .pl(px(24.))
                .pr(px(48.))
                .pt(px(24.))
                .overflow_y_scroll()
                .child(match p {
                    Some(p) => self.profile_view(p, _window, cx).into_any_element(),
                    None => text(13., DIM).child(t("No profiles yet: the game makes one the first time it starts.")).into_any_element(),
                }),
        )
    }

    fn profile_view(&mut self, p: Profile, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active = p.name == self.profiles.current;
        let sub = if p.from_mors && p.changed {
            t("From Mors, changed by you · updates leave it alone")
        } else if p.from_mors {
            t("From Mors · it changes only with updates")
        } else {
            t("Yours")
        };
        let home = self.instance.as_ref().map(|i| i.home.clone());
        let (h1, h2, h3) = (home.clone(), home.clone(), home);
        let (n1, n3) = (p.name.clone(), p.name.clone());
        let p2 = p.clone();
        let export = p.text.clone();
        let confirming = self.profiles.confirm_delete;
        let mut acts = div().flex().items_center().gap(px(6.));
        if !active {
            acts = acts.child(icon_text_button("prof-use", "check", t("Make active")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Some(h) = &h1 {
                    match profiles::make_current(h, &n1) {
                        Ok(()) => this.toast(tr("The game starts with this profile next time.").into_owned()),
                        Err(e) => this.toast(e),
                    }
                    this.profiles_reload();
                }
                cx.notify();
            })));
        }
        if p.from_mors {
            acts = acts.child(icon_text_button("prof-copy", "copy", t("Copy to mine")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Some(h) = &h2 {
                    match profiles::duplicate(h, &p2) {
                        Ok(n) => this.profiles.selected = Some(n),
                        Err(e) => this.toast(e),
                    }
                    this.profiles_reload();
                }
                cx.notify();
            })));
        }
        acts = acts.child(tip(icon_text_button("prof-export", "share-2", t("Export")), t("Copies the profile as text to send to a friend")).on_click(cx.listener(
            move |this, _: &ClickEvent, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(export.clone()));
                this.toast(tr("The profile is copied as text: paste it to a friend.").into_owned());
            },
        )));
        if !p.from_mors && !active {
            acts = acts.child(
                icon_text_button("prof-delete", "trash-2", if confirming { t("Delete for good") } else { t("Delete") })
                    .text_color(rgb(BAD))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if !this.profiles.confirm_delete {
                            this.profiles.confirm_delete = true;
                        } else if let Some(h) = &h3 {
                            if let Err(e) = profiles::delete(h, &n3) {
                                this.toast(e);
                            }
                            this.profiles.confirm_delete = false;
                            this.profiles.selected = None;
                            this.profiles_reload();
                        }
                        cx.notify();
                    })),
            );
        }
        let states = profiles::states(&p.text);
        let mods = profiles::modules();
        let always = states.iter().filter(|s| s.on).count();
        let keyed = states.iter().filter(|s| s.bind.is_some()).count();
        let changed: usize = states.iter().map(|s| s.changed.len()).sum();
        let about = p.about();
        let summary = div()
            .flex()
            .flex_wrap()
            .gap_x(px(36.))
            .gap_y(px(10.))
            .child(fact(t("Always on"), always.to_string()))
            .child(fact(t("On keys"), keyed.to_string()))
            .child(fact(t("Settings changed"), changed.to_string()));
        // Filters: a category, every module or only the used ones, a search.
        let cats: [(Option<&'static str>, &'static str); 8] = [
            (None, "All"),
            (Some("Combat"), "Combat"),
            (Some("Movement"), "Movement"),
            (Some("Player"), "Player"),
            (Some("Render"), "Render"),
            (Some("World"), "World"),
            (Some("Server"), "Server"),
            (Some("Client"), "Client"),
        ];
        let q = self.profile_search.text.trim().to_lowercase();
        let shown: Vec<(usize, &profiles::State)> = states
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                let m = &mods[*i];
                (self.profiles.all || s.used())
                    && self.profiles.category.is_none_or(|c| m.category == c)
                    && (q.is_empty() || m.name.to_lowercase().contains(&q) || m.help.to_lowercase().contains(&q) || m.id.contains(&q))
                    && !(m.hidden && !s.used())
            })
            .collect();
        let tabs = cats
            .iter()
            .map(|&(c, label)| {
                let n = states.iter().enumerate().filter(|(i, s)| (self.profiles.all || s.used()) && c.is_none_or(|c| mods[*i].category == c)).count();
                tab(format!("pc-{label}"), format!("{} {n}", tr(label)), self.profiles.category == c).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.profiles.category = c;
                    cx.notify();
                }))
            })
            .collect::<Vec<_>>();
        let filters = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().flex().flex_wrap().gap(px(2.)).children(tabs))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div().w(px(260.)).child(
                            self.profile_search
                                .view("prof-search", window, Some("search"))
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    window.focus(&this.profile_search.focus, cx);
                                    cx.notify();
                                }))
                                .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                                    if let Key::Changed | Key::Enter = this.profile_search.key(ev, cx) {
                                        cx.stop_propagation();
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        div()
                            .id("prof-all")
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .cursor_pointer()
                            .child(switch("prof-all-sw", self.profiles.all))
                            .child(text(12.5, DIM).child(trf("Every module ({n})", &[("n", &mods.len().to_string())])))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.profiles.all = !this.profiles.all;
                                cx.notify();
                            })),
                    ),
            );
        let mut list = div().flex().flex_col().gap(px(2.));
        if shown.is_empty() {
            list = list.child(text(13., FAINT).px(px(12.)).py(px(8.)).child(t("No module here. Turn on Every module to see the others.")));
        }
        let mut last_cat = "";
        for (i, s) in shown {
            let m = &mods[i];
            if self.profiles.category.is_none() && m.category != last_cat {
                last_cat = &m.category;
                list = list.child(text(12., FAINT).px(px(12.)).pt(px(12.)).pb(px(4.)).child(t(&m.category)));
            }
            list = list.child(self.module_row(m, s, cx));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .pb(px(28.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(text(22., INK).font_weight(FontWeight::SEMIBOLD).child(p.title()))
                            .when(active, |d| d.child(pill(t("The game starts with it")).text_color(rgb(ACCENT)))),
                    )
                    .child(text(12.5, DIM).child(sub))
                    .when(!about.is_empty(), |d| d.child(text(13., DIM).pt(px(6.)).max_w(px(640.)).child(about))),
            )
            .child(acts)
            .child(summary)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(text(12.5, DIM).child(t("Modules are switched in the game with")))
                    .child(keycap(t("Right Shift")))
                    .child(text(12.5, DIM).child(t("· the menu changes the active profile."))),
            )
            .child(filters)
            .child(list)
    }

    fn module_row(&mut self, m: &profiles::Module, s: &profiles::State, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.profiles.expanded.as_deref() == Some(m.id.as_str());
        let id = m.id.clone();
        let (word, color) = match (s.on, &s.bind) {
            (true, _) => (t("Always"), GOOD),
            (false, Some(_)) => (t("On a key"), ACCENT),
            (false, None) => (t("Off"), FAINT),
        };
        let key = s.bind.as_ref().map(|(k, hold)| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(keycap(t(&profiles::key_words(k))))
                .when(*hold, |d| d.child(text(11.5, DIM).child(t("hold"))))
        });
        let mut row = div().flex().flex_col().rounded(px(10.)).when(open, |d| d.bg(rgb(S1)));
        row = row.child(
            tip(
                div()
                    .id(gpui::ElementId::Name(format!("mod-{}", m.id).into()))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .cursor_pointer()
                    .hover(|st| st.bg(rgb(S1)))
                    .child(div().size(px(6.)).rounded_full().bg(rgb(color)).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child(m.name.clone()))
                            .child(text(12., DIM).whitespace_nowrap().overflow_hidden().text_ellipsis().child(m.help.clone())),
                    )
                    .when(!s.changed.is_empty(), |d| d.child(pill(trf("{n} changed", &[("n", &s.changed.len().to_string())]))))
                    .children(key)
                    .child(text(12., color).w(px(84.)).text_right().child(word))
                    .child(icon(if open { "chevron-down" } else { "chevron-right" }, 13., FAINT))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.profiles.expanded = if this.profiles.expanded.as_deref() == Some(id.as_str()) { None } else { Some(id.clone()) };
                        cx.notify();
                    })),
                format!("{} · {}", tr(&m.category), m.help),
            ),
        );
        if open {
            let mut more = div().pl(px(30.)).pr(px(14.)).pb(px(12.)).flex().flex_col().gap(px(6.)).child(text(12.5, DIM).child(m.help.clone()));
            let default_key = m.bind.as_ref().map(|k| profiles::key_words(k));
            more = more.child(text(12., FAINT).child(match (&default_key, &s.bind) {
                (Some(d), Some((k, _))) if profiles::key_words(k) == *d => trf("Key {key}, as by default", &[("key", d)]),
                (Some(d), Some((k, _))) => trf("Key {key} (by default {default})", &[("key", &profiles::key_words(k)), ("default", d)]),
                (Some(d), None) => trf("No key (by default {default})", &[("default", d)]),
                (None, Some((k, _))) => trf("Key {key}", &[("key", &profiles::key_words(k))]),
                (None, None) => tr("No key: on or off from the menu").into_owned(),
            }));
            if m.settings.is_empty() {
                more = more.child(text(12., FAINT).child(t("No settings.")));
            }
            for st in &m.settings {
                let value = s.changed.iter().find(|(k, _)| k == &st.id).map(|(_, v)| v.clone());
                let changed = value.is_some();
                let shown = value.unwrap_or_else(|| st.default.clone());
                let unit = if st.unit.is_empty() { String::new() } else { format!(" {}", st.unit) };
                more = more.child(
                    tip(
                        div()
                            .id(gpui::ElementId::Name(format!("set-{}-{}", m.id, st.id).into()))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .py(px(2.))
                            .child(text(12.5, if changed { INK } else { DIM }).flex_1().child(st.name.clone()))
                            .child(text(12.5, if changed { ACCENT } else { DIM }).child(format!("{shown}{unit}")))
                            .when(changed, |d| d.child(text(11.5, FAINT).child(trf("by default {v}", &[("v", &st.default)])))),
                        if st.help.is_empty() { st.name.clone() } else { st.help.clone() },
                    ),
                );
            }
            row = row.child(more);
        }
        row
    }

    fn profiles_import(&mut self, cx: &mut Context<Self>) {
        let Some(home) = self.instance.as_ref().map(|i| i.home.clone()) else { return };
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(file) = paths.first() {
                    let r = profiles::import(&home, file);
                    let _ = this.update(cx, |this, cx| {
                        match r {
                            Ok(n) => {
                                this.profiles.selected = Some(n);
                                this.toast(tr("Imported.").into_owned());
                            }
                            Err(e) => this.toast(tr(&e).into_owned()),
                        }
                        this.profiles_reload();
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }
}
