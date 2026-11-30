//! The Profiles page: a card per profile, the one the game starts with chosen like a radio button.
//! A card says what the profile is for and what it holds in a few words; its modules open in a
//! sheet of their own. The profiles from Mors come from GitHub; the player's own are theirs.

use super::{t, theme::*, Launcher};
use gpui::{div, prelude::*, px, rgb, ClickEvent, Context, FontWeight, MouseButton, PathPromptOptions, SharedString, Window};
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
    pub synced: Option<Instant>,
    pub syncing: bool,
    pub error: Option<String>,
    /// The card whose "···" menu is open.
    pub menu: Option<String>,
    pub confirm_delete: Option<String>,
    /// The profile whose modules are shown in a sheet.
    pub viewing: Option<String>,
}

/// What a profile holds, counted.
struct Summary {
    always: usize,
    keys: Vec<(String, String, bool)>,
    changed: usize,
}

fn summary(p: &Profile) -> Summary {
    let mods = profiles::modules();
    let states = profiles::states(&p.text);
    let mut keys: Vec<(String, String, bool)> = states
        .iter()
        .enumerate()
        .filter(|(i, s)| !s.on && !mods[*i].hidden && mods[*i].id != "click_gui" && s.bind.is_some())
        .filter_map(|(i, s)| s.bind.as_ref().map(|(k, hold)| (mods[i].name.clone(), profiles::key_words(k), *hold)))
        .collect();
    keys.sort();
    Summary {
        always: states.iter().enumerate().filter(|(i, s)| s.on && !mods[*i].hidden).count(),
        keys,
        changed: states.iter().map(|s| s.changed.len()).sum(),
    }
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

    fn choose_profile(&mut self, name: &str) {
        let Some(h) = self.instance.as_ref().map(|i| i.home.clone()) else { return };
        match profiles::make_current(&h, name) {
            Ok(()) => self.toast(tr("The game starts with this profile next time.").into_owned()),
            Err(e) => self.toast(e),
        }
        self.profiles_reload();
    }

    pub fn profiles_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.profiles.list.is_empty() {
            self.profiles_reload();
        }
        let checked: SharedString = match (self.profiles.syncing, self.profiles.synced) {
            (true, _) => t("Checking for new profiles from Mors…"),
            (_, Some(at)) => trf("Profiles from Mors checked {when}", &[("when", &super::play::ago(std::time::SystemTime::now() - at.elapsed()))]).into(),
            _ => "".into(),
        };
        let head = div()
            .flex()
            .items_start()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(text(22., INK).font_weight(FontWeight::SEMIBOLD).child(t("Profiles")))
                    .child(text(12.5, DIM).child(t("A profile is the set of modules, keys and settings the game starts with. Choose one."))),
            )
            .child(icon_text_button("prof-import", "download", t("Import")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.profiles_import(cx))))
            .child(tip(icon_button("prof-check", "refresh-cw", 34.), t("Check for new profiles from Mors")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.profiles.synced = None;
                this.profiles_sync(cx);
            })));
        let list = self.profiles.list.clone();
        let (mors, mine): (Vec<Profile>, Vec<Profile>) = list.into_iter().partition(|p| p.from_mors);
        let mut body = div().flex().flex_col().gap(px(26.));
        // From Mors.
        let mut group = div().flex().flex_col().gap(px(10.)).child(
            div()
                .flex()
                .items_baseline()
                .gap(px(10.))
                .child(text(14., INK).font_weight(FontWeight::MEDIUM).child(t("From Mors")))
                .child(text(12., FAINT).child(checked)),
        );
        if mors.is_empty() {
            let why = self.profiles.error.clone().map(|e| tr(&e).into_owned()).unwrap_or_else(|| tr("None yet.").into_owned());
            group = group.child(
                div()
                    .p(px(16.))
                    .rounded(px(14.))
                    .bg(rgb(S1))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(icon("layers", 18., FAINT))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(text(13., INK).child(why))
                            .child(text(12., DIM).child(t("Default, PvP and Build: ready-made sets for everyday play, fights and building. They come with the next check once Mors publishes them."))),
                    ),
            );
        } else {
            let cards = mors.into_iter().map(|p| self.profile_card(p, cx).into_any_element()).collect::<Vec<_>>();
            group = group.child(div().grid().grid_cols(2).gap(px(10.)).children(cards));
        }
        body = body.child(group);
        // The player's own.
        let cards = mine.into_iter().map(|p| self.profile_card(p, cx).into_any_element()).collect::<Vec<_>>();
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(text(14., INK).font_weight(FontWeight::MEDIUM).child(t("Yours")))
                .child(if cards.is_empty() {
                    text(12.5, DIM).child(t("None yet: the game makes one the first time it starts, and Copy makes one from a profile above.")).into_any_element()
                } else {
                    div().grid().grid_cols(2).gap(px(10.)).children(cards).into_any_element()
                }),
        );
        div()
            .id("profiles-page")
            .size_full()
            .overflow_y_scroll()
            .px(px(36.))
            .pt(px(24.))
            .pb(px(30.))
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(head)
            .child(body)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(text(12., FAINT).child(t("In the game the module menu opens with")))
                    .child(keycap(t("Right Shift")))
                    .child(text(12., FAINT).child(t("and changes the profile in use."))),
            )
    }

    fn profile_card(&mut self, p: Profile, cx: &mut Context<Self>) -> impl IntoElement {
        let active = p.name == self.profiles.current;
        let s = summary(&p);
        let about = p.about();
        let words = if about.is_empty() {
            trf("{always} modules always on, {keys} on keys.", &[("always", &s.always.to_string()), ("keys", &s.keys.len().to_string())])
        } else {
            about
        };
        let origin = if p.from_mors && p.changed {
            t("From Mors · changed by you")
        } else if p.from_mors {
            t("From Mors")
        } else {
            t("Yours")
        };
        let open_menu = self.profiles.menu.as_deref() == Some(p.name.as_str());
        let (n1, n2, n3) = (p.name.clone(), p.name.clone(), p.name.clone());
        let more = div()
            .relative()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                icon_button(format!("pm-{}", p.name), "more", 30.)
                    .when(open_menu, |d| d.bg(rgb(S3)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.profiles.menu = if this.profiles.menu.as_deref() == Some(n2.as_str()) { None } else { Some(n2.clone()) };
                        this.profiles.confirm_delete = None;
                        cx.notify();
                    })),
            )
            .when(open_menu, |d| d.child(gpui::deferred(div().absolute().top(px(34.)).right_0().child(self.profile_menu(&p, cx))).with_priority(1)));
        let keys = s.keys.iter().take(4).map(|(name, key, hold)| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(keycap(t(key)))
                .child(text(12., DIM).child(name.clone()))
                .when(*hold, |d| d.child(text(11., FAINT).child(t("hold"))))
        });
        let more_keys = s.keys.len().saturating_sub(4);
        div()
            .id(gpui::ElementId::Name(format!("prof-{}", p.name).into()))
            .p(px(18.))
            .rounded(px(14.))
            .bg(rgb(if active { S2 } else { S1 }))
            .cursor_pointer()
            .hover(|st| st.bg(rgb(S2)))
            .flex()
            .flex_col()
            .gap(px(12.))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.choose_profile(&n1);
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(18.))
                            .flex_none()
                            .rounded_full()
                            .border_2()
                            .border_color(rgb(if active { ACCENT } else { FAINT }))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(active, |d| d.child(div().size(px(8.)).rounded_full().bg(rgb(ACCENT)))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(text(16., INK).font_weight(FontWeight::SEMIBOLD).child(p.title()))
                            .child(text(11.5, if active { ACCENT } else { FAINT }).child(if active { t("The game starts with it") } else { origin })),
                    )
                    .child(more),
            )
            .child(text(12.5, DIM).line_clamp(3).child(words))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(14.))
                    .gap_y(px(8.))
                    .children(keys)
                    .when(more_keys > 0, |d| d.child(text(12., FAINT).child(trf("and {n} more", &[("n", &more_keys.to_string())])))),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(14.))
                    .text_size(px(12.))
                    .text_color(rgb(FAINT))
                    .child(trf("{n} always on", &[("n", &s.always.to_string())]))
                    .child(trf("{n} on keys", &[("n", &s.keys.len().to_string())]))
                    .when(s.changed > 0, |d| d.child(trf("{n} settings changed", &[("n", &s.changed.to_string())])))
                    .child(div().flex_1())
                    .child(
                        link(format!("pv-{}", p.name), t("Modules"))
                            .child(icon("chevron-right", 13., DIM))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                cx.stop_propagation();
                                this.profiles.viewing = Some(n3.clone());
                                cx.notify();
                            })),
                    ),
            )
    }

    fn profile_menu(&mut self, p: &Profile, cx: &mut Context<Self>) -> impl IntoElement {
        let home = self.instance.as_ref().map(|i| i.home.clone());
        let (h1, h2) = (home.clone(), home);
        let (p1, n_view, n_del) = (p.clone(), p.name.clone(), p.name.clone());
        let export = p.text.clone();
        let confirming = self.profiles.confirm_delete.as_deref() == Some(p.name.as_str());
        let deletable = !p.from_mors && p.name != self.profiles.current;
        menu(250.)
            .child(menu_item("pmi-view").child(icon("layers", 15., DIM)).child(t("Modules")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.profiles.menu = None;
                this.profiles.viewing = Some(n_view.clone());
                cx.notify();
            })))
            .child(menu_item("pmi-copy").child(icon("copy", 15., DIM)).child(two_lines(t("Make a copy"), Some(t("A profile of yours to change")))).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.profiles.menu = None;
                    if let Some(h) = &h1 {
                        if let Err(e) = profiles::duplicate(h, &p1) {
                            this.toast(e);
                        }
                        this.profiles_reload();
                    }
                    cx.notify();
                },
            )))
            .child(menu_item("pmi-export").child(icon("share-2", 15., DIM)).child(two_lines(t("Export"), Some(t("Copied as text, to send to a friend")))).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.profiles.menu = None;
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(export.clone()));
                    this.toast(tr("The profile is copied as text: paste it to a friend.").into_owned());
                    cx.notify();
                },
            )))
            .when(deletable, |d| {
                d.child(
                    menu_item("pmi-delete")
                        .text_color(rgb(BAD))
                        .when(confirming, |d| d.bg(dim_rgba(BAD, 0x22)))
                        .child(icon("trash-2", 15., BAD))
                        .child(if confirming { t("Press again to delete") } else { t("Delete") })
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if this.profiles.confirm_delete.as_deref() == Some(n_del.as_str()) {
                                if let Some(h) = &h2 {
                                    if let Err(e) = profiles::delete(h, &n_del) {
                                        this.toast(e);
                                    }
                                }
                                this.profiles.menu = None;
                                this.profiles.confirm_delete = None;
                                this.profiles_reload();
                            } else {
                                this.profiles.confirm_delete = Some(n_del.clone());
                            }
                            cx.notify();
                        })),
                )
            })
    }

    /// A profile's modules over the window: always on, on keys, settings changed.
    pub fn profile_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(p) = self.profiles.viewing.clone().and_then(|n| self.profiles.list.iter().find(|p| p.name == n).cloned()) else {
            return div().into_any_element();
        };
        let mods = profiles::modules();
        let states = profiles::states(&p.text);
        let row = |name: String, help: String, right: gpui::AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .py(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child(name))
                        .child(text(12., DIM).child(help)),
                )
                .child(right)
        };
        let section = |title: SharedString, count: usize| {
            div().pt(px(12.)).pb(px(4.)).flex().items_baseline().gap(px(8.)).child(text(14., INK).font_weight(FontWeight::SEMIBOLD).child(title)).child(text(12., FAINT).child(count.to_string()))
        };
        let mut always = Vec::new();
        let mut keyed = Vec::new();
        let mut changed = Vec::new();
        for (i, s) in states.iter().enumerate() {
            let m = &mods[i];
            if m.hidden || m.id == "click_gui" {
                continue;
            }
            if s.on {
                always.push(row(m.name.clone(), m.help.clone(), text(11.5, FAINT).child(t(&m.category)).into_any_element()));
            } else if let Some((k, hold)) = &s.bind {
                keyed.push(row(
                    m.name.clone(),
                    m.help.clone(),
                    div().flex().items_center().gap(px(6.)).child(keycap(t(&profiles::key_words(k)))).when(*hold, |d| d.child(text(11., DIM).child(t("hold")))).into_any_element(),
                ));
            }
            for (sid, v) in &s.changed {
                let st = m.settings.iter().find(|x| &x.id == sid);
                let name = st.map(|x| x.name.clone()).unwrap_or_else(|| sid.clone());
                let default = st.map(|x| x.default.clone()).unwrap_or_default();
                changed.push(row(
                    format!("{} · {name}", m.name),
                    trf("by default {v}", &[("v", &default)]),
                    text(13., ACCENT).child(v.clone()).into_any_element(),
                ));
            }
        }
        let (na, nk, nc) = (always.len(), keyed.len(), changed.len());
        let height = (f32::from(window.viewport_size().height) - 90.).min(640.);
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
                    .id("profile-sheet")
                    .relative()
                    .w(px(640.))
                    .h(px(height))
                    .rounded(px(18.))
                    .bg(rgb(S1))
                    .shadow_lg()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .flex()
                    .flex_col()
                    .child(
                        tip(icon_button("ps-close", "x", 32.), t("Close · Esc")).absolute().top(px(14.)).right(px(14.)).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.profiles.viewing = None;
                            cx.notify();
                        })),
                    )
                    .child(
                        div()
                            .px(px(26.))
                            .pt(px(24.))
                            .pb(px(8.))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(text(20., INK).font_weight(FontWeight::SEMIBOLD).child(p.title()))
                            .child(text(12.5, DIM).child(t("What this profile turns on, the keys it gives and the settings it changes. Change them in the game's module menu."))),
                    )
                    .child(
                        div()
                            .id("ps-body")
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .px(px(26.))
                            .pb(px(24.))
                            .child(section(t("Always on"), na))
                            .children(always)
                            .when(na == 0, |d| d.child(text(12.5, FAINT).child(t("Nothing."))))
                            .child(section(t("On keys"), nk))
                            .children(keyed)
                            .when(nk == 0, |d| d.child(text(12.5, FAINT).child(t("Nothing."))))
                            .child(section(t("Settings changed"), nc))
                            .children(changed)
                            .when(nc == 0, |d| d.child(text(12.5, FAINT).child(t("Nothing.")))),
                    ),
            )
            .into_any_element()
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
                            Ok(_) => this.toast(tr("Imported.").into_owned()),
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
