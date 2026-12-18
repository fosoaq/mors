//! The update as the player meets it: one, whatever it holds. A release brings the game and often
//! the launcher too; both come down by themselves (the launcher first, it is small), one share of
//! the whole says how far, and the only press ever needed is "Restart to update". The chip in the
//! window's bar says it on every page; its panel names the parts.

use super::{Launcher, Menu, Page, launcher_update::Act, play, t, theme::*};
use gpui::{ClickEvent, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, rgb};
use mors_launcher::{
    i18n::trf,
    selfupdate::{Phase, VERSION},
    sound,
};

/// The one thing the window's bar says about updates.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Chip {
    /// Coming down or going in, this far.
    Moving(Option<f32>),
    Failed,
    /// The launcher can't replace itself where it is.
    Stuck,
    /// Out, and the player starts updates by hand.
    Offered,
    /// The last step is the player's.
    Restart,
    /// Everything is down; it goes in once the game (or a running step) ends.
    Waits,
    /// Just updated: what changed is worth a look.
    Done,
}

/// The game's part of the update.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Game {
    None,
    Moving,
    Waits,
    Offered,
    Failed,
}

/// One chip for both parts: what moves, then what went wrong, then what the player can do.
fn chip(game: Game, launcher: Phase<'_>, restart_now: bool, share: Option<f32>, news: bool) -> Option<Chip> {
    let moving = game == Game::Moving || matches!(launcher, Phase::Downloading(_));
    Some(if moving {
        Chip::Moving(share)
    } else if game == Game::Failed || matches!(launcher, Phase::Failed(_)) {
        Chip::Failed
    } else if matches!(launcher, Phase::Blocked(_)) {
        Chip::Stuck
    } else if game == Game::Offered || matches!(launcher, Phase::Offered(_)) {
        Chip::Offered
    } else if matches!(launcher, Phase::Ready(_)) {
        if restart_now { Chip::Restart } else { Chip::Waits }
    } else if game == Game::Waits {
        Chip::Waits
    } else if news {
        Chip::Done
    } else {
        return None;
    })
}

impl Launcher {
    fn game_part(&self) -> Game {
        if self.updating.is_some() || self.applying.is_some() {
            return Game::Moving;
        }
        let s = self.situation();
        if s.pending.is_none() || (s.removed && !s.asked) {
            Game::None
        } else if s.failed {
            Game::Failed
        } else if self.offers_update() {
            Game::Offered
        } else if s.waiting == s.pending {
            Game::Waits
        } else if self.launcher_downloading() || self.answered {
            // Next in line, or about to start.
            Game::Moving
        } else {
            Game::None
        }
    }

    /// How much of the whole update has come: the launcher's and the game's bytes together.
    fn update_share(&self) -> Option<f32> {
        let game = match self.game_part() {
            Game::Moving => match &self.updating {
                Some(u) if u.total > 0 => (u.done, u.total),
                Some(_) => (0, self.newest_size),
                None if self.applying.is_some() => (self.newest_size, self.newest_size),
                None => (0, self.newest_size),
            },
            Game::Waits => (self.newest_size, self.newest_size),
            _ => (0, 0),
        };
        let launcher = self.launcher_bytes().unwrap_or_default();
        let (done, all) = (game.0 + launcher.0, game.1 + launcher.1);
        (all > 0).then(|| (done as f32 / all as f32).min(1.))
    }

    pub fn update_chip(&self) -> Option<Chip> {
        let news = self.settings.launcher_news.is_some() || self.settings.updated_to.is_some();
        chip(self.game_part(), self.own_phase(), self.launcher_restart_wait().is_none(), self.update_share(), news)
    }

    /// The sound of an update that came out while the launcher was open and has nothing left to
    /// wait for. Never over a game, and never for what the start itself found: the player is
    /// looking at the window then.
    pub fn update_sound(&mut self) {
        if self.playing || self.starting {
            self.update_fresh = false;
        }
        let settled = matches!(self.update_chip(), Some(Chip::Restart | Chip::Offered | Chip::Done));
        if self.update_fresh && settled {
            self.update_fresh = false;
            if self.settings.update_sound {
                sound::update_ready(&self.home);
            }
        }
    }

    /// The Update button: both parts.
    fn update_everything(&mut self, cx: &mut Context<Self>) {
        if matches!(self.own_phase(), Phase::Offered(_)) {
            self.launcher_act(Act::Download, cx);
        }
        if self.offers_update() {
            self.ask_update(cx);
        }
    }

    /// Opens the launcher's own changes on the Versions page (None: this version's).
    pub fn open_launcher_notes(&mut self, version: Option<String>) {
        self.launcher_notes = true;
        self.launcher_selected = version;
        self.settings_open = false;
        self.read_launcher_news();
        self.set_page(Page::Versions);
    }

    /// The panel closed: its news has been seen.
    pub fn close_update_panel(&mut self) {
        if self.menu == Menu::Update {
            self.menu = Menu::None;
            self.read_launcher_news();
            if self.settings.updated_to.take().is_some() {
                self.save_settings();
            }
        }
    }

    /// The chip in the window's bar, its panel under it. `right`: the panel's right edge is the chip's.
    pub fn update_chip_view(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let open = self.menu == Menu::Update;
        // The panel stays while it is read, also when its news just went.
        let chip = self.update_chip().or(open.then_some(Chip::Done))?;
        let (name, color, label): (&'static str, u32, SharedString) = match chip {
            Chip::Moving(Some(share)) => {
                ("download", ACCENT, trf("Updating · {n}%", &[("n", &format!("{:.0}", (share * 100.).floor()))]).into())
            }
            Chip::Moving(None) => ("download", ACCENT, t("Updating…")),
            Chip::Failed => ("info", BAD, t("Update failed")),
            Chip::Stuck => ("info", WARN, t("Update needs your help")),
            Chip::Offered => ("download", ACCENT, t("Update available")),
            Chip::Restart => ("refresh-cw", ON_ACCENT, t("Restart to update")),
            Chip::Waits => ("check", ACCENT, t("Update ready")),
            Chip::Done => ("check", GOOD, t("Updated|update")),
        };
        let strong = chip == Chip::Restart;
        let toggle = cx.listener(|this, _: &ClickEvent, _, cx| {
            if this.menu == Menu::Update {
                this.close_update_panel();
            } else {
                this.menu = Menu::Update;
            }
            cx.stop_propagation();
            cx.notify();
        });
        let words = div()
            .id("update-chip-words")
            .h_full()
            .pl(px(11.))
            .pr(px(if strong { 9. } else { 12. }))
            .flex()
            .items_center()
            .gap(px(7.))
            .whitespace_nowrap()
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(if strong { ON_ACCENT } else { INK }))
            .child(icon(name, 14., color))
            .child(label);
        let body = div()
            .id("update-chip")
            .relative()
            .h(px(30.))
            .flex()
            .flex_none()
            .items_center()
            .rounded(px(9.))
            .overflow_hidden()
            .cursor_pointer()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let body = if strong {
            body.bg(rgb(ACCENT))
                .child(
                    words
                        .hover(|s| s.bg(rgb(ACCENT_HI)))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.launcher_act(Act::Restart, cx))),
                )
                .child(div().w(px(1.)).h(px(16.)).bg(dim_rgba(ON_ACCENT, 0x40)))
                .child(tip(
                    div()
                        .id("update-chip-more")
                        .h_full()
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .hover(|s| s.bg(rgb(ACCENT_HI)))
                        .child(icon("chevron-down", 12., ON_ACCENT))
                        .on_click(toggle),
                    t("What this update brings"),
                ))
        } else {
            let share = match chip {
                Chip::Moving(share) => share,
                _ => None,
            };
            body.bg(rgb(if open { S3() } else { S2() }))
                .hover(|s| s.bg(rgb(S3())))
                .child(words)
                // How far, along the chip's foot: its width never changes with the number.
                .children(
                    share.map(|s| div().absolute().left_0().bottom_0().h(px(2.)).w(gpui::relative(s)).bg(rgb(ACCENT))),
                )
                .on_click(toggle)
        };
        Some(
            div()
                .relative()
                .flex_none()
                .child(body)
                .when(open, |d| {
                    d.child(
                        gpui::deferred(div().absolute().top(px(38.)).right_0().child(self.update_panel(chip, cx)))
                            .with_priority(1),
                    )
                })
                .into_any_element(),
        )
    }

    /// One part of the update: its name and version, what it does now, how far, what changed.
    #[allow(clippy::too_many_arguments)]
    fn part(
        &self,
        name: &'static str,
        title: SharedString,
        version: &str,
        (color, line): (u32, SharedString),
        share: Option<f32>,
        notes: gpui::Stateful<gpui::Div>,
    ) -> gpui::Div {
        div()
            .flex()
            .gap(px(12.))
            .child(
                div()
                    .size(px(34.))
                    .flex_none()
                    .rounded(px(9.))
                    .bg(rgb(S2()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(name, 16., DIM)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(text(13., INK).font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(text(12.5, DIM).child(version.to_owned()))
                            .child(div().flex_1())
                            .child(notes.p_0().text_size(px(12.)).flex_none()),
                    )
                    .child(text(12., color).w_full().line_height(px(17.)).child(line))
                    .children(share.map(|s| div().pt(px(4.)).child(progress(s, 290.)))),
            )
    }

    fn update_panel(&mut self, chip: Chip, cx: &mut Context<Self>) -> impl IntoElement {
        let mut parts = div().flex().flex_col().gap(px(16.));
        // The game.
        let pending = self.pending().map(str::to_owned).filter(|_| self.game_part() != Game::None);
        let game_version = self.applying.clone().or(pending).or(self.settings.updated_to.clone());
        if let Some(v) = game_version {
            let mut share = None;
            let words = match self.game_part() {
                _ if self.applying.is_some() => (DIM, t("Installing…")),
                Game::Moving => match &self.updating {
                    Some(u) if u.unpacking => (DIM, t("Unpacking…")),
                    Some(u) if u.total > 0 => {
                        share = Some(u.done as f32 / u.total as f32);
                        (
                            DIM,
                            trf(
                                "Downloading · {done} of {total} MB",
                                &[("done", &play::mb(u.done)), ("total", &play::mb(u.total))],
                            )
                            .into(),
                        )
                    }
                    Some(_) => (DIM, t("Downloading…")),
                    None => (DIM, t("Next, right after the launcher.")),
                },
                Game::Waits => (DIM, t("Downloaded. It goes in when you close the game.")),
                Game::Offered => (DIM, trf("{size} MB to download.", &[("size", &play::mb(self.newest_size))]).into()),
                Game::Failed => (BAD, self.update_failed.as_ref().map(|f| f.1.clone()).unwrap_or_default().into()),
                Game::None => (GOOD, t("Installed. Play starts it.")),
            };
            let notes = link("update-notes-game", t("What's new")).on_click(cx.listener({
                let v = v.clone();
                move |this, _: &ClickEvent, _, cx| {
                    this.close_update_panel();
                    this.settings_open = false;
                    this.open_notes(&v);
                    cx.notify();
                }
            }));
            parts = parts.child(self.part("gamepad-2", t("Game"), &v, words, share, notes));
        }
        // The launcher.
        let words = self.launcher_words();
        let launcher_version = self.newer_launcher().or(self.settings.launcher_news.clone());
        let act = words.as_ref().and_then(|w| w.act.as_ref()).map(|a| a.0);
        let wait = act.filter(|a| matches!(a, Act::Restart)).and_then(|_| self.launcher_restart_wait());
        if let Some(v) = launcher_version {
            let (said, share) = match words {
                Some(w) => {
                    let line = wait.clone().map_or(w.line, |why| format!("{} {why}", t("Downloaded.")).into());
                    ((if w.color == ACCENT { DIM } else { w.color }, line), w.progress)
                }
                None => ((GOOD, t("Installed. You are using it now.")), None),
            };
            let notes = link("update-notes-launcher", t("What's new")).on_click(cx.listener({
                let v = (v != VERSION).then(|| v.clone());
                move |this, _: &ClickEvent, _, cx| {
                    this.close_update_panel();
                    this.open_launcher_notes(v.clone());
                    cx.notify();
                }
            }));
            parts = parts.child(self.part("monitor", t("Launcher"), &v, said, share, notes));
        }
        // The one way on, in words that fit it; and what need not be waited for.
        let failed_game = self.game_part() == Game::Failed;
        let wide = |id: &'static str, label: SharedString| primary(id, label).h(px(38.)).w_full().text_size(px(13.5));
        let button = if chip == Chip::Offered {
            Some(
                wide("update-go", t("Update"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.update_everything(cx))),
            )
        } else if failed_game || matches!(act, Some(Act::Retry)) {
            Some(wide("update-go", t("Try again")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if matches!(act, Some(Act::Retry)) {
                    this.launcher_act(Act::Retry, cx);
                }
                if failed_game {
                    this.ask_update(cx);
                }
            })))
        } else if matches!(act, Some(Act::Restart)) && wait.is_none() && self.applying.is_none() {
            Some(
                wide("update-go", t("Restart to update"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.launcher_act(Act::Restart, cx))),
            )
        } else {
            None
        };
        let hint = matches!(chip, Chip::Moving(_)).then(|| {
            if self.playing {
                t("Keep playing: nothing changes until you close the game.")
            } else if button.is_some() {
                t("The game's download goes on after the restart.")
            } else {
                t("No need to wait: you can play meanwhile.")
            }
        });
        menu(370.)
            .p(px(18.))
            .gap(px(16.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(parts)
            .children(button)
            .children(hint.map(|h| text(12., DIM).w_full().line_height(px(17.)).child(h)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_chip_says_the_whole_update() {
        let say = |game, launcher| chip(game, launcher, true, Some(0.5), false);
        // Launcher alone, game alone, both: the same words.
        for (game, launcher) in [
            (Game::None, Phase::Downloading("2")),
            (Game::Moving, Phase::Nothing),
            (Game::Moving, Phase::Downloading("2")),
            // The launcher is down, the game still comes: no call to restart yet.
            (Game::Moving, Phase::Ready("2")),
        ] {
            assert_eq!(say(game, launcher), Some(Chip::Moving(Some(0.5))));
        }
        assert_eq!(say(Game::None, Phase::Ready("2")), Some(Chip::Restart));
        assert_eq!(chip(Game::Waits, Phase::Ready("2"), false, None, false), Some(Chip::Waits), "a game runs");
        assert_eq!(say(Game::Failed, Phase::Ready("2")), Some(Chip::Failed));
        assert_eq!(say(Game::Offered, Phase::Offered("2")), Some(Chip::Offered));
        assert_eq!(chip(Game::None, Phase::Nothing, true, None, true), Some(Chip::Done));
        assert_eq!(say(Game::None, Phase::Nothing), None);
    }
}
