//! The Wardrobe and the Shop: the account's figure, what it wears, what it owns, what is for sale.

use super::{t, theme::*, Launcher};
use gpui::{div, img, prelude::*, px, rgb, ClickEvent, Context, FontWeight, Image, ImageFormat, ObjectFit, SharedString};
use mors_launcher::{
    cli::Cli,
    cosmetics::{self, Catalogue, Entry, Me, Session},
    game,
    i18n::{self, tr},
};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WardrobeTab {
    Worn,
    Mine,
    Shop,
}

pub struct WardrobeState {
    pub tab: WardrobeTab,
    pub for_uuid: Option<String>,
    pub session: Option<Session>,
    pub me: Option<Me>,
    pub catalogue: Option<Catalogue>,
    pub figure: Option<Arc<Image>>,
    pub loading: bool,
    pub error: Option<String>,
}

impl Default for WardrobeState {
    fn default() -> Self {
        WardrobeState { tab: WardrobeTab::Worn, for_uuid: None, session: None, me: None, catalogue: None, figure: None, loading: false, error: None }
    }
}

fn lang() -> &'static str {
    if i18n::is_ru() {
        "ru_ru"
    } else {
        "en_us"
    }
}

impl Launcher {
    fn wardrobe_load(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.current_account().cloned() else { return };
        let Some(c) = self.home.load().cli.filter(|c| c.present()) else { return };
        let cli = Cli::new(c.program, &self.home);
        let cache = self.home.root.join("heads");
        self.wardrobe.for_uuid = Some(account.uuid.clone());
        self.wardrobe.loading = true;
        self.wardrobe.error = None;
        cx.spawn(async move |this, cx| {
            let (figure, catalogue, signed) = cx
                .background_executor()
                .spawn(async move {
                    let figure = game::skin(&cache, &account.uuid).and_then(|s| cosmetics::figure(&s).ok());
                    let catalogue = cosmetics::catalogue();
                    let signed = cli
                        .game_session(&account.uuid)
                        .and_then(|g| cosmetics::sign_in(&g.name, &g.uuid, &g.access_token))
                        .and_then(|s| cosmetics::me(&s).map(|me| (s, me)));
                    (figure, catalogue, signed)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let w = &mut this.wardrobe;
                w.loading = false;
                w.figure = figure.map(|b| Arc::new(Image::from_bytes(ImageFormat::Png, b)));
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
    fn wardrobe_do(&mut self, cx: &mut Context<Self>, job: impl FnOnce(&Session) -> Result<Me, String> + Send + 'static) {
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

    pub fn wardrobe_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let uuid = self.current_account().map(|a| a.uuid.clone());
        if uuid.is_some() && self.wardrobe.for_uuid != uuid && !self.wardrobe.loading {
            self.wardrobe_load(cx);
        }
        let name = self.current_account().map(|a| a.name.clone()).unwrap_or_default();
        let visible = self.wardrobe.me.as_ref().map(|m| m.visible).unwrap_or(true);
        let stage = div()
            .w(px(340.))
            .flex_none()
            .my(px(20.))
            .ml(px(32.))
            .rounded(px(16.))
            .bg(rgb(S1))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(18.))
            .child(match &self.wardrobe.figure {
                Some(f) => img(f.clone()).w(px(128.)).h(px(256.)).object_fit(ObjectFit::Contain).into_any_element(),
                None => div().w(px(128.)).h(px(256.)).rounded(px(8.)).bg(rgb(S2)).into_any_element(),
            })
            .child(text(15., INK).font_weight(FontWeight::MEDIUM).child(name))
            .when(self.wardrobe.me.is_some(), |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(switch("w-visible", visible).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.wardrobe_do(cx, move |s| cosmetics::set_visible(s, !visible));
                        })))
                        .child(text(12.5, DIM).child(t("Others see my cosmetics"))),
                )
            });
        let owned = self.wardrobe.me.as_ref().map(|m| m.owned.len()).unwrap_or(0);
        let tabs = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(tab("w-worn", t("Worn"), self.wardrobe.tab == WardrobeTab::Worn).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.wardrobe.tab = WardrobeTab::Worn;
                cx.notify();
            })))
            .child(tab("w-mine", format!("{} {owned}", tr("Mine")), self.wardrobe.tab == WardrobeTab::Mine).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.wardrobe.tab = WardrobeTab::Mine;
                    cx.notify();
                },
            )))
            .child(tab("w-shop", t("Shop"), self.wardrobe.tab == WardrobeTab::Shop).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.wardrobe.tab = WardrobeTab::Shop;
                cx.notify();
            })))
            .child(div().flex_1())
            .child(link("w-refresh", t("Refresh")).child(icon("refresh", 14., DIM)).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.wardrobe.for_uuid = None;
                cx.notify();
            })));
        div()
            .size_full()
            .flex()
            .child(stage)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .pl(px(28.))
                    .pr(px(48.))
                    .pt(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .child(tabs)
                    .child(div().id("w-body").flex_1().min_h(px(0.)).overflow_y_scroll().child(self.wardrobe_body(cx))),
            )
    }

    fn wardrobe_body(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        if self.current_account().is_none() {
            return text(13., DIM).child(t("Sign in to use cosmetics.")).into_any_element();
        }
        if self.wardrobe.loading {
            return text(13., DIM).child(t("Opening your Wardrobe…")).into_any_element();
        }
        let mut col = div().flex().flex_col().gap(px(14.));
        if let Some(e) = &self.wardrobe.error {
            col = col.child(text(12.5, BAD).child(tr(e).into_owned()));
        }
        let (Some(cat), me) = (self.wardrobe.catalogue.clone(), self.wardrobe.me.clone()) else {
            return col.into_any_element();
        };
        let me = me.unwrap_or_default();
        if me.claim.here() {
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(text(13., INK).child(t("The founder set is free for you.")))
                    .child(button("w-claim", t("Take it")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.wardrobe_do(cx, cosmetics::claim);
                    }))),
            );
        }
        let entries: Vec<Entry> = match self.wardrobe.tab {
            WardrobeTab::Worn => cat.items.iter().filter(|e| me.equipped.get(&e.slot) == Some(&e.id)).cloned().collect(),
            WardrobeTab::Mine => cat.items.iter().filter(|e| me.owned.contains(&e.id)).cloned().collect(),
            WardrobeTab::Shop => cat.items.iter().filter(|e| !e.prices.is_empty()).cloned().collect(),
        };
        if entries.is_empty() {
            let words = match self.wardrobe.tab {
                WardrobeTab::Worn => "Nothing worn. Put something on under Mine.",
                WardrobeTab::Mine => "You don't own any cosmetics yet. The Shop has them.",
                WardrobeTab::Shop => "Nothing is on sale right now.",
            };
            return col.child(text(13., FAINT).child(t(words))).into_any_element();
        }
        let cards = entries.into_iter().map(|e| self.cosmetic_card(e, &me, cx)).collect::<Vec<_>>();
        col.child(div().grid().grid_cols(3).gap(px(8.)).children(cards)).into_any_element()
    }

    fn cosmetic_card(&mut self, e: Entry, me: &Me, cx: &mut Context<Self>) -> impl IntoElement {
        let worn = me.equipped.get(&e.slot) == Some(&e.id);
        let owned = me.owned.contains(&e.id);
        let shop = self.wardrobe.tab == WardrobeTab::Shop;
        let (slot, id) = (e.slot.clone(), e.id.clone());
        let action: gpui::AnyElement = if shop {
            if owned {
                text(12.5, FAINT).child(t("Yours")).into_any_element()
            } else {
                button(format!("buy-{}", e.id), e.price().unwrap_or_else(|| tr("Buy").into_owned()))
                    .on_click(|_: &ClickEvent, _, cx| cx.open_url(cosmetics::SHOP_URL))
                    .into_any_element()
            }
        } else if worn {
            link(format!("off-{}", e.id), t("Take it off"))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let slot = slot.clone();
                    this.wardrobe_do(cx, move |s| cosmetics::equip(s, &slot, None));
                }))
                .into_any_element()
        } else {
            button(format!("on-{}", e.id), t("Put on"))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let (slot, id) = (slot.clone(), id.clone());
                    this.wardrobe_do(cx, move |s| cosmetics::equip(s, &slot, Some(&id)));
                }))
                .into_any_element()
        };
        let line: Option<SharedString> = e.line(lang()).map(|l| l.to_owned().into());
        div()
            .rounded(px(12.))
            .bg(rgb(if worn { S2 } else { S1 }))
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child(e.name(lang()).to_owned()))
                    .when(worn, |d| d.child(icon("check", 14., ACCENT))),
            )
            .child(text(12., DIM).child(slot_words(&e.slot)))
            .when_some(line, |d, l| d.child(text(12., FAINT).child(l)))
            .child(div().flex().pt(px(4.)).child(action))
    }
}

fn slot_words(slot: &str) -> SharedString {
    let key = match slot {
        "back" => "Back",
        "head" => "Head",
        "face" => "Face",
        "body" | "torso" => "Body",
        "pet" | "companion" => "Companion",
        "aura" => "Aura",
        "name_tag" => "Name tag",
        "emote" => "Emote",
        "trail" => "Trail",
        other => return other.to_owned().into(),
    };
    t(key)
}
