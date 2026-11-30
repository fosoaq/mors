//! The Profiles page: the profiles from Mors (kept up to date from GitHub) and the player's own,
//! which one the game starts with, and what each holds.

use super::{t, theme::*, Launcher};
use gpui::{div, prelude::*, px, rgb, ClickEvent, Context, FontWeight, PathPromptOptions, SharedString};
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

    pub fn profiles_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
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
                .child(link("prof-import", t("Import")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.profiles_import(cx))))
                .child(link("prof-check", t("Check for updates")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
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
                    Some(p) => self.profile_view(p, cx).into_any_element(),
                    None => text(13., DIM).child(t("No profiles yet: the game makes one the first time it starts.")).into_any_element(),
                }),
        )
    }

    fn profile_view(&mut self, p: Profile, cx: &mut Context<Self>) -> impl IntoElement {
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
            acts = acts.child(button("prof-use", t("Make active")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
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
            acts = acts.child(link("prof-copy", t("Copy to mine")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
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
        acts = acts.child(link("prof-export", t("Export")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(export.clone()));
            this.toast(tr("The profile is copied as text: paste it to a friend.").into_owned());
        })));
        if !p.from_mors && !active {
            acts = acts.child(
                link("prof-delete", if confirming { t("Delete for good") } else { t("Delete") })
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
        let on = p.on();
        let binds = p.binds();
        let about = p.about();
        let names = on.iter().map(|n| text(13., INK).h(px(26.)).child(n.clone())).collect::<Vec<_>>();
        let keys = binds
            .iter()
            .map(|(m, k, hold)| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .py(px(4.))
                    .child(text(13., INK).child(m.clone()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .rounded(px(6.))
                            .bg(rgb(S2))
                            .px(px(8.))
                            .py(px(3.))
                            .child(text(11., INK).font_family(MONO).child(k.clone()))
                            .when(*hold, |d| d.child(text(11., DIM).child(t("hold")))),
                    )
            })
            .collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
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
                            .when(active, |d| d.child(text(12., ACCENT).child(t("The game starts with it")))),
                    )
                    .child(text(12.5, DIM).child(sub))
                    .when(!about.is_empty(), |d| d.child(text(13., DIM).pt(px(6.)).max_w(px(620.)).child(about))),
            )
            .child(acts)
            .when(!names.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(text(12.5, FAINT).child(t("Always on")))
                        .child(div().grid().grid_cols(3).gap_x(px(24.)).children(names)),
                )
            })
            .when(!keys.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(text(12.5, FAINT).child(t("On keys")))
                        .child(div().grid().grid_cols(2).gap_x(px(32.)).max_w(px(640.)).children(keys)),
                )
            })
            .when(p.settings() > 0, |d| {
                d.child(text(12.5, DIM).child(trf("And {n} module settings changed; the game shows them.", &[("n", &p.settings().to_string())])))
            })
            .child(text(12., FAINT).child(t("Modules are switched in the game: Right Shift.")))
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
