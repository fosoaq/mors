//! The Proxies page: one switch for everything the launcher and the game send, the shared list
//! (`mors_core::share`), a check that tells the answer time and the country, and the fields of the
//! chosen one at the right. A proxy that does not answer is never replaced by a direct connection.

use super::{
    Ask, Launcher,
    field::Field,
    pages::{self, labelled},
    t,
    theme::*,
};
use gpui::{
    App, ClickEvent, Context, FontWeight, MouseButton, PathPromptOptions, SharedString, Window, div, prelude::*, px,
    rgb,
};
use mors_core::{
    proxy::{self, Kind, Proxy},
    share::{Checked, ProxyEntry},
};
use mors_launcher::{
    i18n::{tr, trf},
    net,
};
use std::{collections::HashSet, time::Duration};

/// How long a check waits for a proxy.
const CHECK_WAIT: Duration = Duration::from_secs(8);
/// A pasted list or a file is read up to this much.
const MAX_LIST: u64 = 4 << 20;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ProxyMenu {
    Add,
}

pub struct ProxiesState {
    pub sel: Option<String>,
    pub search: Field,
    pub host: Field,
    pub port: Field,
    pub user: Field,
    pub pass: Field,
    pub menu: Option<ProxyMenu>,
    /// The entry whose values the fields show now.
    filled_for: Option<String>,
    /// A new proxy being written: it joins the list once it has an address and a port.
    pub draft: Option<Kind>,
    pub checking: HashSet<String>,
}

impl ProxiesState {
    pub fn new(cx: &mut App) -> Self {
        ProxiesState {
            sel: None,
            search: Field::new(cx, "Search", false),
            host: Field::new(cx, "Address", false),
            port: Field::new(cx, "Port", false),
            user: Field::new(cx, "None", false),
            pass: Field::new(cx, "None", true),
            menu: None,
            filled_for: None,
            draft: None,
            checking: HashSet::new(),
        }
    }
}

fn answer(c: Option<Checked>, checking: bool) -> gpui::Div {
    let words = |s: String, color: u32| {
        div().w(px(96.)).flex_none().flex().justify_end().text_size(px(13.)).text_color(rgb(color)).child(s)
    };
    if checking {
        return words(tr("Checking…").into_owned(), DIM);
    }
    match c {
        Some(Checked::Answers { ms }) => words(
            trf("{ms} ms", &[("ms", &ms.to_string())]),
            if ms < 60 {
                GOOD
            } else if ms < 130 {
                INK
            } else {
                WARN
            },
        ),
        Some(Checked::NoAnswer) => words(tr("No answer").into_owned(), BAD),
        None => words(String::new(), DIM),
    }
}

fn kind_label(k: Kind) -> &'static str {
    k.name()
}

impl Launcher {
    /// The chosen entry: the one clicked, else the one in use, else the first.
    fn prox_selected(&self) -> Option<ProxyEntry> {
        let all = &self.sh.proxies;
        let pick = |id: &Option<String>| id.as_ref().and_then(|id| all.list.iter().find(|p| p.id == *id));
        if self.prox.draft.is_some() {
            return None;
        }
        pick(&self.prox.sel).or_else(|| pick(&all.current)).or(all.list.first()).cloned()
    }

    fn prox_fill(&mut self, e: Option<&ProxyEntry>) {
        if self.prox.draft.is_some() {
            return;
        }
        let id = e.map(|e| e.id.clone());
        if self.prox.filled_for == id {
            return;
        }
        self.prox.filled_for = id;
        if let Some(e) = e {
            self.prox.host.text = e.proxy.host.clone();
            self.prox.port.text = e.proxy.port.to_string();
            self.prox.user.text = e.proxy.user.clone();
            self.prox.pass.text = e.proxy.password.clone();
        }
    }

    /// A new proxy to write: empty fields; it joins the list once it has an address and a port.
    fn prox_start_draft(&mut self) {
        self.prox.draft = Some(Kind::Socks5);
        self.prox.filled_for = None;
        for f in [&mut self.prox.host, &mut self.prox.port, &mut self.prox.user, &mut self.prox.pass] {
            f.text.clear();
        }
        self.prox.port.text = "1080".into();
    }

    /// The fields changed: written to the entry (or, for a draft, the entry made) when they read.
    fn prox_edited(&mut self, cx: &mut Context<Self>) {
        let host = self.prox.host.text.trim().trim_matches(['[', ']']).to_owned();
        let Ok(port) = self.prox.port.text.trim().parse::<u16>() else { return };
        if host.is_empty() || port == 0 || host.contains(['/', '@', ' ']) {
            return;
        }
        let (user, password) = (self.prox.user.text.clone(), self.prox.pass.text.clone());
        let (sel, draft) = (self.prox_selected(), self.prox.draft);
        let result = net::shared().edit_proxies(|all| match (&sel, draft) {
            (Some(e), None) => {
                if let Some(p) = all.list.iter_mut().find(|p| p.id == e.id) {
                    let kind = p.proxy.kind;
                    let new = Proxy { kind, host: host.clone(), port, user: user.clone(), password: password.clone() };
                    if p.proxy != new {
                        p.proxy = new;
                        p.checked = None;
                        p.country = None;
                    }
                }
                None
            }
            (_, Some(kind)) => {
                Some(all.add(Proxy { kind, host: host.clone(), port, user: user.clone(), password: password.clone() }))
            }
            _ => None,
        });
        match result {
            Ok(Some(id)) => {
                self.prox.draft = None;
                self.prox.sel = Some(id.clone());
                self.prox.filled_for = Some(id);
            }
            Ok(None) => {}
            Err(e) => self.toast(tr(&e).into_owned()),
        }
        self.reload_shared(cx);
    }

    fn prox_set_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.prox.draft.is_some() {
            self.prox.draft = Some(kind);
            return;
        }
        let Some(e) = self.prox_selected() else { return };
        let _ = net::shared().edit_proxies(|all| {
            if let Some(p) = all.list.iter_mut().find(|p| p.id == e.id) {
                p.proxy.kind = kind;
                p.checked = None;
                p.country = None;
            }
        });
        self.reload_shared(cx);
    }

    fn prox_switch(&mut self, cx: &mut Context<Self>) {
        if let Some(acc) = self.shared_current().cloned() {
            let next = if acc.proxy.is_some() {
                None
            } else {
                self.prox_selected()
                    .map(|p| p.id)
                    .or_else(|| {
                        self.sh.proxies.current.clone().filter(|id| self.sh.proxies.list.iter().any(|p| p.id == *id))
                    })
                    .or_else(|| self.sh.proxies.list.first().map(|p| p.id.clone()))
            };
            if acc.proxy.is_none() && next.is_none() {
                self.toast(tr("Add a proxy first.").into_owned());
                return;
            }
            if let Err(e) = net::shared().set_account_proxy(&acc.id, next.as_deref()) {
                self.toast(tr(&e).into_owned());
            }
            self.reload_shared(cx);
            return;
        }
        let first = self.sh.proxies.list.first().map(|p| p.id.clone());
        let chosen = self.prox_selected().map(|p| p.id);
        let r = net::shared().edit_proxies(|all| {
            all.on = !all.on;
            if all.on && all.current.as_ref().is_none_or(|c| !all.list.iter().any(|p| p.id == *c)) {
                all.current = chosen.or(first);
            }
        });
        if let Err(e) = r {
            self.toast(tr(&e).into_owned());
        }
        self.reload_shared(cx);
    }

    fn prox_use(&mut self, id: String, cx: &mut Context<Self>) {
        let _ = net::shared().edit_proxies(|all| {
            all.current = Some(id.clone());
            all.on = true;
        });
        if let Some(acc) = self.shared_current().cloned() {
            match net::shared().set_account_proxy(&acc.id, Some(&id)) {
                Ok(()) => self.toast(trf("Proxy assigned to {name}", &[("name", &acc.name)])),
                Err(e) => self.toast(tr(&e).into_owned()),
            }
        } else {
            self.toast(tr("Proxy on, from the next connection").into_owned());
        }
        self.prox.sel = Some(id);
        self.reload_shared(cx);
    }

    /// Asks each proxy, beside the others, how it answers and where it goes out.
    pub fn prox_check(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        for id in ids {
            let Some(entry) = self.sh.proxies.list.iter().find(|p| p.id == id).cloned() else { continue };
            if !self.prox.checking.insert(id.clone()) {
                continue;
            }
            cx.spawn(async move |this, cx| {
                let (checked, country) =
                    cx.background_executor().spawn(async move { proxy::check(&entry.proxy, CHECK_WAIT) }).await;
                let _ = this.update(cx, |this, cx| {
                    this.prox.checking.remove(&id);
                    let _ = net::shared().edit_proxies(|all| {
                        if let Some(p) = all.list.iter_mut().find(|p| p.id == id) {
                            p.checked = Some(checked);
                            if country.is_some() {
                                p.country = country;
                            }
                        }
                    });
                    this.reload_shared(cx);
                });
            })
            .detach();
        }
        cx.notify();
    }

    /// Takes every proxy in a text into the list: how many, and how many lines were none.
    fn prox_add_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let (found, bad) = proxy::parse_many(text);
        if found.is_empty() {
            self.toast(if bad.is_empty() {
                tr("No proxy found in it.").into_owned()
            } else {
                trf("No proxy could be read: {n} lines are none.", &[("n", &bad.len().to_string())])
            });
            return;
        }
        let r = net::shared().edit_proxies(|all| found.into_iter().map(|p| all.add(p)).collect::<Vec<_>>());
        match r {
            Ok(ids) => {
                self.toast(if bad.is_empty() {
                    trf("Added {n} proxies", &[("n", &ids.len().to_string())])
                } else {
                    trf(
                        "Added {n} proxies, {bad} lines are none",
                        &[("n", &ids.len().to_string()), ("bad", &bad.len().to_string())],
                    )
                });
                self.prox.sel = ids.first().cloned();
                self.prox.draft = None;
                self.reload_shared(cx);
                self.prox_check(ids, cx);
            }
            Err(e) => self.toast(tr(&e).into_owned()),
        }
    }

    fn prox_add_file(&mut self, cx: &mut Context<Self>) {
        let rx =
            cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(file) = paths.into_iter().next() else { return };
            let text = cx
                .background_executor()
                .spawn(async move {
                    use std::io::Read;
                    let mut text = String::new();
                    std::fs::File::open(&file)
                        .and_then(|f| f.take(MAX_LIST).read_to_string(&mut text))
                        .map(|_| text)
                        .map_err(|e| e.to_string())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match text {
                    Ok(text) => this.prox_add_text(&text, cx),
                    Err(e) => this.toast(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn prox_menu(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        menu(250.)
            .child(menu_item("pa-one").child(icon("plus", 15., DIM)).child(t("One proxy")).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.prox.menu = None;
                    this.prox_start_draft();
                    cx.notify();
                },
            )))
            .child(menu_item("pa-clip").child(icon("copy", 15., DIM)).child(t("From the clipboard")).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.prox.menu = None;
                    match cx.read_from_clipboard().and_then(|c| c.text()) {
                        Some(text) if text.len() as u64 <= MAX_LIST => this.prox_add_text(&text, cx),
                        _ => this.toast(tr("The clipboard holds no text.").into_owned()),
                    }
                    cx.notify();
                }),
            ))
            .child(menu_item("pa-file").child(icon("file", 15., DIM)).child(t("From a file")).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.prox.menu = None;
                    this.prox_add_file(cx);
                },
            )))
    }

    pub fn proxies_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all = self.sh.proxies.clone();
        let chosen = self.prox_selected();
        self.prox_fill(chosen.as_ref());
        let q = self.prox.search.text.to_lowercase();
        let rows: Vec<ProxyEntry> = all
            .list
            .iter()
            .filter(|p| {
                format!("{} {}", p.proxy.address(), p.country.as_deref().unwrap_or("")).to_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        let search = div().w(px(190.)).child(
            self.input("prox-search", |l| &mut l.prox.search, Some("search"), |_, _| {}, |_, _| {}, window, cx)
                .bg(rgb(S1())),
        );
        let add = div()
            .relative()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(pages::main_button("prox-add", t("Add")).child(icon("plus", 15., ON_ACCENT)).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.prox.menu = if this.prox.menu.is_some() { None } else { Some(ProxyMenu::Add) };
                    cx.notify();
                },
            )))
            .when(self.prox.menu.is_some(), |d| {
                d.child(
                    gpui::deferred(div().absolute().top(px(38.)).right_0().child(self.prox_menu(cx))).with_priority(1),
                )
            });
        let ids: Vec<String> = all.list.iter().map(|p| p.id.clone()).collect();
        let current_acc = self.shared_current().cloned();
        let switch_on = match &current_acc {
            Some(acc) => acc.proxy.is_some(),
            None => all.on,
        };
        let top_note: SharedString = match &current_acc {
            Some(acc) if acc.proxy.is_some() => trf("Active for {name}", &[("name", &acc.name)]).into(),
            Some(acc) => trf("{name} connects directly", &[("name", &acc.name)]).into(),
            None if all.on => t("Servers, pings and sign-in go through it"),
            None => t("Off: everything connects directly"),
        };
        let top = pages::top("Proxies")
            .child(
                switch("prox-on", switch_on)
                    .ml(px(6.))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.prox_switch(cx))),
            )
            .child(text(13., DIM).child(top_note))
            .child(div().flex_1())
            .child(search)
            .child(
                icon_text_button("prox-all", "refresh-cw", t("Check all"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.prox_check(ids.clone(), cx))),
            )
            .child(add);
        let active_proxy_id = match &current_acc {
            Some(acc) => acc.proxy.as_deref(),
            None if all.on => all.current.as_deref(),
            None => None,
        };
        let items = rows.iter().map(|p| {
            let bound: Vec<String> = self
                .sh
                .accounts
                .list
                .iter()
                .filter(|a| a.proxy.as_deref() == Some(p.id.as_str()))
                .map(|a| a.name.clone())
                .collect();
            self.prox_row(
                p,
                active_proxy_id == Some(p.id.as_str()),
                &bound,
                chosen.as_ref().is_some_and(|c| c.id == p.id),
                cx,
            )
            .into_any_element()
        });
        let list = pages::list("prox-list").children(items).when(rows.is_empty(), |d| {
            d.child(div().size_full().min_h(px(240.)).flex().items_center().justify_center().child(
                text(14., DIM).child(if all.list.is_empty() {
                    t("No proxies yet. Add one, or paste a list.")
                } else {
                    t("No proxy by that address")
                }),
            ))
        });
        pages::win(top, list, self.prox_side(chosen, window, cx))
    }

    fn prox_row(
        &mut self,
        p: &ProxyEntry,
        in_use: bool,
        bound: &[String],
        selected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let group = SharedString::from(format!("pr-{}", p.id));
        let (id1, id2) = (p.id.clone(), p.id.clone());
        let tail = div().w(px(96.)).flex_none().flex().justify_end().child(if in_use {
            pages::current().into_any_element()
        } else if p.checked != Some(Checked::NoAnswer) {
            pages::use_button(format!("pu-{}", p.id))
                .when(!selected, |d| d.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.prox_use(id2.clone(), cx);
                }))
                .into_any_element()
        } else {
            div().into_any_element()
        });
        let country = p
            .country
            .clone()
            .unwrap_or_else(|| tr(if p.checked.is_some() { "Unknown" } else { "Not checked" }).into_owned());
        let detail = if bound.is_empty() {
            format!("{}, {}", kind_label(p.proxy.kind), p.proxy.address())
        } else {
            format!("{}, {} · {}", kind_label(p.proxy.kind), p.proxy.address(), bound.join(", "))
        };
        pages::item(format!("prow-{}", p.id), selected, group)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .child(text(15.5, INK).font_weight(FontWeight::MEDIUM).child(country))
                    .child(text(13.5, DIM).overflow_hidden().whitespace_nowrap().child(detail)),
            )
            .child(answer(p.checked, self.prox.checking.contains(&p.id)))
            .child(tail)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.prox.sel = Some(id1.clone());
                this.prox.draft = None;
                this.prox.menu = None;
                cx.notify();
            }))
    }

    fn prox_side(
        &mut self,
        chosen: Option<ProxyEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if chosen.is_none() && self.prox.draft.is_none() {
            return pages::side().into_any_element();
        }
        let kind = chosen.as_ref().map(|p| p.proxy.kind).or(self.prox.draft).unwrap_or(Kind::Socks5);
        let seg = pages::seg().w_full().children([Kind::Socks5, Kind::Socks4, Kind::Http].map(|k| {
            pages::seg_item(format!("pk-{}", k.name()), k.name(), k == kind)
                .flex_1()
                .flex()
                .justify_center()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.prox_set_kind(k, cx)))
        }));
        let fed: fn(&mut Launcher, &mut Context<Launcher>) = |this, cx| this.prox_edited(cx);
        let host = self
            .input("pf-host", |l| &mut l.prox.host, None, fed, |_, _| {}, window, cx)
            .bg(rgb(BG()))
            .into_any_element();
        let port = self
            .input("pf-port", |l| &mut l.prox.port, None, fed, |_, _| {}, window, cx)
            .bg(rgb(BG()))
            .into_any_element();
        let user = self
            .input("pf-user", |l| &mut l.prox.user, None, fed, |_, _| {}, window, cx)
            .bg(rgb(BG()))
            .into_any_element();
        let pass = self
            .input("pf-pass", |l| &mut l.prox.pass, None, fed, |_, _| {}, window, cx)
            .bg(rgb(BG()))
            .into_any_element();
        let id = chosen.as_ref().map(|p| p.id.clone());
        let (id_check, id_del) = (id.clone(), id.clone());
        let name = chosen.as_ref().map(|p| p.proxy.address()).unwrap_or_default();
        pages::side()
            .child(div().pb(px(16.)).child(seg))
            .child(div().flex().gap(px(10.)).child(div().flex_1().child(labelled(t("Address"), host))).child(div().w(px(92.)).child(labelled(t("Port"), port))))
            .child(labelled(t("Login, if any"), user))
            .child(labelled(t("Password, if any"), pass))
            .child(div().flex_1())
            .child(div().pb(px(14.)).child(text(14., DIM).child(t("If it does not answer, nothing is sent. Mors never falls back to your own address."))))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(button("pf-check", t("Check")).flex_1().justify_center().h(px(34.)).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Some(id) = &id_check {
                            this.prox_check(vec![id.clone()], cx);
                        }
                    })))
                    .child(tip(icon_button("pf-del", "trash-2", 34.).bg(rgb(S2())), t("Remove")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        match &id_del {
                            Some(id) => {
                                let (id, name) = (id.clone(), name.clone());
                                let used_by: Vec<String> = this
                                    .sh
                                    .accounts
                                    .list
                                    .iter()
                                    .filter(|a| a.proxy.as_deref() == Some(id.as_str()))
                                    .map(|a| a.name.clone())
                                    .collect();
                                let note = if used_by.is_empty() {
                                    "If it is the one in use, nothing connects until you choose another or turn the proxy off.".to_owned()
                                } else {
                                    trf(
                                        "Used by {names}. Removing it blocks their connections until you pick another proxy or Direct.",
                                        &[("names", &used_by.join(", "))],
                                    )
                                };
                                this.ask = Some(Ask {
                                    title: trf("Remove the proxy {name}?", &[("name", &name)]),
                                    note: if used_by.is_empty() { tr(&note).into_owned() } else { note },
                                    yes: tr("Remove").into_owned(),
                                    act: std::rc::Rc::new(move |this, cx| {
                                        let _ = net::shared().edit_proxies(|all| {
                                            all.list.retain(|p| p.id != id);
                                            if all.current.as_deref() == Some(id.as_str()) {
                                                all.current = None;
                                            }
                                        });
                                        this.prox.sel = None;
                                        this.reload_shared(cx);
                                    }),
                                    calm: false,
                                });
                            }
                            None => this.prox.draft = None,
                        }
                        cx.notify();
                    }))),
            )
            .into_any_element()
    }
}
