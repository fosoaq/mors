//! The Accounts page and its "Add account" sheet: the shared list (`mors_core::share`) the game
//! uses too. The account chosen here is the one the game plays as. Microsoft accounts sign in
//! through Horizon's program, a token or an offline name through the launcher's broker.

use super::{
    Launcher, Menu, Page,
    field::Field,
    pages::{self, labelled, note},
    t,
    theme::*,
};
use gpui::{
    App, ClickEvent, Context, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, RenderImage,
    SharedString, Window, div, img, prelude::*, px, rgb,
};
use horizon_cosmetics::preview::Camera;
use mors_core::share::{Account, AccountKind};
use mors_launcher::{
    accounts::plain,
    broker, cosmetics, flow, game,
    i18n::{tr, trf},
    net, skins,
};
use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

/// The turning player's view, in points (it fits the side panel).
const VIEW_W: f32 = 300.;
const VIEW_H: f32 = 340.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Microsoft,
    Tokens,
    Offline,
}

impl Filter {
    const ALL: [Filter; 4] = [Filter::All, Filter::Microsoft, Filter::Tokens, Filter::Offline];

    fn label(self) -> &'static str {
        match self {
            Filter::All => "All|accounts",
            Filter::Microsoft => "Microsoft",
            Filter::Tokens => "Tokens",
            Filter::Offline => "Offline",
        }
    }

    fn takes(self, kind: &AccountKind) -> bool {
        match self {
            Filter::All => true,
            Filter::Microsoft => *kind == AccountKind::Microsoft,
            Filter::Tokens => matches!(kind, AccountKind::Access | AccountKind::Refresh { .. }),
            Filter::Offline => *kind == AccountKind::Offline,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AddKind {
    Microsoft,
    Token,
    Offline,
}

impl AddKind {
    const ALL: [AddKind; 3] = [AddKind::Microsoft, AddKind::Token, AddKind::Offline];

    fn label(self) -> &'static str {
        match self {
            AddKind::Microsoft => "Microsoft",
            AddKind::Token => "Token or cookie",
            AddKind::Offline => "Offline",
        }
    }
}

pub struct AccountsState {
    pub sel: Option<String>,
    pub filter: Filter,
    pub search: Field,
    /// The "···" menu of the chosen account.
    pub menu: bool,
    /// The per-account proxy dropdown in the side panel.
    pub proxy_menu: bool,
    pub add: Option<AddKind>,
    pub token: Field,
    pub name: Field,
    pub adding: bool,
    pub error: Option<String>,
    skin_for: Option<String>,
    skin: Option<(Arc<horizon_cosmetics::Texture>, bool)>,
    skin_done: bool,
    camera: Camera,
    drag: Option<gpui::Point<gpui::Pixels>>,
    picture: Option<Arc<RenderImage>>,
    old_pictures: Vec<Arc<RenderImage>>,
    drawn: Option<String>,
}

impl AccountsState {
    pub fn new(cx: &mut App) -> Self {
        AccountsState {
            sel: None,
            filter: Filter::All,
            search: Field::new(cx, "Search", false),
            menu: false,
            proxy_menu: false,
            add: None,
            token: Field::new(cx, "Paste the token", true),
            name: Field::new(cx, "3 to 16 letters, digits or _", false),
            adding: false,
            error: None,
            skin_for: None,
            skin: None,
            skin_done: false,
            camera: Camera::HOME,
            drag: None,
            picture: None,
            old_pictures: Vec::new(),
            drawn: None,
        }
    }
}

pub fn kind_name(kind: &AccountKind) -> SharedString {
    t(match kind {
        AccountKind::Microsoft => "Microsoft",
        AccountKind::Access => "Access token",
        AccountKind::Refresh { .. } => "Refresh token",
        AccountKind::Offline => "Offline",
    })
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What is left of a token, in words.
fn left(secs: u64) -> String {
    if secs >= 2 * 86_400 {
        trf("{n} days left", &[("n", &(secs / 86_400).to_string())])
    } else if secs >= 3600 {
        trf("{n} h left", &[("n", &(secs / 3600).to_string())])
    } else {
        trf("{n} min left", &[("n", &(secs / 60).max(1).to_string())])
    }
}

/// The line under a name: its kind, then how it stands where that matters.
fn status(a: &Account) -> Option<(String, u32)> {
    match &a.kind {
        AccountKind::Access => match a.expires {
            Some(e) if e <= now() => Some((tr("Expired").into_owned(), BAD)),
            Some(e) if a.ended => {
                let _ = e;
                Some((tr("Expired").into_owned(), BAD))
            }
            Some(e) => Some((left(e - now()), if e - now() < 3600 { WARN } else { DIM })),
            None if a.ended => Some((tr("Expired").into_owned(), BAD)),
            None => None,
        },
        _ if a.ended => Some((tr("Sign-in ended").into_owned(), BAD)),
        _ => None,
    }
}

fn sub(a: &Account) -> gpui::Div {
    let line = div().flex().items_center().text_size(px(13.5)).text_color(rgb(DIM)).child(kind_name(&a.kind));
    match status(a) {
        Some((words, color)) => line.child(", ").child(div().text_color(rgb(color)).child(words.to_lowercase())),
        None => line,
    }
}

/// The 3D player's pixels as a texture, from a name: the game's default skin for it.
fn figure_texture(home: &mors_launcher::home::Home, name: &str) -> (Arc<horizon_cosmetics::Texture>, bool) {
    let bytes = skins::content(home, name);
    (Arc::new(horizon_cosmetics::Texture { width: 64, height: 64, rgba: bytes[1..].to_vec() }), bytes[0] == 1)
}

impl Launcher {
    /// The chosen account: the one clicked, else the current one, else the first.
    fn acc_selected(&self) -> Option<Account> {
        let all = &self.sh.accounts;
        let pick = |id: &Option<String>| id.as_ref().and_then(|id| all.list.iter().find(|a| a.id == *id));
        pick(&self.acc.sel).or_else(|| pick(&all.current)).or(all.list.first()).cloned()
    }

    /// Brings the chosen account's skin for the turning player.
    fn acc_load_skin(&mut self, a: &Account, cx: &mut Context<Self>) {
        self.acc.skin_for = Some(a.id.clone());
        self.acc.skin_done = false;
        self.acc.drawn = None;
        let Some(uuid) = a.uuid.clone() else {
            self.acc.skin = Some(figure_texture(&self.home, &a.name));
            self.acc.skin_done = true;
            return;
        };
        self.acc.skin = None;
        let (id, cache) = (a.id.clone(), self.home.root.join("heads"));
        cx.spawn(async move |this, cx| {
            let kept = {
                let (cache, uuid) = (cache.clone(), uuid.clone());
                cx.background_executor()
                    .spawn(async move {
                        let slim = game::skin_slim(&cache, &uuid);
                        game::skin_kept(&cache, &uuid)
                            .and_then(|s| cosmetics::skin_texture(&s))
                            .map(|s| (Arc::new(s), slim))
                    })
                    .await
            };
            let id2 = id.clone();
            if kept.is_some() {
                let _ = this.update(cx, |this, cx| {
                    if this.acc.skin_for.as_deref() == Some(id2.as_str()) && this.acc.skin.is_none() {
                        this.acc.skin = kept;
                        this.acc.drawn = None;
                        cx.notify();
                    }
                });
            }
            let fresh = cx
                .background_executor()
                .spawn(async move {
                    let skin = game::skin(&cache, &uuid).and_then(|s| cosmetics::skin_texture(&s));
                    skin.map(|s| (Arc::new(s), game::skin_slim(&cache, &uuid)))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.acc.skin_for.as_deref() == Some(id.as_str()) {
                    if fresh.is_some() {
                        this.acc.skin = fresh;
                        this.acc.drawn = None;
                    }
                    this.acc.skin_done = true;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn acc_picture(&mut self, window: &mut Window) -> Option<Arc<RenderImage>> {
        for old in self.acc.old_pictures.drain(..) {
            let _ = window.drop_image(old);
        }
        let (skin, slim) = self.acc.skin.clone()?;
        let c = self.acc.camera;
        let scale = window.scale_factor();
        let key =
            format!("{}|{:.1},{:.1},{:.2}|{scale}", self.acc.skin_for.as_deref().unwrap_or(""), c.yaw, c.pitch, c.zoom);
        if self.acc.drawn.as_deref() != Some(key.as_str()) || self.acc.picture.is_none() {
            let (w, h) = ((VIEW_W * scale) as u32, (VIEW_H * scale) as u32);
            let bgra = cosmetics::render(&skin, slim, &[], &c, w, h);
            let frame = image::Frame::new(image::RgbaImage::from_raw(w, h, bgra)?);
            let picture = Arc::new(RenderImage::new(vec![frame]));
            if let Some(old) = self.acc.picture.replace(picture) {
                self.acc.old_pictures.push(old);
            }
            self.acc.drawn = Some(key);
        }
        self.acc.picture.clone()
    }

    /// Makes the account the current one: the game's and the launcher's.
    pub fn acc_use(&mut self, id: String, name: &str, cx: &mut Context<Self>) {
        self.toast(trf("{name} is current, in the game too", &[("name", name)]));
        self.quiet(cx, move |h, tx| flow::use_account(h, tx, &id));
    }

    fn acc_check(&mut self, id: String, cx: &mut Context<Self>) {
        let home = self.home.clone();
        self.toast(tr("Checking…").into_owned());
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { broker::check(&home, &id) }).await;
            let _ = this.update(cx, |this, cx| {
                this.toast(match r {
                    Ok(()) => tr("Works").into_owned(),
                    Err(e) => tr(&e).into_owned(),
                });
                this.reload_shared(cx);
            });
        })
        .detach();
    }

    pub fn accounts_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all = self.sh.accounts.clone();
        let current = all.current.clone();
        let chosen = self.acc_selected();
        if let Some(a) = &chosen {
            if self.acc.skin_for.as_deref() != Some(a.id.as_str()) {
                self.acc_load_skin(a, cx);
            }
        }
        let q = self.acc.search.text.to_lowercase();
        let filter = self.acc.filter;
        let rows: Vec<Account> =
            all.list.iter().filter(|a| filter.takes(&a.kind) && a.name.to_lowercase().contains(&q)).cloned().collect();
        let filters = pages::seg().children(Filter::ALL.iter().map(|&f| {
            pages::seg_item(format!("af-{}", f.label()), t(f.label()), self.acc.filter == f).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.acc.filter = f;
                    cx.notify();
                },
            ))
        }));
        let search = div().w(px(190.)).child(
            self.input("acc-search", |l| &mut l.acc.search, Some("search"), |_, _| {}, |_, _| {}, window, cx)
                .bg(rgb(S1())),
        );
        let top = pages::top("Accounts").child(div().flex_1()).child(filters).child(search).child(
            pages::main_button("acc-add", t("Add account")).child(icon("plus", 15., ON_ACCENT)).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.acc.add = Some(AddKind::Microsoft);
                    this.acc.error = None;
                    cx.notify();
                },
            )),
        );
        let items = rows.iter().map(|a| {
            self.acc_row(
                a,
                current.as_deref() == Some(a.id.as_str()),
                chosen.as_ref().is_some_and(|c| c.id == a.id),
                cx,
            )
            .into_any_element()
        });
        let list = pages::list("acc-list").children(items).when(rows.is_empty(), |d| {
            d.child(div().size_full().min_h(px(240.)).flex().items_center().justify_center().child(
                text(14., DIM).child(if all.list.is_empty() {
                    t("No accounts yet. Add one to play.")
                } else {
                    t("No account by that name")
                }),
            ))
        });
        let side = match chosen {
            Some(a) => self.acc_side(a, current.as_deref(), window, cx).into_any_element(),
            None => pages::side().into_any_element(),
        };
        pages::win(top, list, side)
    }

    fn acc_row(&mut self, a: &Account, is_current: bool, selected: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let group = SharedString::from(format!("ar-{}", a.id));
        let (id1, id2, name) = (a.id.clone(), a.id.clone(), a.name.clone());
        let running = self.sessions.iter().any(|s| s.account_id == a.id);
        let proxy_badge = self.proxy_label_for(a);
        let tail = if is_current {
            pages::current().into_any_element()
        } else if a.ended {
            div().into_any_element()
        } else {
            pages::use_button(format!("au-{}", a.id))
                .when(!selected, |d| d.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.acc.sel = Some(id2.clone());
                    this.acc_use(id2.clone(), &name, cx);
                }))
                .into_any_element()
        };
        let mut sub_row = sub(a);
        if let Some((label, ok)) = proxy_badge {
            sub_row = sub_row
                .child(div().text_color(rgb(FAINT)).child(" · "))
                .child(div().text_color(rgb(if ok { DIM } else { BAD })).child(label));
        }
        pages::item(format!("arow-{}", a.id), selected, group)
            .child(self.head(a.uuid.as_deref(), &a.name, 36.))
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
                            .gap(px(6.))
                            .child(
                                text(15.5, INK)
                                    .font_weight(FontWeight::MEDIUM)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(a.name.clone()),
                            )
                            .when(running, |d| d.child(div().size(px(7.)).flex_none().rounded_full().bg(rgb(GOOD)))),
                    )
                    .child(sub_row),
            )
            .child(tail)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.acc.sel = Some(id1.clone());
                this.acc.menu = false;
                this.acc.proxy_menu = false;
                cx.notify();
            }))
    }

    fn acc_side(
        &mut self,
        a: Account,
        current: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let picture = self.acc_picture(window);
        let dragging = self.acc.drag.is_some();
        let view = div()
            .id("acc-view")
            .w(px(VIEW_W))
            .h(px(VIEW_H))
            .flex_none()
            .when(dragging, |d| d.cursor_grabbing())
            .when(!dragging, |d| d.cursor_grab())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.acc.drag = Some(ev.position);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                let Some(from) = this.acc.drag else { return };
                if ev.pressed_button != Some(MouseButton::Left) {
                    this.acc.drag = None;
                    return;
                }
                this.acc.camera =
                    this.acc.camera.dragged(f32::from(ev.position.x - from.x), f32::from(ev.position.y - from.y));
                this.acc.drag = Some(ev.position);
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    this.acc.drag = None;
                    cx.notify();
                }),
            )
            .child(match picture {
                Some(p) => img(p).w(px(VIEW_W)).h(px(VIEW_H)).into_any_element(),
                None => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(text(12.5, FAINT).child(if self.acc.skin_done {
                        t("No skin to show.")
                    } else {
                        t("Your skin is on its way…")
                    }))
                    .into_any_element(),
            });
        let (id_play, id_use, id_more) = (a.id.clone(), a.id.clone(), a.id.clone());
        let name = a.name.clone();
        let is_current = current == Some(a.id.as_str());
        let running_pids: Vec<u32> = self.sessions.iter().filter(|s| s.account_id == a.id).map(|s| s.pid).collect();
        let can_play = self.installed.is_some()
            && !a.ended
            && self.has_playable_account()
            && !self.busy
            && !self.nb.running
            && self.starting_account.is_none();
        let proxy_row = self.acc_proxy_picker(&a, cx);
        let action = if a.ended {
            // Sign-in over: a Microsoft one signs in again, a token needs a new token.
            let microsoft = a.kind == AccountKind::Microsoft;
            pages::main_button("acc-renew", if microsoft { t("Sign in again") } else { t("New token") })
                .flex_1()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if microsoft {
                        this.sign_in(cx);
                    } else {
                        this.acc.add = Some(AddKind::Token);
                        this.acc.error = None;
                    }
                    cx.notify();
                }))
                .into_any_element()
        } else {
            let mut bar = div().flex_1().flex().items_center().gap(px(8.));
            bar = bar.child(
                pages::main_button("acc-play", t("Play")).flex_1().when(!can_play, |d| d.opacity(0.45)).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if can_play {
                            this.launch_account(Some(id_play.clone()), cx);
                        }
                    }),
                ),
            );
            if !running_pids.is_empty() {
                let stop_pids = running_pids.clone();
                bar = bar.child(button("acc-stop", t("Stop")).h(px(34.)).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        for pid in &stop_pids {
                            this.stop_session(*pid, cx);
                        }
                    },
                )));
            } else if !is_current {
                bar = bar.child(button("acc-use", t("Use")).h(px(34.)).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        let name = name.clone();
                        this.acc_use(id_use.clone(), &name, cx);
                    },
                )));
            }
            bar.into_any_element()
        };
        let more = div()
            .relative()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(tip(icon_button("acc-more", "more", 34.).bg(rgb(S2())), t("More")).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.acc.menu = !this.acc.menu;
                    this.acc.proxy_menu = false;
                    cx.notify();
                },
            )))
            .when(self.acc.menu, |d| {
                d.child(
                    gpui::deferred(div().absolute().bottom(px(40.)).right_0().child(self.acc_menu(&a, id_more, cx)))
                        .with_priority(1),
                )
            });
        pages::side()
            .items_center()
            .child(view)
            .child(
                div().w_full().pt(px(6.)).child(text(20., INK).font_weight(FontWeight::SEMIBOLD).child(a.name.clone())),
            )
            .child(div().w_full().pt(px(2.)).child(sub(&a)))
            .child(proxy_row)
            .child(div().flex_1())
            .child(div().w_full().flex().items_center().gap(px(8.)).child(action).child(more))
    }

    fn acc_proxy_picker(&mut self, a: &Account, cx: &mut Context<Self>) -> impl IntoElement {
        let (label, color) = match self.proxy_label_for(a) {
            Some((l, true)) => (l, INK),
            Some((l, false)) => (l, BAD),
            None => (tr("Direct (no proxy)").into_owned(), DIM),
        };
        let acc_id = a.id.clone();
        let current_proxy = a.proxy.clone();
        let proxies = self.sh.proxies.list.clone();
        let dropdown = move |this_cx: &mut Context<Self>| {
            let acc_direct = acc_id.clone();
            let mut m = menu(296.).child(
                menu_item("ap-direct")
                    .when(current_proxy.is_none(), |d| d.bg(rgb(S2())))
                    .child(two_lines(tr("Direct (no proxy)").into_owned(), Some(t("Connect without a proxy"))))
                    .child(div().flex_1())
                    .when(current_proxy.is_none(), |d| d.child(icon("check", 15., ACCENT)))
                    .on_click(this_cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.acc.proxy_menu = false;
                        if let Err(e) = net::shared().set_account_proxy(&acc_direct, None) {
                            this.toast(tr(&e).into_owned());
                        }
                        this.reload_shared(cx);
                    })),
            );
            for p in proxies {
                let acc_p = acc_id.clone();
                let pid = p.id.clone();
                let on = current_proxy.as_deref() == Some(p.id.as_str());
                let title = p.country.clone().unwrap_or_else(|| p.proxy.address());
                let sub_line = format!("{}, {}", p.proxy.kind.name(), p.proxy.address());
                m = m.child(
                    menu_item(format!("ap-{}", p.id))
                        .when(on, |d| d.bg(rgb(S2())))
                        .child(two_lines(title, Some(sub_line.into())))
                        .child(div().flex_1())
                        .when(on, |d| d.child(icon("check", 15., ACCENT)))
                        .on_click(this_cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.acc.proxy_menu = false;
                            if let Err(e) = net::shared().set_account_proxy(&acc_p, Some(&pid)) {
                                this.toast(tr(&e).into_owned());
                            }
                            this.reload_shared(cx);
                        })),
                );
            }
            m
        };
        div().w_full().pt(px(14.)).flex().flex_col().gap(px(5.)).child(text(12., DIM).child(t("Proxy"))).child(
            div()
                .relative()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("acc-proxy-btn")
                        .w_full()
                        .h(px(34.))
                        .px(px(10.))
                        .rounded(px(8.))
                        .bg(rgb(if self.acc.proxy_menu { S3() } else { S2() }))
                        .hover(|s| s.bg(rgb(S3())))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(icon("network", 14., if color == BAD { BAD } else { DIM }))
                        .child(text(13., color).flex_1().overflow_hidden().whitespace_nowrap().child(label))
                        .child(icon("chevron-down", 12., FAINT))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.acc.proxy_menu = !this.acc.proxy_menu;
                            this.acc.menu = false;
                            cx.notify();
                        })),
                )
                .when(self.acc.proxy_menu, |d| {
                    d.child(gpui::deferred(div().absolute().top(px(38.)).left_0().child(dropdown(cx))).with_priority(1))
                }),
        )
    }

    fn acc_menu(&mut self, a: &Account, id: String, cx: &mut Context<Self>) -> impl IntoElement {
        let (id_check, id_remove) = (id.clone(), id);
        let (name_copy, name_remove) = (a.name.clone(), a.name.clone());
        let uuid = a.uuid.clone();
        menu(220.)
            .child(menu_item("am-check").child(icon("refresh-cw", 15., DIM)).child(t("Check")).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.acc.menu = false;
                    this.acc_check(id_check.clone(), cx);
                },
            )))
            .child(menu_item("am-name").child(icon("copy", 15., DIM)).child(t("Copy name")).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.acc.menu = false;
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(name_copy.clone()));
                    this.toast(tr("Name copied").into_owned());
                    cx.notify();
                },
            )))
            .when_some(uuid, |d, uuid| {
                d.child(menu_item("am-uuid").child(icon("copy", 15., DIM)).child(t("Copy UUID")).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.acc.menu = false;
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(uuid.clone()));
                        this.toast(tr("UUID copied").into_owned());
                        cx.notify();
                    },
                )))
            })
            .child(
                menu_item("am-remove")
                    .text_color(rgb(BAD))
                    .child(icon("trash-2", 15., BAD))
                    .child(t("Remove"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.acc.menu = false;
                        this.ask_sign_out(id_remove.clone(), &name_remove);
                        cx.notify();
                    })),
            )
    }

    // ---------- adding ----------

    fn add_field(
        &mut self,
        id: &'static str,
        which: fn(&mut Launcher) -> &mut Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        self.input(id, which, None, |_, _| {}, |this, cx| this.acc_add(cx), window, cx).bg(rgb(BG())).into_any_element()
    }

    pub fn add_account_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.acc.add.unwrap_or(AddKind::Microsoft);
        let body = match kind {
            AddKind::Microsoft => div()
                .child(note(t("Opens Microsoft's page in your browser. The password never passes through Mors.")))
                .into_any_element(),
            AddKind::Token => div()
                .child(labelled(
                    t("Token or cookie file"),
                    self.add_field("add-token", |l| &mut l.acc.token, window, cx),
                ))
                .child(note(t("Paste an access or refresh token, or drop a Microsoft cookie .txt file here.")))
                .into_any_element(),
            AddKind::Offline => div()
                .child(labelled(t("Name"), self.add_field("add-name", |l| &mut l.acc.name, window, cx)))
                .child(note(t("For servers that do not check accounts.")))
                .into_any_element(),
        };
        let word = if self.acc.adding {
            t("Adding…")
        } else if kind == AddKind::Microsoft {
            t("Sign in with Microsoft")
        } else {
            t("Add")
        };
        let seg = pages::seg().w_full().children(AddKind::ALL.iter().map(|&k| {
            pages::seg_item(format!("ak-{k:?}"), t(k.label()), k == kind).flex_1().flex().justify_center().on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if k != AddKind::Token {
                        this.acc.token.text.clear();
                    }
                    this.acc.add = Some(k);
                    this.acc.error = None;
                    cx.notify();
                }),
            )
        }));
        let sheet =
            super::sheet(500.)
                .relative()
                .occlude()
                .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                    this.acc_cookie_drop(paths.paths().to_vec(), cx)
                }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(text(20., INK).font_weight(FontWeight::SEMIBOLD).child(t("Add account")))
                        .child(div().flex_1())
                        .child(tip(icon_button("add-close", "x", 30.), t("Close · Esc")).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.acc.add = None;
                                this.acc.token.text.clear();
                                cx.notify();
                            },
                        ))),
                )
                .child(seg)
                .child(body)
                .when_some(self.acc.error.clone(), |d, e| d.child(text(13., BAD).child(e)))
                .child(
                    pages::main_button("add-ok", word)
                        .h(px(40.))
                        .w_full()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.acc_add(cx))),
                );
        div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(sheet)
    }

    /// The sheet's button: starts what the chosen kind needs.
    fn acc_add(&mut self, cx: &mut Context<Self>) {
        if self.acc.adding {
            return;
        }
        let kind = self.acc.add.unwrap_or(AddKind::Microsoft);
        self.acc.error = None;
        let home = self.home.clone();
        match kind {
            AddKind::Microsoft => {
                self.acc.add = None;
                self.sign_in(cx);
            }
            AddKind::Offline => {
                let name = self.acc.name.text.trim().to_owned();
                if !(3..=16).contains(&name.chars().count())
                    || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    self.acc.error = Some(tr("A name is 3 to 16 letters, digits or _.").into_owned());
                    return;
                }
                let account = Account {
                    id: format!("offline:{}", name.to_ascii_lowercase()),
                    name,
                    uuid: None,
                    kind: AccountKind::Offline,
                    expires: None,
                    ended: false,
                    proxy: None,
                };
                match net::shared().add_account(account.clone(), None) {
                    Ok(()) => self.acc_added(account, cx),
                    Err(e) => self.acc.error = Some(tr(&e).into_owned()),
                }
            }
            AddKind::Token => {
                let token = std::mem::take(&mut self.acc.token.text);
                if token.trim().is_empty() {
                    self.acc.error = Some(tr("Paste a token or drop a cookie file first.").into_owned());
                    return;
                }
                self.acc.adding = true;
                cx.spawn(async move |this, cx| {
                    let r = cx.background_executor().spawn(async move { broker::add_token(&home, &token) }).await;
                    let _ = this.update(cx, |this, cx| {
                        this.acc.adding = false;
                        match r {
                            Ok(account) => this.acc_added(account, cx),
                            Err(e) => this.acc.error = Some(tr(&String::from(e)).into_owned()),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        }
    }

    /// An account came in: it is current when none was, the sheet closes, the list shows it.
    fn acc_added(&mut self, account: Account, cx: &mut Context<Self>) {
        let id = account.id.clone();
        let token = matches!(&account.kind, AccountKind::Access | AccountKind::Refresh { .. });
        let _ = net::shared().edit_accounts(|all| match token {
            true => all.current = Some(id.clone()),
            false if all.current.as_ref().is_none_or(|c| !all.list.iter().any(|a| a.id == *c)) => {
                all.current = Some(id.clone())
            }
            false => {}
        });
        self.acc.add = None;
        self.acc.token.text.clear();
        self.acc.name.text.clear();
        self.acc.sel = Some(account.id.clone());
        self.toast(trf("{name} added", &[("name", &account.name)]));
        self.reload_shared(cx);
    }

    fn acc_cookie_drop(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(path) = paths.first() else { return };
        if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("txt")) {
            self.acc.error = Some(tr("Drop a Microsoft cookie .txt file here.").into_owned());
            cx.notify();
            return;
        }
        let result =
            fs::metadata(path).map_err(|_| tr("The cookie file could not be opened.").into_owned()).and_then(|meta| {
                if meta.len() <= 64 * 1024 {
                    fs::read_to_string(path).map_err(|_| tr("The cookie file is not UTF-8 text.").into_owned())
                } else {
                    Err(tr("The cookie file is too large.").into_owned())
                }
            });
        match result {
            Ok(text) => {
                self.acc.add = Some(AddKind::Token);
                self.acc.token.text = text;
                self.acc.error = None;
            }
            Err(error) => self.acc.error = Some(error),
        }
        cx.notify();
    }

    /// Accounts opens when something asks for an account (Play with none, a sign-in that is over).
    pub fn show_accounts(&mut self) {
        self.settings_open = false;
        self.menu = Menu::None;
        self.set_page(Page::Accounts);
    }
}

#[allow(dead_code)]
fn _keep(_: &str) -> String {
    plain("")
}
