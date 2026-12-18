//! The Wardrobe and the Shop: the account's player in 3D wearing what it wears (drag to turn it,
//! a card under the pointer tries its item on), a row per part of the body with what is on it
//! and what the account owns for it, and the Shop. Horizon's cosmetics code draws the player.

use super::{Launcher, t, theme::*};
use gpui::{
    ClickEvent, Context, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, RenderImage,
    SharedString, div, img, prelude::*, px, rgb,
};
use horizon_cosmetics::preview::Camera;
use mors_core::share::AccountKind;
use mors_launcher::{
    cli::Cli,
    cosmetics::{self, Catalogue, Entry, Me, Session},
    game,
    i18n::{self, tr},
    skins,
};
use std::{collections::HashMap, sync::Arc};

/// The player's view, in points.
const VIEW_W: f32 = 300.;
const VIEW_H: f32 = 400.;

/// The parts of the body, as Horizon's Wardrobe lists them.
const SLOTS: [(&str, &str, &str); 8] = [
    ("head", "Head", "Hats, helmets, crowns"),
    ("back", "Back", "Capes, wings, backpacks"),
    ("torso", "Shirt", "On the body and the arms"),
    ("shoulder", "Shoulder pet", "Sits on the shoulder"),
    ("companion", "Companion", "Follows you around"),
    ("trail", "Trail", "Left behind as you move"),
    ("aura", "Aura", "Around you"),
    ("name_tag", "Name tag", "Under your name"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WardrobeTab {
    Wardrobe,
    Shop,
}

pub struct WardrobeState {
    pub tab: WardrobeTab,
    pub for_uuid: Option<String>,
    pub session: Option<Session>,
    pub me: Option<Me>,
    pub catalogue: Option<Catalogue>,
    pub skin: Option<(Arc<horizon_cosmetics::Texture>, bool)>,
    pub models: HashMap<String, Arc<horizon_cosmetics::Item>>,
    pub loading_models: std::collections::HashSet<String>,
    pub camera: Camera,
    pub drag: Option<gpui::Point<gpui::Pixels>>,
    /// The slot whose choices are open.
    pub open_slot: Option<&'static str>,
    /// A card under the pointer: its item tried on.
    pub trying: Option<(String, String)>,
    pub picture: Option<Arc<RenderImage>>,
    pub old_pictures: Vec<Arc<RenderImage>>,
    /// What the picture shows (to draw again only on a change).
    pub drawn: Option<String>,
    pub loading: bool,
    /// The skin's own fetch is over (found or not).
    pub skin_done: bool,
    pub error: Option<String>,
}

impl Default for WardrobeState {
    fn default() -> Self {
        WardrobeState {
            tab: WardrobeTab::Wardrobe,
            for_uuid: None,
            session: None,
            me: None,
            catalogue: None,
            skin: None,
            models: HashMap::new(),
            loading_models: Default::default(),
            camera: Camera::HOME,
            drag: None,
            open_slot: None,
            trying: None,
            picture: None,
            old_pictures: Vec::new(),
            drawn: None,
            loading: false,
            skin_done: false,
            error: None,
        }
    }
}

fn lang() -> &'static str {
    if i18n::is_ru() { "ru_ru" } else { "en_us" }
}

impl Launcher {
    /// The Microsoft account the Wardrobe is for: the current one of the shared list when it is
    /// Microsoft, else none (a name or a token has no cosmetics); with no list, the program's choice.
    pub fn wardrobe_account(&self) -> Option<mors_launcher::cli::Account> {
        match self.shared_current() {
            Some(a) if a.kind != AccountKind::Microsoft => None,
            Some(a) => mors_launcher::accounts::in_program(&self.accounts, a)
                .cloned()
                .or_else(|| self.current_account().cloned()),
            None => self.current_account().cloned(),
        }
    }

    /// The current account when it is no Microsoft one: its name and skin are shown, no cosmetics.
    fn wardrobe_other(&self) -> Option<mors_core::share::Account> {
        self.shared_current().filter(|a| a.kind != AccountKind::Microsoft).cloned()
    }

    /// Brings the skin of an account without cosmetics: its own, else the game's default one.
    fn wardrobe_load_other(&mut self, a: &mors_core::share::Account, cx: &mut Context<Self>) {
        let key = format!("other:{}", a.id);
        if self.wardrobe.for_uuid.as_deref() == Some(key.as_str()) {
            return;
        }
        let w = &mut self.wardrobe;
        (w.for_uuid, w.skin, w.me, w.session, w.picture, w.drawn, w.skin_done, w.error) =
            (Some(key.clone()), None, None, None, None, None, false, None);
        let who = a
            .uuid
            .as_ref()
            .map(|u| mors_launcher::accounts::plain(u))
            .filter(|u| u.len() == 32)
            .unwrap_or_else(|| a.name.clone());
        let home = self.home.clone();
        cx.spawn(async move |this, cx| {
            let skin = cx
                .background_executor()
                .spawn(async move {
                    let bytes = skins::who(&who).map(|_| skins::content(&home, &who)).ok()?;
                    (bytes.len() == 1 + skins::SIZE).then(|| {
                        (
                            Arc::new(horizon_cosmetics::Texture { width: 64, height: 64, rgba: bytes[1..].to_vec() }),
                            bytes[0] == 1,
                        )
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.wardrobe.for_uuid.as_deref() == Some(key.as_str()) {
                    this.wardrobe.skin = skin;
                    this.wardrobe.skin_done = true;
                    this.wardrobe.drawn = None;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Signs in to Horizon's cosmetics service and brings the catalogue, the skin and the worn
    /// items' models. Starts as soon as the account is known (not when the page first opens): the
    /// account's game session alone takes Horizon's program some 3-4 s. The catalogue and the skin
    /// come meanwhile, on threads of their own.
    pub fn wardrobe_load(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.wardrobe_account() else { return };
        let Some(c) = self.home.load().cli.filter(|c| c.present()) else { return };
        let cli = Cli::new(c.program, &self.home);
        let cache = self.home.root.join("heads");
        let models = self.home.root.join("cosmetics");
        if self.wardrobe.for_uuid.as_deref() != Some(account.uuid.as_str()) {
            let w = &mut self.wardrobe;
            (w.skin, w.me, w.session, w.picture, w.drawn) = (None, None, None, None, None);
        }
        self.wardrobe.for_uuid = Some(account.uuid.clone());
        self.wardrobe.loading = true;
        self.wardrobe.skin_done = false;
        self.wardrobe.error = None;
        // The skin first, as Horizon's launcher does: the one kept from last time at once, then a
        // fresh one; the cosmetics follow when the sign-in is done.
        let skin_cache = cache.clone();
        let skin_uuid = account.uuid.clone();
        cx.spawn(async move |this, cx| {
            let kept_cache = skin_cache.clone();
            let kept_uuid = skin_uuid.clone();
            let kept = cx
                .background_executor()
                .spawn(async move {
                    let slim = game::skin_slim(&kept_cache, &kept_uuid);
                    game::skin_kept(&kept_cache, &kept_uuid)
                        .and_then(|s| cosmetics::skin_texture(&s))
                        .map(|s| (Arc::new(s), slim))
                })
                .await;
            if kept.is_some() {
                let _ = this.update(cx, |this, cx| {
                    if this.wardrobe.skin.is_none() {
                        this.wardrobe.skin = kept;
                        this.wardrobe.drawn = None;
                        cx.notify();
                    }
                });
            }
            let fresh = cx
                .background_executor()
                .spawn(async move {
                    let slim = game::skin_slim(&skin_cache, &skin_uuid);
                    let skin = game::skin(&skin_cache, &skin_uuid).and_then(|s| cosmetics::skin_texture(&s));
                    let slim = slim || game::skin_slim(&skin_cache, &skin_uuid);
                    skin.map(|s| (Arc::new(s), slim))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if fresh.is_some() {
                    this.wardrobe.skin = fresh;
                    this.wardrobe.drawn = None;
                }
                this.wardrobe.skin_done = true;
                cx.notify();
            });
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let (catalogue, signed, worn) = cx
                .background_executor()
                .spawn(async move {
                    std::thread::scope(|scope| {
                        let catalogue = scope.spawn(cosmetics::catalogue);
                        let signed = cli
                            .game_session(&account.uuid)
                            .and_then(|g| cosmetics::sign_in(&g.name, &g.uuid, &g.access_token))
                            .and_then(|s| cosmetics::me(&s).map(|me| (s, me)));
                        let catalogue = catalogue.join().unwrap_or_else(|_| Err("The catalogue did not read.".into()));
                        // What the account wears, at once: the first picture shows it dressed.
                        let mut worn = Vec::new();
                        if let (Ok(cat), Ok((_, me))) = (&catalogue, &signed) {
                            let wanted: Vec<_> = me
                                .equipped
                                .values()
                                .filter_map(|id| cat.items.iter().find(|e| &e.id == id))
                                .cloned()
                                .collect();
                            let got: Vec<_> = wanted
                                .iter()
                                .map(|e| {
                                    let models = models.clone();
                                    let e = e.clone();
                                    scope.spawn(move || {
                                        cosmetics::item(&models, &e).ok().map(|m| (e.id.clone(), Arc::new(m)))
                                    })
                                })
                                .collect();
                            worn = got.into_iter().filter_map(|h| h.join().ok().flatten()).collect();
                        }
                        (catalogue, signed, worn)
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let w = &mut this.wardrobe;
                w.loading = false;
                w.drawn = None;
                w.models.extend(worn);
                match catalogue {
                    Ok(c) => w.catalogue = Some(c),
                    Err(e) => w.error = Some(e),
                }
                match signed {
                    Ok((s, me)) => {
                        w.session = Some(s);
                        w.me = Some(me);
                    }
                    Err(e) => w.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A change to the outfit, then the account's answer.
    fn wardrobe_do(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce(&Session) -> Result<Me, String> + Send + 'static,
    ) {
        let Some(s) = self.wardrobe.session.clone() else { return };
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { job(&s) }).await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(me) => this.wardrobe.me = Some(me),
                    Err(e) => this.toast(tr(&e).into_owned()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// An item's model, once it is here (asked for the first time it is wanted).
    fn model(&mut self, e: &Entry, cx: &mut Context<Self>) -> Option<Arc<horizon_cosmetics::Item>> {
        if let Some(m) = self.wardrobe.models.get(&e.id) {
            return Some(m.clone());
        }
        if !self.wardrobe.loading_models.insert(e.id.clone()) {
            return None;
        }
        let cache = self.home.root.join("cosmetics");
        let entry = e.clone();
        cx.spawn(async move |this, cx| {
            let id = entry.id.clone();
            let r = cx.background_executor().spawn(async move { cosmetics::item(&cache, &entry) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(item) = r {
                    this.wardrobe.models.insert(id, Arc::new(item));
                    this.wardrobe.drawn = None;
                }
                cx.notify();
            });
        })
        .detach();
        None
    }

    /// What the player wears in the view: each slot's item, the tried one in its slot.
    fn outfit(&mut self, cx: &mut Context<Self>) -> (Vec<Arc<horizon_cosmetics::Item>>, String) {
        let (Some(cat), Some(me)) = (self.wardrobe.catalogue.clone(), self.wardrobe.me.clone()) else {
            return (Vec::new(), String::new());
        };
        let mut worn = me.equipped.clone();
        if let Some((slot, id)) = self.wardrobe.trying.clone() {
            worn.insert(slot, id);
        }
        let mut items = Vec::new();
        let mut key = String::new();
        for (slot, id) in worn {
            if slot == "name_tag" || slot == "emote" {
                continue;
            }
            if let Some(e) = cat.items.iter().find(|e| e.id == id) {
                if let Some(m) = self.model(e, cx) {
                    key.push_str(&id);
                    key.push(',');
                    items.push(m);
                }
            }
        }
        (items, key)
    }

    /// Draws the player again when what it shows changed.
    fn wardrobe_picture(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        for old in self.wardrobe.old_pictures.drain(..) {
            let _ = window.drop_image(old);
        }
        let (skin, slim) = self.wardrobe.skin.clone()?;
        let (items, key) = self.outfit(cx);
        let c = self.wardrobe.camera;
        let scale = window.scale_factor();
        let key = format!("{key}|{:.1},{:.1},{:.2}|{scale}", c.yaw, c.pitch, c.zoom);
        if self.wardrobe.drawn.as_deref() != Some(key.as_str()) || self.wardrobe.picture.is_none() {
            let (w, h) = ((VIEW_W * scale) as u32, (VIEW_H * scale) as u32);
            let bgra = cosmetics::render(&skin, slim, &items, &c, w, h);
            let frame = image::Frame::new(image::RgbaImage::from_raw(w, h, bgra)?);
            let picture = Arc::new(RenderImage::new(vec![frame]));
            if let Some(old) = self.wardrobe.picture.replace(picture) {
                self.wardrobe.old_pictures.push(old);
            }
            self.wardrobe.drawn = Some(key);
        }
        self.wardrobe.picture.clone()
    }

    pub fn wardrobe_page(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let other = self.wardrobe_other();
        let uuid = self.wardrobe_account().map(|a| a.uuid.clone());
        // Loaded at start; again for another account, or once the service's session has run out.
        let stale = self.wardrobe.session.as_ref().is_some_and(|s| !s.live());
        if let Some(a) = &other {
            self.wardrobe_load_other(a, cx);
        } else if uuid.is_some() && (self.wardrobe.for_uuid != uuid || stale) && !self.wardrobe.loading {
            self.wardrobe_load(cx);
        }
        let name = other
            .as_ref()
            .map(|a| a.name.clone())
            .or_else(|| self.wardrobe_account().map(|a| a.name.clone()))
            .unwrap_or_default();
        let visible = self.wardrobe.me.as_ref().map(|m| m.visible).unwrap_or(true);
        let picture = self.wardrobe_picture(window, cx);
        let dragging = self.wardrobe.drag.is_some();
        let view = div()
            .id("w-view")
            .w(px(VIEW_W))
            .h(px(VIEW_H))
            .when(dragging, |d| d.cursor_grabbing())
            .when(!dragging, |d| d.cursor_grab())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.wardrobe.drag = Some(ev.position);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                let Some(from) = this.wardrobe.drag else { return };
                if ev.pressed_button != Some(MouseButton::Left) {
                    this.wardrobe.drag = None;
                    return;
                }
                let (dx, dy) = (f32::from(ev.position.x - from.x), f32::from(ev.position.y - from.y));
                this.wardrobe.camera = this.wardrobe.camera.dragged(dx, dy);
                this.wardrobe.drag = Some(ev.position);
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    this.wardrobe.drag = None;
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|this, ev: &gpui::ScrollEvent, _, cx| {
                let steps = match ev.delta {
                    gpui::ScrollDelta::Lines(p) => p.y,
                    gpui::ScrollDelta::Pixels(p) => f32::from(p.y) / 40.,
                };
                this.wardrobe.camera = this.wardrobe.camera.zoomed(steps);
                cx.notify();
            }))
            .child(match picture {
                Some(p) => img(p).w(px(VIEW_W)).h(px(VIEW_H)).into_any_element(),
                None => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(text(12.5, FAINT).child(if self.wardrobe.skin_done {
                        t("No skin to show.")
                    } else {
                        t("Your skin is on its way…")
                    }))
                    .into_any_element(),
            });
        let stage = div()
            .w(px(VIEW_W + 28.))
            .flex_none()
            .my(px(18.))
            .ml(px(28.))
            .rounded(px(16.))
            .bg(rgb(S1()))
            .flex()
            .flex_col()
            .items_center()
            .pt(px(6.))
            .pb(px(16.))
            .gap(px(10.))
            .relative()
            .child(
                tip(icon_button("w-home", "refresh-cw", 30.), t("Turn back"))
                    .absolute()
                    .top(px(10.))
                    .right(px(10.))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.wardrobe.camera = Camera::HOME;
                        cx.notify();
                    })),
            )
            .child(view)
            .child(text(15., INK).font_weight(FontWeight::MEDIUM).child(name))
            .child(text(11.5, FAINT).child(t("Drag to turn · scroll to come closer")))
            .when(self.wardrobe.me.is_some(), |d| {
                d.child(
                    div()
                        .pt(px(4.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(switch("w-visible", visible).on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.wardrobe_do(cx, move |s| cosmetics::set_visible(s, !visible));
                            },
                        )))
                        .child(text(12.5, DIM).child(t("Others see my cosmetics"))),
                )
            });
        let tabs = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(
                tab("w-wardrobe", t("Wardrobe"), self.wardrobe.tab == WardrobeTab::Wardrobe)
                    .child(icon("shirt", 14., DIM))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.wardrobe.tab = WardrobeTab::Wardrobe;
                        cx.notify();
                    })),
            )
            .child(
                tab("w-shop", t("Shop"), self.wardrobe.tab == WardrobeTab::Shop)
                    .child(icon("sparkles", 14., DIM))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.wardrobe.tab = WardrobeTab::Shop;
                        cx.notify();
                    })),
            )
            .child(div().flex_1())
            .child(tip(icon_button("w-refresh", "refresh-cw", 32.), t("Refresh")).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.wardrobe.for_uuid = None;
                    cx.notify();
                },
            )));
        let body = match self.wardrobe.tab {
            WardrobeTab::Wardrobe => self.wardrobe_slots(cx).into_any_element(),
            WardrobeTab::Shop => self.shop_view(cx).into_any_element(),
        };
        div().size_full().flex().child(stage).child(
            div()
                .flex_1()
                .min_w(px(0.))
                .pl(px(24.))
                .pr(px(36.))
                .pt(px(22.))
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(tabs)
                .child(div().id("w-body").flex_1().min_h(px(0.)).overflow_y_scroll().pb(px(24.)).child(body)),
        )
    }

    /// Before anything can be shown: no account, still loading, or a failure.
    /// Before anything can be shown: no account, still loading, or a failure, as a big state in
    /// the middle (as the Library's empty worlds and servers).
    fn wardrobe_blocked(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let big = |el: gpui::Div| {
            div().size_full().min_h(px(420.)).flex().items_center().justify_center().child(el).into_any_element()
        };
        if let Some(a) = self.wardrobe_other() {
            return Some(big(super::mods::empty_state(
                "user",
                t("Cosmetics need a Microsoft account"),
                i18n::trf(
                    "{name} plays without one. Choose a Microsoft account to wear cosmetics.",
                    &[("name", &a.name)],
                )
                .into(),
            )));
        }
        if self.wardrobe_account().is_none() {
            return Some(big(super::mods::empty_state(
                "user",
                t("Sign in first"),
                t("Cosmetics belong to your Microsoft account: add it from the account menu at the top right."),
            )));
        }
        if self.wardrobe.loading {
            return Some(big(super::mods::empty_state(
                "shirt",
                t("Opening your Wardrobe…"),
                t("Signing in to Horizon's cosmetics with your Microsoft account. It takes a few seconds."),
            )
            .child(div().pt(px(6.)).child(super::play::morse_dots()))));
        }
        if self.wardrobe.catalogue.is_none() || self.wardrobe.me.is_none() {
            let why = self
                .wardrobe
                .error
                .clone()
                .map(|e| tr(&e).into_owned())
                .unwrap_or_else(|| tr("Something went wrong.").into_owned());
            return Some(big(super::mods::empty_state("info", t("The Wardrobe didn't open"), why.into()).child(
                div().pt(px(8.)).child(button("w-retry", t("Try again")).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.wardrobe_load(cx);
                        cx.notify();
                    },
                ))),
            )));
        }
        None
    }

    fn wardrobe_slots(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        if let Some(b) = self.wardrobe_blocked(cx) {
            return b;
        }
        let cat = self.wardrobe.catalogue.clone().unwrap_or_default();
        let me = self.wardrobe.me.clone().unwrap_or_default();
        let mut col = div().flex().flex_col().gap(px(4.));
        if let Some(e) = &self.wardrobe.error {
            col = col.child(text(12.5, BAD).pb(px(6.)).child(tr(e).into_owned()));
        }
        if me.claim.here() {
            col = col.child(
                div()
                    .mb(px(8.))
                    .p(px(14.))
                    .rounded(px(12.))
                    .bg(dim_rgba(ACCENT, 0x18))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(icon("sparkles", 16., ACCENT))
                    .child(text(13., INK).flex_1().child(t("The founder set is free for you.")))
                    .child(button("w-claim", t("Take it")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.wardrobe_do(cx, cosmetics::claim);
                    }))),
            );
        }
        for (slot, label, note) in SLOTS {
            let owned: Vec<Entry> =
                cat.items.iter().filter(|e| e.slot == slot && me.owned.contains(&e.id)).cloned().collect();
            let worn = me.equipped.get(slot).and_then(|id| cat.items.iter().find(|e| &e.id == id)).cloned();
            let open = self.wardrobe.open_slot == Some(slot);
            let worn_name: SharedString = match &worn {
                Some(e) => e.name(lang()).to_owned().into(),
                None => t("Nothing"),
            };
            let mut row = div().flex().flex_col().rounded(px(12.)).when(open, |d| d.bg(rgb(S1())));
            row = row.child(
                div()
                    .id(gpui::ElementId::Name(format!("slot-{slot}").into()))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .px(px(14.))
                    .py(px(11.))
                    .rounded(px(12.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(S1())))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child(t(label)))
                            .child(text(12., FAINT).child(t(note))),
                    )
                    .child(text(13., if worn.is_some() { ACCENT } else { DIM }).child(worn_name))
                    .child(
                        text(12., FAINT)
                            .w(px(70.))
                            .text_right()
                            .child(i18n::trf("{n} owned", &[("n", &owned.len().to_string())])),
                    )
                    .child(icon(if open { "chevron-down" } else { "chevron-right" }, 14., FAINT))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.wardrobe.open_slot = if this.wardrobe.open_slot == Some(slot) { None } else { Some(slot) };
                        cx.notify();
                    })),
            );
            if open {
                let mut cards =
                    owned.into_iter().map(|e| self.cosmetic_card(e, &me, cx).into_any_element()).collect::<Vec<_>>();
                let any_worn = worn.is_some();
                cards.insert(
                    0,
                    div()
                        .id(gpui::ElementId::Name(format!("off-{slot}").into()))
                        .rounded(px(12.))
                        .bg(rgb(if any_worn { S2() } else { S3() }))
                        .p(px(14.))
                        .min_h(px(96.))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .items_center()
                        .gap(px(6.))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(S3())))
                        .child(icon("x", 18., DIM))
                        .child(text(12.5, DIM).child(t("Nothing")))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.wardrobe_do(cx, move |s| cosmetics::equip(s, slot, None));
                        }))
                        .into_any_element(),
                );
                row = row.child(
                    div()
                        .px(px(14.))
                        .pb(px(14.))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(div().grid().grid_cols(3).gap(px(8.)).children(cards))
                        .child(
                            div().flex().child(
                                link(format!("more-{slot}"), t("Get more in the Shop"))
                                    .child(icon("arrow-up-right", 13., DIM))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.wardrobe.tab = WardrobeTab::Shop;
                                        cx.notify();
                                    })),
                            ),
                        ),
                );
            }
            col = col.child(row);
        }
        col.into_any_element()
    }

    fn cosmetic_card(&mut self, e: Entry, me: &Me, cx: &mut Context<Self>) -> impl IntoElement {
        let worn = me.equipped.get(&e.slot) == Some(&e.id);
        let (slot, id, slot2, id2) = (e.slot.clone(), e.id.clone(), e.slot.clone(), e.id.clone());
        let line: Option<SharedString> = e.line(lang()).map(|l| l.to_owned().into());
        div()
            .id(gpui::ElementId::Name(format!("card-{}", e.id).into()))
            .rounded(px(12.))
            .bg(rgb(if worn { S3() } else { S2() }))
            .p(px(14.))
            .min_h(px(96.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(S3())))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let now = hovered.then(|| (slot2.clone(), id2.clone()));
                if this.wardrobe.trying != now {
                    this.wardrobe.trying = now;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(text(13., INK).font_weight(FontWeight::MEDIUM).flex_1().child(e.name(lang()).to_owned()))
                    .when(worn, |d| d.child(icon("check", 14., ACCENT))),
            )
            .when_some(line, |d, l| d.child(text(11.5, FAINT).line_clamp(3).child(l)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let (slot, id) = (slot.clone(), id.clone());
                this.wardrobe.trying = None;
                if worn {
                    this.wardrobe_do(cx, move |s| cosmetics::equip(s, &slot, None));
                } else {
                    this.wardrobe_do(cx, move |s| cosmetics::equip(s, &slot, Some(&id)));
                }
            }))
    }

    fn shop_view(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        if let Some(b) = self.wardrobe_blocked(cx) {
            return b;
        }
        let cat = self.wardrobe.catalogue.clone().unwrap_or_default();
        let me = self.wardrobe.me.clone().unwrap_or_default();
        let items: Vec<Entry> = cat.items.iter().filter(|e| e.for_sale()).cloned().collect();
        let mut col = div().flex().flex_col().gap(px(14.));
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(text(12.5, if cat.sales { DIM } else { WARN }).flex_1().child(if cat.sales {
                    t("Paid on Horizon's website; what you buy shows here and in the game.")
                } else {
                    t("Horizon's shop isn't selling right now: these are the prices it will have.")
                }))
                .child(
                    icon_text_button("shop-site", "external-link", t("Open the shop"))
                        .on_click(|_: &ClickEvent, _, cx| cx.open_url(cosmetics::SHOP_URL)),
                ),
        );
        if items.is_empty() {
            return col.child(text(13., FAINT).child(t("Nothing is on sale right now."))).into_any_element();
        }
        let cards = items
            .into_iter()
            .map(|e| {
                let owned = me.owned.contains(&e.id);
                let (slot, id) = (e.slot.clone(), e.id.clone());
                let slot_name =
                    SLOTS.iter().find(|s| s.0 == e.slot).map(|s| t(s.1)).unwrap_or_else(|| e.slot.clone().into());
                div()
                    .id(gpui::ElementId::Name(format!("shop-{}", e.id).into()))
                    .rounded(px(12.))
                    .bg(rgb(S1()))
                    .p(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .hover(|s| s.bg(rgb(S2())))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        let now = hovered.then(|| (slot.clone(), id.clone()));
                        if this.wardrobe.trying != now {
                            this.wardrobe.trying = now;
                            cx.notify();
                        }
                    }))
                    .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child(e.name(lang()).to_owned()))
                    .child(text(11.5, DIM).child(slot_name))
                    .when_some(e.line(lang()).map(|l| l.to_owned()), |d, l| {
                        d.child(text(11.5, FAINT).line_clamp(3).child(l))
                    })
                    .child(div().flex_1())
                    .child(div().flex().items_center().pt(px(4.)).child(if owned {
                        text(12.5, GOOD).child(t("Yours")).into_any_element()
                    } else {
                        button(format!("buy-{}", e.id), e.price().unwrap_or_else(|| tr("Buy").into_owned()))
                            .on_click(|_: &ClickEvent, _, cx| cx.open_url(cosmetics::SHOP_URL))
                            .into_any_element()
                    }))
            })
            .collect::<Vec<_>>();
        col.child(text(11.5, FAINT).child(t("Hover a card to try it on.")))
            .child(div().grid().grid_cols(3).gap(px(8.)).children(cards))
            .into_any_element()
    }
}
