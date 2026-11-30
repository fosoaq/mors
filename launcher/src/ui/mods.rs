//! The Mods page: what is installed (Mors first, with its switch), and the catalogue.

use super::{field::Key, t, theme::*, Launcher};
use gpui::{div, prelude::*, px, rgb, ClickEvent, Context, FontWeight, KeyDownEvent, SharedString, Window};
use mors_launcher::{
    cli::Cli,
    i18n::trf,
    mods::{self, Found, Item, Kind, What},
    stats,
};

pub struct ModsState {
    pub find: bool,
    pub kind: Kind,
    pub horizon: bool,
    pub installed: Vec<Item>,
    pub results: Vec<Found>,
    pub searching: bool,
    pub menu: Option<String>,
    pub confirm: Option<String>,
    pub installing: Option<String>,
    pub loaded: bool,
    pub error: Option<String>,
}

impl Default for ModsState {
    fn default() -> Self {
        ModsState {
            find: false,
            kind: Kind::Mod,
            horizon: true,
            installed: Vec::new(),
            results: Vec::new(),
            searching: false,
            menu: None,
            confirm: None,
            installing: None,
            loaded: false,
            error: None,
        }
    }
}

impl Launcher {
    fn mods_cli(&self) -> Option<Cli> {
        let c = self.home.load().cli.filter(|c| c.present())?;
        Some(Cli::new(c.program, &self.home))
    }

    /// Lists what is installed again (on opening the page and after a change).
    pub fn mods_reload(&mut self, cx: &mut Context<Self>) {
        let Some(cli) = self.mods_cli() else { return };
        self.mods.loaded = true;
        cx.spawn(async move |this, cx| {
            let list = cx.background_executor().spawn(async move { mods::installed(&cli) }).await;
            let _ = this.update(cx, |this, cx| {
                match list {
                    Ok(l) => this.mods.installed = l,
                    Err(e) => this.toast(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn mods_search(&mut self, cx: &mut Context<Self>) {
        let Some(cli) = self.mods_cli() else { return };
        let (kind, horizon, q) = (self.mods.kind, self.mods.horizon, self.mods_query.text.clone());
        self.mods.searching = true;
        self.mods.error = None;
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { mods::search(&cli, kind, horizon, &q) }).await;
            let _ = this.update(cx, |this, cx| {
                this.mods.searching = false;
                match r {
                    Ok(l) => this.mods.results = l,
                    Err(e) => {
                        this.mods.results.clear();
                        this.mods.error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs a change in the background, then lists again.
    fn mods_do(&mut self, cx: &mut Context<Self>, job: impl FnOnce(&Cli) -> Result<(), String> + Send + 'static) {
        let Some(cli) = self.mods_cli() else { return };
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { job(&cli) }).await;
            let _ = this.update(cx, |this, cx| {
                this.mods.installing = None;
                if let Err(e) = r {
                    this.toast(e);
                }
                this.mods_reload(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn mods_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.mods.loaded {
            self.mods_reload(cx);
        }
        let head = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(tab("m-installed", t("Installed|tab"), !self.mods.find).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.mods.find = false;
                this.mods_reload(cx);
            })))
            .child(tab("m-find", t("Find"), self.mods.find).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.mods.find = true;
                if this.mods.results.is_empty() {
                    this.mods_search(cx);
                }
                cx.notify();
            })))
            .child(div().flex_1())
            .when(self.mods.find, |d| {
                d.child(tab("m-src-h", "Horizon", self.mods.horizon).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.mods.horizon = true;
                    this.mods_search(cx);
                })))
                .child(tab("m-src-m", "Modrinth", !self.mods.horizon).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.mods.horizon = false;
                    this.mods_search(cx);
                })))
            });
        let body = if self.mods.find { self.mods_find(window, cx).into_any_element() } else { self.mods_installed(cx).into_any_element() };
        div()
            .size_full()
            .px(px(48.))
            .pt(px(24.))
            .pb(px(20.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(head)
            .child(div().id("mods-body").flex_1().min_h(px(0.)).overflow_y_scroll().child(body))
    }

    fn mors_row(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self.settings.mors_on;
        row_box("mors-row", false)
            .child(div().size(px(36.)).rounded(px(9.)).bg(rgb(ACCENT)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child("Mors"))
                            .children(self.installed.clone().map(|v| text(12., DIM).child(v)))
                            .child(tag("Native")),
                    )
                    .child(text(12., DIM).child(if on { t("The client itself") } else { t("Off: the game starts as plain Horizon") })),
            )
            .child(status(if on { (t("Built"), GOOD) } else { (t("Off"), FAINT) }))
            .child(switch("mors-switch", on).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.settings.mors_on = !this.settings.mors_on;
                this.save_settings();
                cx.notify();
            })))
            .child(div().w(px(30.)))
    }

    fn mods_installed(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.mods.installed.clone();
        let mut list = div().flex().flex_col().gap(px(2.)).child(group(t("Mods"))).child(self.mors_row(cx));
        let sections: [(&str, fn(&Item) -> bool); 3] = [
            ("Mods", |i| i.what == What::Mod),
            ("Resource packs", |i| i.what == What::Pack { shader: false }),
            ("Shaders", |i| i.what == What::Pack { shader: true }),
        ];
        for (n, (title, pick)) in sections.into_iter().enumerate() {
            let rows: Vec<_> = items.iter().filter(|i| pick(i)).cloned().collect();
            if rows.is_empty() {
                continue;
            }
            if n > 0 {
                list = list.child(group(t(title)));
            }
            for item in rows {
                list = list.child(self.item_row(item, cx));
            }
        }
        if items.is_empty() {
            list = list.child(
                text(12.5, FAINT)
                    .pt(px(16.))
                    .px(px(12.))
                    .child(t("Nothing else yet. Find mods, resource packs and shaders under Find.")),
            );
        }
        list
    }

    fn item_row(&mut self, item: Item, cx: &mut Context<Self>) -> impl IntoElement {
        let key = format!("{:?}:{}", item.what, item.id);
        let open = self.mods.menu.as_deref() == Some(key.as_str());
        let (sw_item, menu_item_) = (item.clone(), item.clone());
        let key2 = key.clone();
        let mut more = div()
            .id(gpui::ElementId::Name(format!("more-{key}").into()))
            .size(px(30.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(open, |d| d.bg(rgb(S2)))
            .hover(|s| s.bg(rgb(S2)))
            .child(icon("more", 16., DIM))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.mods.menu = if this.mods.menu.as_deref() == Some(key2.as_str()) { None } else { Some(key2.clone()) };
                this.mods.confirm = None;
                cx.notify();
            }))
            .into_any_element();
        if open {
            more = div()
                .relative()
                .child(more)
                .child(gpui::deferred(div().absolute().top(px(34.)).right_0().child(self.item_menu(menu_item_, cx))).with_priority(1))
                .into_any_element();
        }
        let color = match item.what {
            What::Mod => 0x6aa7ff,
            What::Pack { shader: false } => 0xd8cfa8,
            What::Pack { shader: true } => 0xffd27a,
        };
        row_box(gpui::ElementId::Name(format!("row-{key}").into()), open)
            .child(div().size(px(36.)).rounded(px(9.)).bg(rgb(color)).opacity(0.85).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child(item.title.clone()))
                            .when(!item.version.is_empty(), |d| d.child(text(12., DIM).child(item.version.clone()))),
                    )
                    .child(text(12., DIM).whitespace_nowrap().overflow_hidden().text_ellipsis().child(item.note.clone())),
            )
            .child(status(if item.on { (t("On"), GOOD) } else { (t("Off"), FAINT) }))
            .child(switch(format!("sw-{key}"), item.on).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    let (it, on) = (sw_item.clone(), !sw_item.on);
                    this.mods_do(cx, move |cli| mods::switch(cli, &it, on));
                },
            )))
            .child(more)
    }

    fn item_menu(&mut self, item: Item, cx: &mut Context<Self>) -> impl IntoElement {
        let key = format!("{:?}:{}", item.what, item.id);
        let confirming = self.mods.confirm.as_deref() == Some(key.as_str());
        let folder = item.path.as_ref().and_then(|p| p.parent().map(|p| p.to_path_buf()));
        let file = item.path.clone();
        let doomed = item.clone();
        menu(260.)
            .when_some(folder, |d, f| {
                d.child(menu_item("mi-folder").child(two_lines(t("Open folder"), Some(t("Where the file is")))).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.mods.menu = None;
                        cx.open_with_system(&f);
                    }),
                ))
            })
            .when_some(file, |d, f| {
                let name: SharedString = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().into();
                d.child(menu_item("mi-file").child(two_lines(t("Show file"), Some(name))).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.mods.menu = None;
                        cx.reveal_path(&f);
                    },
                )))
            })
            .child(
                menu_item("mi-remove")
                    .text_color(rgb(BAD))
                    .child(two_lines(
                        if confirming { t("Remove for good") } else { t("Remove") },
                        Some(t("Takes it out of the game")),
                    ))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if confirming {
                            this.mods.menu = None;
                            let it = doomed.clone();
                            this.mods_do(cx, move |cli| mods::remove(cli, &it));
                        } else {
                            this.mods.confirm = Some(key.clone());
                        }
                        cx.notify();
                    })),
            )
    }

    fn mods_find(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kinds = Kind::ALL
            .iter()
            .map(|&k| {
                tab(format!("kind-{}", k.arg()), t(k.label()), self.mods.kind == k).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.mods.kind = k;
                    this.mods_search(cx);
                }))
            })
            .collect::<Vec<_>>();
        let horizon = self.mods.horizon;
        let rows = self
            .mods
            .results
            .clone()
            .into_iter()
            .map(|f| {
                let busy = self.mods.installing.as_deref() == Some(f.id.as_str());
                let support = f.support.clone().filter(|_| !horizon);
                let found = f.clone();
                row_box(gpui::ElementId::Name(format!("found-{}", f.id).into()), false)
                    .child(div().size(px(36.)).rounded(px(9.)).bg(rgb(S3)).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child(f.title.clone()))
                                    .when_some(support, |d, s| {
                                        let color = match s.as_str() {
                                            "Works" => GOOD,
                                            "Partly" => WARN,
                                            _ => BAD,
                                        };
                                        d.child(text(12., color).child(t(&s)))
                                    }),
                            )
                            .child(text(12., DIM).whitespace_nowrap().overflow_hidden().text_ellipsis().child(format!(
                                "{} · {}",
                                f.summary,
                                trf("{count} downloads", &[("count", &stats::thousands(f.downloads))])
                            ))),
                    )
                    .child(if busy {
                        text(13., DIM).px(px(13.)).child(t("Installing…")).into_any_element()
                    } else {
                        button(format!("inst-{}", f.id), t("Install"))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.mods.installing = Some(found.id.clone());
                                let (f, h) = (found.clone(), horizon);
                                this.mods_do(cx, move |cli| mods::install(cli, &f, h));
                                this.toast(trf("Installing {name}…", &[("name", &found.title)]));
                                cx.notify();
                            }))
                            .into_any_element()
                    })
            })
            .collect::<Vec<_>>();
        let empty = rows.is_empty();
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div().flex().items_center().gap(px(2.)).children(kinds).child(div().flex_1()).child(
                    div().w(px(300.)).child(
                        self.mods_query
                            .view("mods-query", window, Some("search"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                window.focus(&this.mods_query.focus, cx);
                                cx.notify();
                            }))
                            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                                match this.mods_query.key(ev, cx) {
                                    Key::Enter => {
                                        this.mods_search(cx);
                                        cx.stop_propagation();
                                    }
                                    Key::Changed => cx.stop_propagation(),
                                    Key::Ignored => {}
                                }
                                cx.notify();
                            })),
                    ),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .when(self.mods.searching, |d| d.child(text(12.5, DIM).px(px(12.)).child(t("Searching…"))))
                    .when_some(self.mods.error.clone().filter(|_| !self.mods.searching), |d, e| {
                        d.child(
                            div()
                                .px(px(12.))
                                .flex()
                                .flex_col()
                                .gap(px(10.))
                                .child(text(12.5, BAD).child(trf("The catalogue didn't answer: {error}", &[("error", &e)])))
                                .when(horizon, |d| {
                                    d.child(div().flex().child(button("try-modrinth", t("Search Modrinth")).on_click(cx.listener(
                                        |this, _: &ClickEvent, _, cx| {
                                            this.mods.horizon = false;
                                            this.mods_search(cx);
                                        },
                                    ))))
                                }),
                        )
                    })
                    .when(empty && !self.mods.searching && self.mods.error.is_none(), |d| {
                        d.child(text(12.5, FAINT).px(px(12.)).child(t("Nothing found.")))
                    })
                    .children(rows),
            )
    }
}

fn row_box(id: impl Into<gpui::ElementId>, on: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(14.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(10.))
        .when(on, |d| d.bg(rgb(S1)))
        .hover(|s| s.bg(rgb(S1)))
}

fn group(title: SharedString) -> impl IntoElement {
    text(12.5, FAINT).px(px(12.)).pt(px(12.)).pb(px(4.)).child(title)
}

fn tag(label: &str) -> impl IntoElement {
    div().text_size(px(11.)).text_color(rgb(DIM)).bg(rgb(S2)).rounded(px(6.)).px(px(7.)).py(px(1.)).child(label.to_owned())
}

fn status((label, color): (SharedString, u32)) -> impl IntoElement {
    div()
        .w(px(130.))
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(12.))
        .text_color(rgb(color))
        .child(div().size(px(6.)).rounded_full().bg(rgb(color)))
        .child(label)
}

