//! The Play page: the version, the time played and who plays now, the button that knows the next
//! step, then the screenshots and the game's log.

use super::{Ask, Launcher, LogLevel, Menu, Page, PlayTab, SIDE_W, TITLE_H, field::Key, log::Which, t, theme::*};
use gpui::{
    Animation, AnimationExt, ClickEvent, Context, FontWeight, KeyDownEvent, ObjectFit, SharedString, Window, div, img,
    prelude::*, px, rgb,
};
use mors_launcher::{
    cli, flow,
    game::{self, Level},
    i18n::{self, tr, trf},
    manifest,
    settings::{GameWindow, HoleLayout},
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

/// The black hole's pictures (NASA SVS 14576, public domain): id, name, the JPEG. 3440×1720 views
/// out of the 8K 360° frames (Plunge frames 800 and 400, FlyBy_Rectilinear_01787), drawn at twice
/// that and brought down, so a full-screen 21:9 window shows them at their own size.
pub const HOLE_ARTS: [(&str, &str, &[u8]); 3] = [
    ("approach", "Close, on the right", include_bytes!("../../assets/art/holes/approach.jpg")),
    ("side", "From the side, wider", include_bytes!("../../assets/art/holes/side.jpg")),
    ("far", "Far, by the Milky Way", include_bytes!("../../assets/art/holes/far.jpg")),
];

/// From this window size up (full screen on most monitors), the black hole goes behind the whole
/// Play page: a strip would be a thin band there. Below it, a whole-page picture looks poor, so
/// the player's choice of strip or half page holds.
pub const WHOLE_PAGE_FROM: (f32, f32) = (1800., 1000.);

impl Launcher {
    pub fn whole_page_now(&self, window: &Window) -> bool {
        let vp = window.viewport_size();
        self.settings.whole_page
            && self.settings.hole_place != HoleLayout::None
            && f32::from(vp.width) >= WHOLE_PAGE_FROM.0
            && f32::from(vp.height) >= WHOLE_PAGE_FROM.1
    }
}

/// The game window's default: 21:9, three quarters of the screen's width (2580×1106 on a
/// 3440×1440 screen), never taller than most of the screen.
pub fn auto_game_size(sw: f32, sh: f32) -> (f32, f32) {
    let w = (sw * 0.75).max(854.);
    let h = (w * 9. / 21.).min(sh * 0.85);
    (w.min(h * 21. / 9.).round(), h.round())
}

/// A gradient of the page's own colour, from `from` to `to` opacity (angle as CSS: 180 = down).
fn fade(angle: f32, from: u8, to: u8, start: f32, end: f32) -> gpui::Background {
    gpui::linear_gradient(
        angle,
        gpui::linear_color_stop(dim_rgba(BG(), from), start),
        gpui::linear_color_stop(dim_rgba(BG(), to), end),
    )
}

/// MORS in Morse: −− −−− ·−· ··· (true = dash), a gap between letters.
const MORSE: &[&[bool]] = &[&[true, true], &[true, true, true], &[false, true, false], &[false, false, false]];

/// What the Play page holds besides its picture above the tabs (the buttons and the line under
/// them), and the tabs' own row with its room. A log that fits in what the window has left under
/// them takes that; else it takes the window whole, less the tabs, once the page is scrolled to it.
const LOG_ABOVE: f32 = 186.;
const TABS_ROW: f32 = 36.;
const TABS_ABOVE: f32 = 34.;
const TABS_BELOW: f32 = 14.;
const PAGE_FOOT: f32 = 28.;
const LOG_FITS: f32 = 440.;
const LOG_MIN: f32 = 300.;
/// How often the page looks for new screenshots and log lines.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// After the screenshots folder changed, it is read again for this long: a picture being written
/// grows after its name is there.
const SETTLE: Duration = Duration::from_secs(5);
/// Small copies made at once.
const MAKERS: usize = 4;

/// Megabytes, as the window writes them.
pub fn mb(bytes: u64) -> String {
    format!("{:.0}", bytes as f64 / 1e6)
}

/// The screenshots' small copies: made when their row comes near the view, the rows in view first,
/// a few at once; let go of by the window when their row is far away.
#[derive(Default)]
pub struct Thumbs {
    /// A screenshot → its size when its copy was made, and the copy.
    made: HashMap<PathBuf, (u64, PathBuf)>,
    making: HashSet<PathBuf>,
    /// Copies that could not be made (a picture still being written): its size, tries, when.
    failed: HashMap<PathBuf, (u64, u8, Instant)>,
    /// What the view wants now, nearest first.
    wanted: Vec<game::Shot>,
    /// The copies the window holds in memory.
    held: HashSet<PathBuf>,
    /// The screenshots folder's stamp when last read, and until when it is read again anyway.
    stamp: Option<SystemTime>,
    settle: Option<Instant>,
    reading: bool,
    /// Where the grid stood on the page at the last frame.
    grid_top: std::rc::Rc<std::cell::Cell<f32>>,
}

impl Thumbs {
    fn of(&self, shot: &game::Shot) -> Option<PathBuf> {
        self.made.get(&shot.path).filter(|(size, _)| *size == shot.size).map(|(_, t)| t.clone())
    }
}

impl Launcher {
    pub fn press_primary(&mut self, cx: &mut Context<Self>) {
        if self.nb.running || self.starting_account.is_some() {
            return;
        }
        if self.busy {
            // The start's look, or an update going in: a moment. Play comes right after.
            if self.looking || self.applying.is_some() {
                self.play_wanted = true;
                cx.notify();
            }
            return;
        }
        if self.installed.is_none() {
            self.start(cx, flow::install);
        } else if self.offers_update() {
            self.ask_update(cx);
        } else if self.has_playable_account() && self.sessions.is_empty() && !self.pending_native().is_empty() {
            // Mods that are on but not built: the button builds, then plays.
            self.ask_build(true);
            cx.notify();
        } else {
            self.play_anyway(cx);
        }
    }

    /// The player chose to play without the mods that wait for a build.
    pub fn play_without_build(&mut self, cx: &mut Context<Self>) {
        self.play_anyway(cx);
    }

    /// A build that was asked to play after itself ended well.
    pub fn press_play_after_build(&mut self, cx: &mut Context<Self>) {
        self.play_anyway(cx);
    }

    /// Plays the selected version, a newer one out or not; signs in first when no account can.
    fn play_anyway(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.starting_account.is_some() {
            return;
        }
        if !self.has_playable_account() {
            self.sign_in(cx);
        } else {
            self.launch_account(None, cx);
        }
    }

    /// The game's window as Settings → Game asks: its size (wide by default), as big as the
    /// screen, or full screen.
    pub fn game_window_args(&self, cx: &gpui::App) -> Vec<String> {
        let screen = cx.primary_display().map(|d| d.visible_bounds().size);
        let (sw, sh) = screen.map_or((1440., 900.), |s| (f32::from(s.width), f32::from(s.height)));
        let size = |w: f32, h: f32| {
            vec![
                "--width".to_owned(),
                (w.round() as u32).to_string(),
                "--height".to_owned(),
                (h.round() as u32).to_string(),
            ]
        };
        match self.settings.game_window {
            GameWindow::Fullscreen => vec!["--fullscreen".into()],
            // Less the window's title bar.
            GameWindow::Maximized => size(sw, sh - 28.),
            GameWindow::Window => match self.settings.game_size {
                Some([w, h]) => size(w as f32, h as f32),
                None => {
                    let (w, h) = auto_game_size(sw, sh);
                    size(w, h)
                }
            },
        }
    }

    /// Until the start's look answers, an account in the shared list is taken to be one that plays.
    fn account_likely(&self) -> bool {
        self.has_playable_account() || (self.looking && !self.sh.accounts.list.is_empty())
    }

    /// The button and what it says now.
    fn primary_view(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        if self.play_wanted {
            return quiet_big("primary").child(morse()).into_any_element();
        }
        if self.nb.running {
            return quiet_big("primary").text_size(px(13.5)).child(t("Building…")).into_any_element();
        }
        if self.starting_account.is_some() {
            if self.progress.is_none() && (self.status.is_empty() || self.status.contains("Starting")) {
                return quiet_big("primary").child(morse()).into_any_element();
            }
            return quiet_big("primary").text_size(px(13.5)).child(status_words(&self.status)).into_any_element();
        }
        if self.busy && !self.looking && self.applying.is_none() {
            let label = if self.status.is_empty() { t("Working…") } else { status_words(&self.status) };
            return quiet_big("primary").text_size(px(13.5)).child(label).into_any_element();
        }
        let label = if self.installed.is_none() {
            t("Install")
        } else if self.offers_update() {
            t("Update")
        } else if !self.account_likely() {
            t("Sign in with Microsoft")
        } else if self.sessions.is_empty() && !self.pending_native().is_empty() {
            t("Build and play")
        } else {
            t("Play")
        };
        primary("primary", label)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.press_primary(cx)))
            .into_any_element()
    }

    /// Pills for every currently running game window: account head, name, proxy, elapsed time, and Close button.
    fn running_sessions_bar(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        if self.sessions.is_empty() {
            return div().into_any_element();
        }
        let sessions = self.sessions.clone();
        let multi = sessions.len() > 1;
        let pills = sessions.into_iter().map(|s| {
            let pid = s.pid;
            let acc = self.sh.accounts.list.iter().find(|a| a.id == s.account_id);
            let uuid = acc.and_then(|a| a.uuid.as_deref()).map(str::to_owned);
            let proxy = acc.and_then(|a| self.proxy_label_for(a));
            let elapsed = i18n::played(s.elapsed_secs());
            let mut pill = div()
                .id(("sess", pid as usize))
                .h(px(34.))
                .pl(px(8.))
                .pr(px(6.))
                .rounded(px(9.))
                .bg(rgb(S1()))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().size(px(7.)).flex_none().rounded_full().bg(rgb(if s.stopping { WARN } else { GOOD })))
                .child(self.head(uuid.as_deref(), &s.account_name, 18.))
                .child(text(12.5, INK).font_weight(FontWeight::MEDIUM).child(s.account_name.clone()));
            match proxy {
                Some((label, true)) => {
                    pill = pill.child(text(11.5, DIM).child(format!("· {label}")));
                }
                Some((label, false)) => {
                    pill = pill.child(text(11.5, BAD).child(format!("· {label}")));
                }
                None => {
                    pill = pill.child(text(11.5, FAINT).child(format!("· {}", tr("Direct"))));
                }
            }
            pill.child(text(11.5, FAINT).child(elapsed)).child(tip(
                div()
                    .id(("sess-stop", pid as usize))
                    .size(px(22.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|st| st.bg(rgb(S3())))
                    .child(icon("x", 12., DIM))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.stop_session(pid, cx);
                    })),
                t("Close the game"),
            ))
        });
        let mut row = div().flex().flex_wrap().items_center().gap(px(8.)).children(pills);
        if multi {
            row = row.child(
                link("sess-stop-all", t("Close all"))
                    .text_size(px(12.))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop_all_sessions(cx))),
            );
        }
        row.into_any_element()
    }

    /// The line under the button: progress, the error, or the next step's words.
    fn under_button(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        if let Some((what, done, total)) = &self.progress {
            let share = if *total > 0 { *done as f32 / *total as f32 } else { 0. };
            return div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(progress(share, 300.))
                .child(text(12.5, DIM).child(trf(
                    "{what} · {done} of {total} MB",
                    &[
                        ("what", what),
                        ("done", &format!("{:.0}", *done as f64 / 1e6)),
                        ("total", &format!("{:.0}", *total as f64 / 1e6)),
                    ],
                )))
                .into_any_element();
        }
        if let Some(e) = &self.error {
            return text(12.5, BAD).max_w(px(620.)).child(e.clone()).into_any_element();
        }
        if let Some(status) = self.build_status(300., cx) {
            return status;
        }
        if self.account_likely() && !self.offers_update() {
            if let Some(line) = self.pending_line(cx) {
                return line;
            }
        }
        self.update_line(cx)
    }

    /// The newer release under the button: coming down, waiting for the game to close, offered,
    /// or just come in.
    fn update_line(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let on_its_way = |words: String| {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(morse_dots())
                .child(text(12.5, DIM).child(words))
                .into_any_element()
        };
        if let Some(v) = &self.applying {
            return on_its_way(trf("Installing Mors {v}…", &[("v", v)]));
        }
        // How far it is, the window's bar says; here, what it means for Play.
        let coming = self.updating.as_ref().map(|u| u.version.clone()).or_else(|| {
            let s = self.situation();
            s.pending.filter(|_| s.allowed() && s.waiting != s.pending && !s.failed && self.answered).map(str::to_owned)
        });
        if let Some(v) = coming {
            return on_its_way(match &self.installed {
                Some(cur) => {
                    trf("Mors {v} is on its way. Play starts {cur} until it is in.", &[("v", &v), ("cur", cur)])
                }
                None => trf("Mors {v} is on its way.", &[("v", &v)]),
            });
        }
        let row = || div().flex().items_center().gap(px(2.));
        let notes = |id: &'static str, version: String, cx: &mut Context<Self>| {
            link(id, t("What's new")).text_size(px(12.5)).text_color(rgb(ACCENT)).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.open_notes(&version);
                    cx.notify();
                },
            ))
        };
        if let Some(new) = self.pending().map(str::to_owned) {
            if let Some((_, why)) = self.update_failed.as_ref().filter(|(v, _)| *v == new) {
                return div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(4.))
                    .child(
                        text(12.5, BAD)
                            .max_w(px(620.))
                            .child(trf("Mors {v} was not installed: {why}", &[("v", &new), ("why", why)])),
                    )
                    .child(
                        link("update-again", t("Try again"))
                            .ml(px(-8.))
                            .text_size(px(12.5))
                            .text_color(rgb(ACCENT))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.ask_update(cx))),
                    )
                    .into_any_element();
            }
            if self.waiting.as_deref() == Some(new.as_str()) && !self.offers_update() {
                return text(12.5, DIM)
                    .child(trf("Mors {v} is downloaded: it installs when the game closes.", &[("v", &new)]))
                    .into_any_element();
            }
            let size = self
                .releases
                .iter()
                .find(|r| r.version() == Some(new.as_str()))
                .and_then(|r| r.package_size(manifest::platform()));
            let mut words = trf("Mors {new} is out.", &[("new", &new)]);
            if let Some(size) = size.filter(|_| self.offers_update() && self.waiting.is_none()) {
                words = format!("{words} {}", trf("{size} MB to download.", &[("size", &mb(size))]));
            }
            let mut line = row().child(text(12.5, DIM).mr(px(6.)).child(words)).child(notes("notes-new", new, cx));
            if self.offers_update() {
                if let Some(current) = &self.installed {
                    line = line.child(
                        link("play-old", trf("Play {version} instead", &[("version", current)]))
                            .text_size(px(12.5))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.play_anyway(cx))),
                    );
                }
            } else {
                // Removed by hand: Play stays Play, the update is here when wanted.
                line = line.child(
                    link("update-anyway", t("Update"))
                        .text_size(px(12.5))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.ask_update(cx))),
                );
            }
            return line.into_any_element();
        }
        if let Some(v) = self.settings.updated_to.clone() {
            return row()
                .child(text(12.5, DIM).mr(px(6.)).child(trf("Mors was updated to {v}.", &[("v", &v)])))
                .child(notes("notes-updated", v, cx))
                .into_any_element();
        }
        div().into_any_element()
    }

    /// When you last played and for how long, beside the buttons: a small word over a number.
    fn facts(&self) -> gpui::AnyElement {
        if self.since.is_none()
            && self.instance.as_ref().is_none_or(|i| i.played_secs == 0 && i.last_played_ms.is_none())
        {
            return div().into_any_element();
        }
        let mut row = div().flex().items_end().gap(px(30.));
        let stat = |label: SharedString, value: String| {
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(2.))
                .child(text(11.5, DIM).child(label))
                .child(text(18., INK).font_weight(FontWeight::SEMIBOLD).child(value))
        };
        if !self.sessions.is_empty() {
            let count = self.sessions.len();
            let label = if count > 1 {
                SharedString::from(trf("{n} windows in game", &[("n", &count.to_string())]))
            } else {
                t("In the game now")
            };
            let longest = self.sessions.iter().map(|s| s.elapsed_secs()).max().unwrap_or(0);
            row = row.child(stat(label, i18n::played(longest)));
        } else if let Some(since) = self.since {
            row = row.child(stat(t("In the game now"), i18n::played(since.elapsed().as_secs())));
        } else if let Some(ms) = self.instance.as_ref().and_then(|i| i.last_played_ms) {
            row = row.child(stat(t("Last played"), ago(SystemTime::UNIX_EPOCH + Duration::from_millis(ms))));
        }
        if let Some(i) = self.instance.as_ref().filter(|i| i.played_secs > 0) {
            row = row.child(stat(t("Play time"), i18n::played(i.played_secs)));
        }
        // On a plate of the ··· button's shade: the black hole's disk passes behind it.
        row.px(px(16.)).py(px(10.)).rounded(px(12.)).bg(rgb(S1())).into_any_element()
    }

    pub fn play_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The mods that wait for a build change the button: know them without the Library opened.
        self.watch_folders(cx);
        if !self.mods.loaded {
            self.mods_reload(cx);
        }
        let active_game = self.active_game();
        let version_pick = div()
            .id("version-pick")
            .h(px(46.))
            .px(px(14.))
            .rounded(px(11.))
            .bg(rgb(if self.menu == Menu::Version { S2() } else { S1() }))
            .hover(|s| s.bg(rgb(S2())))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(text(13., INK).child(match &self.installed {
                Some(v) => format!("Mors {v}"),
                None => tr("No version yet").into_owned(),
            }))
            .when(self.installed.is_some(), |d| {
                d.child(
                    div()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(5.))
                        .bg(rgb(if self.menu == Menu::Version { S3() } else { S2() }))
                        .text_size(px(11.))
                        .text_color(rgb(DIM))
                        .child(active_game.clone()),
                )
            })
            .child(icon("chevron-down", 12., FAINT))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.menu = if this.menu == Menu::Version { Menu::None } else { Menu::Version };
                cx.notify();
            }));
        let more = tip(
            div()
                .id("more")
                .size(px(46.))
                .rounded(px(11.))
                .bg(rgb(if self.menu == Menu::More { S2() } else { S1() }))
                .hover(|s| s.bg(rgb(S2())))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .child(icon("more", 18., DIM))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.menu = if this.menu == Menu::More { Menu::None } else { Menu::More };
                    cx.notify();
                })),
            t("More"),
        );
        let tabs = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(icon_tab("tab-shots", "image", t("Screenshots"), self.play_tab == PlayTab::Shots).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.play_tab = PlayTab::Shots;
                    cx.notify();
                }),
            ))
            .child(icon_tab("tab-log", "scroll-text", t("Log"), self.play_tab == PlayTab::Log).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.play_tab = PlayTab::Log;
                    cx.notify();
                },
            )))
            .when(self.has_build_log(), |d| {
                d.child(icon_tab("tab-build", "box", t("Build"), self.play_tab == PlayTab::Build).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.play_tab = PlayTab::Build;
                        cx.notify();
                    }),
                ))
            });
        let header_right = match self.play_tab {
            PlayTab::Shots => self.shots_folder(cx).into_any_element(),
            PlayTab::Log => self.log_filters(window, cx).into_any_element(),
            PlayTab::Build => self.build_log_tools(cx),
        };
        let name = match &self.installed {
            Some(v) => format!("Mors {v}"),
            None => "Mors".into(),
        };
        let layout = self.settings.hole_place;
        let art = HOLE_ARTS.iter().position(|a| a.0 == self.settings.hole_picture).unwrap_or(0);
        let picture = self.holes[art].clone();
        let vp = window.viewport_size();
        let (page_w, page_h) = (f32::from(vp.width) - SIDE_W, f32::from(vp.height) - TITLE_H);
        let full = self.whole_page_now(window);
        let title = self.settings.title_size.points();
        let title_top = |h: f32| (h * 0.28).max(58.);
        // The strip grows with the window, so a wide window doesn't flatten it; and it always has
        // room for the title, whatever its size.
        let hero_h = match layout {
            _ if full => (page_h * 0.3).max(206.),
            HoleLayout::Tall => (page_h * 0.5).max(280.),
            _ => (page_w * 0.17).clamp(206., 330.),
        };
        let hero_h = hero_h.max(title_top(hero_h) + title * 1.3 + 70.);
        let mut hero = div().relative().h(px(hero_h)).flex_none().overflow_hidden();
        if !full && layout != HoleLayout::None {
            hero = hero
                .child(img(picture.clone()).absolute().top_0().left_0().w_full().h_full().object_fit(ObjectFit::Cover))
                // Into the page's own colour at the bottom and behind the title.
                .child(div().absolute().top_0().left_0().size_full().bg(fade(180., 0x00, 0xff, 0.4, 1.)))
                .child(div().absolute().top_0().left_0().size_full().bg(fade(90., 0x90, 0x00, 0., 0.5)));
        }
        hero = hero.child(
            div()
                .absolute()
                .top(px(title_top(hero_h)))
                .left(px(44.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .font_family(LOGO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(title))
                        .line_height(px(title * 1.15))
                        .text_color(rgb(INK))
                        .child(name),
                )
                .child(text(13.5, DIM).child(if self.installed.is_some() {
                    SharedString::from(trf("A client for Horizon · Minecraft {game}", &[("game", &active_game)]))
                } else {
                    t("A client for Horizon")
                })),
        );
        // A log that fits under the tabs takes the room left there; else the window whole, once the
        // page is scrolled to it. The screenshots' grid is at least as tall, so the tabs stand in
        // the same place whichever is open.
        let rest = page_h - hero_h - LOG_ABOVE - TABS_ABOVE - TABS_ROW - TABS_BELOW - PAGE_FOOT;
        let tall =
            if rest >= LOG_FITS { rest } else { (page_h - TABS_ROW - TABS_BELOW - PAGE_FOOT - 16.).max(LOG_MIN) };
        let below = match self.play_tab {
            PlayTab::Shots => self.shots_view(tall, page_h, window, cx).into_any_element(),
            PlayTab::Log => self.log_view(tall, cx),
            PlayTab::Build => self.log_panel(Which::Build, tall, t("The build's lines show here."), cx),
        };
        let content = div()
            .id("play-page")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.page_scroll)
            .pb(px(PAGE_FOOT))
            .flex()
            .flex_col()
            .child(hero)
            .child(
                div()
                    .relative()
                    .px(px(44.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(self.primary_view(cx))
                            .child(div().relative().child(version_pick).when(self.menu == Menu::Version, |d| {
                                d.child(
                                    gpui::deferred(div().absolute().top(px(52.)).left_0().child(self.version_menu(cx)))
                                        .with_priority(1),
                                )
                            }))
                            .child(div().relative().child(more).when(self.menu == Menu::More, |d| {
                                d.child(
                                    gpui::deferred(div().absolute().top(px(52.)).left_0().child(self.more_menu(cx)))
                                        .with_priority(1),
                                )
                            }))
                            .child(div().flex_1())
                            .child(self.facts()),
                    )
                    .child(self.running_sessions_bar(cx))
                    .child(self.under_button(cx)),
            )
            .child(
                // One height for every tab's tools, so nothing moves when the tab changes.
                div()
                    .px(px(44.))
                    .mt(px(TABS_ABOVE))
                    .mb(px(TABS_BELOW))
                    .h(px(TABS_ROW))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(tabs.flex_none())
                    .child(div().flex_1())
                    .child(div().flex_none().flex().items_center().child(header_right)),
            )
            .child(div().px(px(44.)).child(below));
        // Behind the whole page: the picture stays while the page scrolls over it.
        div()
            .relative()
            .size_full()
            .when(full, |d| {
                d.child(img(picture).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Cover))
                    .child(div().absolute().top_0().left_0().size_full().bg(fade(180., 0x00, 0xe0, 0.35, 1.)))
                    .child(div().absolute().top_0().left_0().size_full().bg(fade(90., 0xa0, 0x00, 0., 0.55)))
            })
            .child(content)
    }

    fn shots_folder(&mut self, _cx: &mut Context<Self>) -> impl IntoElement {
        let dir = self.instance.as_ref().map(|i| i.home.join("screenshots"));
        icon_text_button("open-shots", "folder-open", t("Screenshots folder")).on_click(move |_: &ClickEvent, _, cx| {
            if let Some(d) = &dir {
                let _ = std::fs::create_dir_all(d);
                cx.open_with_system(d);
            }
        })
    }

    /// The screenshots whole (cells of the newest one's shape: a 21:9 one isn't cut), as many to a
    /// row as the window's width takes: three in the usual window, up to six full screen.
    pub fn shot_cols(&self, window: &Window) -> usize {
        let content = f32::from(window.viewport_size().width) - SIDE_W - 88.;
        ((content / 460.).round() as usize).clamp(3, 6)
    }

    fn shots_view(&mut self, least: f32, page_h: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.shots.is_empty() {
            return div()
                .min_h(px(least))
                .pt(px(10.))
                .child(text(13., FAINT).child(t("No screenshots yet. Press F2 in the game.")))
                .into_any_element();
        }
        let cols = self.shot_cols(window);
        let gap = 10.;
        let content = f32::from(window.viewport_size().width) - SIDE_W - 88.;
        let cell_h = ((content - gap * (cols as f32 - 1.)) / cols as f32 / self.shot_aspect).floor();
        let row_h = cell_h + gap;
        let rows = self.shots.len().div_ceil(cols);
        // Only the rows near the view are drawn; the grid keeps its whole height, so the page
        // scrolls through all of them without a "more" to press.
        let seen = -f32::from(self.page_scroll.offset().y) - self.thumbs.grid_top.get();
        let row_at = |y: f32| (y / row_h).floor().clamp(0., rows as f32) as usize;
        let drawn = row_at(seen - page_h * 0.5)..(row_at(seen + page_h * 1.5) + 1).min(rows);
        let near = row_at(seen - page_h * 2.)..(row_at(seen + page_h * 3.) + 1).min(rows);
        // Wanted: what is in view first, then below it, then above.
        let in_view = row_at(seen)..(row_at(seen + page_h) + 1).min(rows);
        let order = in_view.clone().chain(in_view.end..near.end).chain((near.start..in_view.start).rev());
        let count = self.shots.len();
        self.thumbs.wanted =
            order.flat_map(|r| r * cols..((r + 1) * cols).min(count)).map(|i| self.shots[i].clone()).collect();
        self.make_thumbs(cx);
        self.let_go_of_thumbs(near.start * cols..(near.end * cols).min(count), cx);
        let cells = (drawn.start * cols..(drawn.end * cols).min(count))
            .map(|i| {
                let s = &self.shots[i];
                let picture = self.thumbs.of(s);
                div()
                    .id(gpui::ElementId::Name(format!("shot-{}", s.name).into()))
                    .h(px(cell_h))
                    .rounded(px(10.))
                    .overflow_hidden()
                    .bg(rgb(S2()))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.85))
                    .when_some(picture, |d, p| d.child(img(p).size_full().object_fit(ObjectFit::Contain)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.viewer = Some(i);
                        this.viewer_zoom = 1.;
                        this.viewer_pan = (0., 0.);
                        cx.notify();
                    }))
            })
            .collect::<Vec<_>>();
        let grid_top = self.thumbs.grid_top.clone();
        let page = self.page_scroll.clone();
        div()
            .relative()
            .h(px(rows as f32 * row_h - gap))
            .min_h(px(least))
            .child(
                // Where the grid stands in the page, for the next frame's rows.
                gpui::canvas(
                    move |bounds, _, _| grid_top.set(f32::from(bounds.top() - page.bounds().top() - page.offset().y)),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(drawn.start as f32 * row_h))
                    .grid()
                    .grid_cols(cols as u16)
                    .gap(px(gap))
                    .children(cells),
            )
            .into_any_element()
    }

    /// Makes the small copies the view wants, a few at once.
    fn make_thumbs(&mut self, cx: &mut Context<Self>) {
        let cache = self.home.root.join("thumbs");
        while self.thumbs.making.len() < MAKERS {
            let next = self.thumbs.wanted.iter().find(|s| {
                self.thumbs.of(s).is_none()
                    && !self.thumbs.making.contains(&s.path)
                    // One being written is tried again a few times as it grows.
                    && self.thumbs.failed.get(&s.path).is_none_or(|(size, tries, at)| *size != s.size || (*tries < 6 && at.elapsed() > Duration::from_millis(700)))
            });
            let Some(shot) = next.cloned() else { break };
            self.thumbs.making.insert(shot.path.clone());
            let cache = cache.clone();
            cx.spawn(async move |this, cx| {
                let made = cx
                    .background_executor()
                    .spawn({
                        let shot = shot.clone();
                        async move { game::thumb(&cache, &shot) }
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.thumbs.making.remove(&shot.path);
                    match made {
                        Some(t) => {
                            this.thumbs.failed.remove(&shot.path);
                            this.thumbs.made.insert(shot.path.clone(), (shot.size, t));
                        }
                        None => {
                            let tries =
                                this.thumbs.failed.get(&shot.path).filter(|f| f.0 == shot.size).map_or(0, |f| f.1);
                            this.thumbs.failed.insert(shot.path.clone(), (shot.size, tries + 1, Instant::now()));
                        }
                    }
                    this.make_thumbs(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Frees the pictures of rows far from the view: a long gallery doesn't fill the memory.
    fn let_go_of_thumbs(&mut self, near: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let keep: HashSet<PathBuf> = self.shots[near].iter().filter_map(|s| self.thumbs.of(s)).collect();
        for gone in self.thumbs.held.difference(&keep) {
            gpui::ImageSource::from(gone.clone()).remove_asset(cx);
        }
        self.thumbs.held = keep;
    }

    /// Reads the screenshots folder in the background; the viewer stays on the picture it shows.
    pub fn read_shots(&mut self, cx: &mut Context<Self>) {
        let Some(home) = self.instance.as_ref().map(|i| i.home.clone()) else { return };
        if self.thumbs.reading {
            return;
        }
        self.thumbs.reading = true;
        cx.spawn(async move |this, cx| {
            let (shots, aspect) = cx
                .background_executor()
                .spawn(async move {
                    let shots = game::screenshots(&home);
                    let aspect = shots.first().and_then(|s| game::aspect(&s.path));
                    (shots, aspect)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.thumbs.reading = false;
                if shots == this.shots {
                    return;
                }
                let open = this.viewer.and_then(|i| this.shots.get(i)).map(|s| s.path.clone());
                this.viewer = match open {
                    Some(p) => shots.iter().position(|s| s.path == p).or((!shots.is_empty()).then(|| 0)),
                    None => None,
                };
                this.shots = shots;
                if let Some(a) = aspect {
                    this.shot_aspect = a.clamp(1., 3.5);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Twice a second: new screenshots, and new lines of the game's log while it is shown or the
    /// game runs. Each look is a file's stamp; only a change reads more.
    pub fn watch_play_page(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK_EVERY).await;
                let Ok(look) =
                    this.update(cx, |this, _| this.instance.as_ref().map(|i| (i.home.clone(), this.thumbs.stamp)))
                else {
                    break;
                };
                let Some((home, stamp_was)) = look else { continue };
                let stamp = cx
                    .background_executor()
                    .spawn({
                        let home = home.clone();
                        async move { game::screenshots_stamp(&home) }
                    })
                    .await;
                let alive = this.update(cx, |this, cx| {
                    if stamp != stamp_was {
                        this.thumbs.stamp = stamp;
                        this.thumbs.settle = Some(Instant::now() + SETTLE);
                    }
                    if this.thumbs.settle.is_some_and(|until| Instant::now() < until) {
                        this.read_shots(cx);
                    }
                    this.follow_log(&home, cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// A game starts: its log takes the tab once it writes one; until then the program's words.
    pub fn log_restarts(&mut self) {
        self.log.clear();
        self.log_tail = None;
        self.log_since = Some(SystemTime::now());
    }

    /// Reads what the game's log gained, in the background.
    fn follow_log(&mut self, home: &std::path::Path, cx: &mut Context<Self>) {
        if self.log_tail.is_none() {
            if self.log_reading || !self.log_since.is_some_and(|at| game::wrote_log_since(home, at)) {
                return;
            }
            self.log_tail = Some(game::LogTail::new(home));
        }
        let shown = self.page == Page::Play && self.play_tab == PlayTab::Log;
        if !(shown || self.playing) || self.log.held() {
            return;
        }
        let Some(mut tail) = self.log_tail.take() else { return };
        self.log_reading = true;
        cx.spawn(async move |this, cx| {
            let (tail, read) = cx
                .background_executor()
                .spawn(async move {
                    let read = tail.read();
                    (tail, read)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.log_reading = false;
                this.log_tail = Some(tail);
                match read {
                    Some((true, lines)) => this.log.set(lines),
                    Some((false, lines)) => this.log.push(lines),
                    None => return,
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The page scrolled down to the log, whole in view (the shortcut and "Show log").
    pub fn show_whole_log(&mut self) {
        self.page_scroll.scroll_to_bottom();
    }

    /// A screenshot over the whole window: the wheel zooms about the pointer, dragging moves it,
    /// a double click fits it again; the window full screen, copy, show, open, delete.
    pub fn viewer_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let i = self.viewer.unwrap_or(0).min(self.shots.len().saturating_sub(1));
        let Some(shot) = self.shots.get(i).cloned() else {
            return div().into_any_element();
        };
        let (path, path2, path3, path4) = (shot.path.clone(), shot.path.clone(), shot.path.clone(), shot.path.clone());
        let zoom = self.viewer_zoom;
        let count = self.shots.len();
        let side = |id: &'static str, name: &'static str, enabled: bool| {
            div()
                .id(id)
                .size(px(44.))
                .flex_none()
                .rounded_full()
                .bg(rgb(S1()))
                .flex()
                .items_center()
                .justify_center()
                .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(rgb(S2()))))
                .when(!enabled, |d| d.opacity(0.3))
                .child(icon(name, 20., INK))
        };
        let tool = |id: &'static str, name: &'static str, words: SharedString| tip(icon_button(id, name, 34.), words);
        // The picture fitted to its place, times the wheel's zoom, moved by dragging.
        let vp = window.viewport_size();
        let (cw, ch) = (f32::from(vp.width) - 2. * (18. + 44. + 14.), f32::from(vp.height) - 56. - 18.);
        let (iw, ih) = image::image_dimensions(&path).map(|(w, h)| (w as f32, h as f32)).unwrap_or((1920., 1080.));
        let fit = (cw / iw).min(ch / ih);
        let (dw, dh) = (iw * fit * zoom, ih * fit * zoom);
        let max_x = ((dw - cw) / 2.).max(0.);
        let max_y = ((dh - ch) / 2.).max(0.);
        let (px_, py_) = (self.viewer_pan.0.clamp(-max_x, max_x), self.viewer_pan.1.clamp(-max_y, max_y));
        let center = (f32::from(vp.width) / 2., 56. + ch / 2.);
        let dragging = self.viewer_drag.is_some();
        let picture = div()
            .id("viewer-pic")
            .relative()
            .size_full()
            .overflow_hidden()
            .when(zoom > 1.01, |d| d.when(dragging, |d| d.cursor_grabbing()).when(!dragging, |d| d.cursor_grab()))
            .child(
                img(path.clone())
                    .absolute()
                    .left(px((cw - dw) / 2. + px_))
                    .top(px((ch - dh) / 2. + py_))
                    .w(px(dw))
                    .h(px(dh)),
            )
            .on_scroll(cx.listener(move |this, ev: &gpui::ScrollEvent, _, cx| {
                let steps = match ev.delta {
                    gpui::ScrollDelta::Lines(p) => p.y,
                    gpui::ScrollDelta::Pixels(p) => f32::from(p.y) / 60.,
                };
                let old = this.viewer_zoom;
                let new = (old * 1.15f32.powf(steps)).clamp(1., 8.);
                // Zoom about the pointer: the point under it stays under it.
                let (mx, my) = (f32::from(ev.position.x) - center.0, f32::from(ev.position.y) - center.1);
                let k = new / old;
                this.viewer_pan = ((this.viewer_pan.0 - mx) * k + mx, (this.viewer_pan.1 - my) * k + my);
                if new <= 1.001 {
                    this.viewer_pan = (0., 0.);
                }
                this.viewer_zoom = new;
                cx.notify();
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                    if ev.click_count >= 2 {
                        // A double click: fitted again, or twice as close at the pointer.
                        this.viewer_zoom = if this.viewer_zoom > 1.01 { 1. } else { 2. };
                        this.viewer_pan = (0., 0.);
                    } else {
                        this.viewer_drag = Some(ev.position);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                let Some(from) = this.viewer_drag else { return };
                if ev.pressed_button != Some(gpui::MouseButton::Left) {
                    this.viewer_drag = None;
                    return;
                }
                this.viewer_pan.0 += f32::from(ev.position.x - from.x);
                this.viewer_pan.1 += f32::from(ev.position.y - from.y);
                this.viewer_drag = Some(ev.position);
                cx.notify();
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| {
                    this.viewer_drag = None;
                    cx.notify();
                }),
            )
            .into_any_element();
        let name = shot.name.clone();
        div()
            .id("viewer")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(rgb(BG()))
            .occlude()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(56.))
                    .flex_none()
                    .pl(px(if cfg!(target_os = "macos") && !window.is_fullscreen() { 90. } else { 20. }))
                    .pr(px(14. + super::window_buttons_width(window)))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .on_mouse_down(gpui::MouseButton::Left, |_, window, _| window.start_window_move())
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .justify_center()
                            .window_control_area(gpui::WindowControlArea::Drag)
                            .flex()
                            .flex_col()
                            .child(text(13., INK).font_weight(FontWeight::MEDIUM).child(name))
                            .child(text(11.5, DIM).child(format!(
                                "{} · {:.1} MB · {} / {count}{}",
                                ago(shot.modified),
                                shot.size as f64 / 1e6,
                                i + 1,
                                if zoom > 1.01 { format!(" · {:.0}%", zoom * 100.) } else { String::new() }
                            ))),
                    )
                    .child(
                        tool(
                            "v-full",
                            if window.is_fullscreen() { "minimize-2" } else { "maximize-2" },
                            if window.is_fullscreen() { t("Leave full screen") } else { t("Full screen") },
                        )
                        .on_click(|_: &ClickEvent, window, _| window.toggle_fullscreen()),
                    )
                    .child(tool("v-copy", "copy", t("Copy")).on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            if let Ok(bytes) = std::fs::read(&path2) {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_image(&gpui::Image::from_bytes(
                                    gpui::ImageFormat::Png,
                                    bytes,
                                )));
                                this.toast(tr("Copied to the clipboard.").into_owned());
                            }
                        },
                    )))
                    .child(
                        tool("v-open", "external-link", t("Open in another app"))
                            .on_click(move |_: &ClickEvent, _, cx| cx.open_with_system(&path3)),
                    )
                    .child(
                        tool("v-reveal", "folder-open", t("Show in folder"))
                            .on_click(move |_: &ClickEvent, _, cx| cx.reveal_path(&path4)),
                    )
                    .child(tool("v-delete", "trash-2", t("Delete")).on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.ask = Some(Ask::new(
                                "Delete this screenshot?",
                                "",
                                "It goes to the trash; you can bring it back from there.",
                                "Delete",
                                move |this, cx| this.delete_shot(i, cx),
                            ));
                            cx.notify();
                        },
                    )))
                    .child(div().w(px(8.)))
                    .child(tool("v-close", "x", t("Close · Esc")).bg(rgb(S1())).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.viewer = None;
                            cx.notify();
                        },
                    ))),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .px(px(18.))
                    .pb(px(18.))
                    .child(side("prev", "chevron-left", i > 0).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.viewer = this.viewer.map(|i| i.saturating_sub(1));
                        this.viewer_zoom = 1.;
                        this.viewer_pan = (0., 0.);
                        cx.notify();
                    })))
                    .child(div().flex_1().h_full().min_w(px(0.)).rounded(px(10.)).overflow_hidden().child(picture))
                    .child(side("next", "chevron-right", i + 1 < count).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            let last = this.shots.len().saturating_sub(1);
                            this.viewer = this.viewer.map(|i| (i + 1).min(last));
                            this.viewer_zoom = 1.;
                            this.viewer_pan = (0., 0.);
                            cx.notify();
                        },
                    ))),
            )
            .into_any_element()
    }

    fn delete_shot(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(shot) = self.shots.get(i).cloned() else { return };
        let home = self.home.clone();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    let state = home.load();
                    let c = state.cli.filter(|c| c.present()).ok_or("Install Mors first.")?;
                    cli::Cli::new(c.program, &home)
                        .run_quiet(&["screenshots", "delete", &shot.name, "--instance", cli::INSTANCE])
                        .map(drop)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(()) => {
                        this.shots.retain(|s| s.path != shot.path);
                        this.viewer = (!this.shots.is_empty()).then(|| i.min(this.shots.len() - 1));
                        this.read_shots(cx);
                        this.toast(tr("The screenshot is in the trash.").into_owned());
                    }
                    Err(e) => this.toast(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn log_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (warns, errs) = (self.log.warnings, self.log.errors);
        // The count has a place of its own wide enough for it: a new warning moves nothing.
        let lv = |this: &Launcher,
                  id: &'static str,
                  label: SharedString,
                  count: Option<usize>,
                  level: LogLevel,
                  cx: &mut Context<Self>| {
            let count = count.map(|n| if n > 9999 { "9999+".to_owned() } else { n.to_string() });
            tab(id, label, this.log_level == level)
                .children(count.map(|n| div().min_w(px(30.)).text_color(rgb(FAINT)).child(n)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.log_level = level;
                    this.filter_log();
                    cx.notify();
                }))
        };
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(lv(self, "lv-all", t("All"), None, LogLevel::All, cx))
            .child(lv(self, "lv-warn", t("Warnings"), Some(warns), LogLevel::Warnings, cx))
            .child(lv(self, "lv-err", t("Errors"), Some(errs), LogLevel::Errors, cx))
            .child(
                div().ml(px(10.)).w(px(200.)).child(
                    self.log_search
                        .view("log-search", window, Some("search"))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            window.focus(&this.log_search.focus, cx);
                            cx.notify();
                        }))
                        .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                            if let Key::Changed | Key::Enter = this.log_search.key(ev, cx) {
                                this.filter_log();
                                cx.stop_propagation();
                            }
                            cx.notify();
                        })),
                ),
            )
            .child(div().w(px(6.)))
            .child({
                let dir = self.instance.as_ref().map(|i| i.home.join("logs"));
                tip(
                    icon_text_button("open-logs", "folder-open", t("Logs folder")),
                    t("latest.log and the crash reports"),
                )
                .on_click(move |_: &ClickEvent, _, cx| {
                    if let Some(d) = &dir {
                        cx.open_with_system(d);
                    }
                })
            })
    }

    /// The game's log with what the filter and the search leave of it.
    fn filter_log(&mut self) {
        let floor = match self.log_level {
            LogLevel::All => Level::Info,
            LogLevel::Warnings => Level::Warn,
            LogLevel::Errors => Level::Error,
        };
        let query = self.log_search.text.clone();
        self.log.filter(floor, &query);
    }

    fn log_view(&mut self, height: f32, cx: &mut Context<Self>) -> gpui::AnyElement {
        let empty = if self.log.is_empty() {
            t("The game's log shows here as soon as it starts.")
        } else {
            t("No line matches. Clear the search or pick All.")
        };
        let log_file = self.instance.as_ref().map(|i| game::log_path(&i.home));
        // The panel takes the room the row under it leaves.
        let panel = self.log_panel(Which::Game, height - 44., empty, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(panel)
            .child(
                div()
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(switch("follow", self.log.following()).on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    let on = !this.log.following();
                                    this.log.follow(on);
                                    cx.notify();
                                },
                            )))
                            .child(text(12.5, DIM).child(t("Follow new lines"))),
                    )
                    .child(div().flex_1())
                    .child(text(12., FAINT).mr(px(10.)).child(if cfg!(target_os = "macos") {
                        t("Select with the mouse, ⌘C copies")
                    } else {
                        t("Select with the mouse, Ctrl+C copies")
                    }))
                    .child(link("log-copy", t("Copy")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(this.log.copied()));
                        this.toast(tr("Copied to the clipboard.").into_owned());
                    })))
                    .child(link("log-save", t("Save…")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        let text_ = this.log.copied();
                        let dir = dirs_downloads();
                        let rx = cx.prompt_for_new_path(&dir, Some("mors-latest.log"));
                        cx.spawn(async move |this, cx| {
                            if let Ok(Ok(Some(path))) = rx.await {
                                let r = std::fs::write(&path, text_);
                                let _ = this.update(cx, |this, cx| {
                                    this.toast(match r {
                                        Ok(()) => trf("Saved to {path}", &[("path", &path.display().to_string())]),
                                        Err(e) => e.to_string(),
                                    });
                                    cx.notify();
                                });
                            }
                        })
                        .detach();
                    })))
                    .child(link("log-share", t("Share…")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.share_log(cx);
                    })))
                    .when_some(log_file, |d, f| {
                        d.child(
                            link("log-open", t("Open file"))
                                .on_click(move |_: &ClickEvent, _, cx| cx.open_with_system(&f)),
                        )
                    }),
            )
            .into_any_element()
    }

    /// Uploads the log to mclo.gs (after the player asked), the link copied.
    pub fn share_log(&mut self, cx: &mut Context<Self>) {
        let home = self.home.clone();
        self.toast(tr("Uploading the log to mclo.gs…").into_owned());
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    let state = home.load();
                    let cli = state.cli.filter(|c| c.present()).ok_or("Install Mors first.")?;
                    cli::Cli::new(cli.program, &home).share_log()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(link_) => {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(link_.clone()));
                        this.toast(trf("The link is copied: {link}", &[("link", &link_)]));
                    }
                    Err(e) => this.toast(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The version picker's menu: installed builds with their Minecraft versions, other available
    /// Minecraft versions to install in one click, and the link to all versions.
    fn version_menu(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let installed = self.installed.clone();
        let kept = self.kept.clone();
        let playing = self.playing;
        let mc_pill = |mc: String, active: bool| {
            div()
                .px(px(6.))
                .py(px(1.5))
                .rounded(px(5.))
                .bg(rgb(if active { S3() } else { S2() }))
                .text_size(px(10.5))
                .text_color(rgb(DIM))
                .child(mc)
        };
        let mut installed_games: HashSet<String> = HashSet::new();
        if let Some(v) = &installed {
            installed_games.insert(self.game_of(v));
        }
        for v in &kept {
            installed_games.insert(self.game_of(v));
        }
        // Newest Mors release for each Minecraft version that is not installed yet (up to 3, newest MC first).
        let mut other_games: Vec<(String, String, String)> = Vec::new();
        let mut seen_games: HashSet<String> = installed_games;
        for r in &self.releases {
            let Some(rv) = r.version() else { continue };
            let mc = r.game_version();
            if seen_games.insert(mc.clone()) {
                other_games.push((mc, rv.to_owned(), r.tag_name.clone()));
            }
        }
        other_games.sort_by(|a, b| manifest::version_key(&b.0).cmp(&manifest::version_key(&a.0)));
        other_games.truncate(3);

        let has_installed = installed.is_some() || !kept.is_empty();
        let mut panel = menu(300.)
            .when_some(installed, |d, v| {
                let mc = self.game_of(&v);
                d.child(
                    menu_item("ver-installed")
                        .bg(rgb(S2()))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(7.))
                                        .child(
                                            text(13., INK).font_weight(FontWeight::MEDIUM).child(format!("Mors {v}")),
                                        )
                                        .child(mc_pill(mc, true)),
                                )
                                .child(text(11.5, DIM).child(t("Selected|version"))),
                        )
                        .child(icon("check", 15., ACCENT)),
                )
            })
            .children(kept.into_iter().map(|v| {
                let mc = self.game_of(&v);
                let v2 = v.clone();
                menu_item(format!("ver-{v}"))
                    .when(self.busy && !playing, |d| d.opacity(0.4))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(7.))
                                    .child(text(13., INK).child(format!("Mors {v}")))
                                    .child(mc_pill(mc, false)),
                            )
                            .child(text(11.5, FAINT).child(if playing {
                                t("Start it as a second game")
                            } else {
                                t("Installed: switch to it")
                            })),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.menu = Menu::None;
                        if this.busy && !this.playing {
                            return;
                        }
                        let v = v2.clone();
                        if this.playing {
                            let extra = this.game_window_args(cx);
                            this.quiet(cx, move |h, tx| mors_launcher::flow::play_second(h, tx, &v, &extra));
                            return;
                        }
                        this.version_job = Some((v.clone(), "Switching…"));
                        this.start(cx, move |h, tx| mors_launcher::flow::activate(h, tx, &v));
                    }))
            }));
        if !other_games.is_empty() {
            if has_installed {
                panel = panel.child(div().h(px(1.)).mx(px(8.)).my(px(4.)).bg(rgb(S2())));
            }
            panel = panel
                .child(div().px(px(10.)).pt(px(2.)).pb(px(4.)).child(text(11., FAINT).child(if has_installed {
                    t("Other Minecraft versions")
                } else {
                    t("Minecraft versions")
                })))
                .children(other_games.into_iter().map(|(mc, rv, tag)| {
                    let mc_click = mc.clone();
                    let rv_click = rv.clone();
                    let tag_click = tag.clone();
                    menu_item(format!("ver-mc-{mc}"))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(7.))
                                        .child(text(13., INK).child(format!("Minecraft {mc}")))
                                        .child(mc_pill(format!("Mors {rv}"), false)),
                                )
                                .child(text(11.5, FAINT).child(if self.busy || playing {
                                    t("Open on Versions")
                                } else {
                                    t("Install")
                                })),
                        )
                        .child(icon("download", 14., DIM))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.menu = Menu::None;
                            if this.busy || this.playing {
                                this.launcher_notes = false;
                                this.game_filter = Some(mc_click.clone());
                                this.release_selected = Some(tag_click.clone());
                                this.set_page(Page::Versions);
                                cx.notify();
                                return;
                            }
                            let tag = tag_click.clone();
                            this.version_job = Some((rv_click.clone(), "Getting ready…"));
                            this.start(cx, move |h, tx| mors_launcher::flow::install_tag(h, tx, &tag));
                        }))
                }));
        }
        panel.child(div().h(px(1.)).mx(px(8.)).my(px(4.)).bg(rgb(S2()))).child(
            menu_item("ver-all")
                .text_color(rgb(DIM))
                .child(icon("history", 15., DIM))
                .child(t("All versions…"))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.game_filter = None;
                    this.set_page(Page::Versions);
                    cx.notify();
                })),
        )
    }

    /// "···": the game folder, a desktop shortcut, sharing the log.
    fn more_menu(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let game_dir = self.instance.as_ref().map(|i| i.home.clone());
        menu(280.)
            .when_some(game_dir, |d, dir| {
                d.child(
                    menu_item("more-folder")
                        .child(icon("folder", 15., DIM))
                        .child(two_lines(t("Open the game folder"), Some(t("Worlds, screenshots, logs"))))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.menu = Menu::None;
                            cx.open_with_system(&dir);
                        })),
                )
            })
            .child(
                menu_item("more-shortcut")
                    .child(icon("monitor", 15., DIM))
                    .child(two_lines(t("Desktop shortcut"), Some(t("Plays Mors in one click"))))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.menu = Menu::None;
                        cx.spawn(async move |this, cx| {
                            let r = cx
                                .background_executor()
                                .spawn(async move { mors_launcher::shortcut::make().map(drop) })
                                .await;
                            let _ = this.update(cx, |this, cx| {
                                this.toast(match r {
                                    Ok(()) => tr("The shortcut is on the desktop.").into_owned(),
                                    Err(e) => e,
                                });
                                cx.notify();
                            });
                        })
                        .detach();
                    })),
            )
            .child(
                menu_item("more-share")
                    .child(icon("share-2", 15., DIM))
                    .child(two_lines(t("Share the last log"), Some(t("Uploads it to mclo.gs, the link copied"))))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.menu = Menu::None;
                        this.share_log(cx);
                    })),
            )
    }
}

pub fn status_words_pub(status: &str) -> SharedString {
    status_words(status)
}

/// A step's words in the window's language (the ones with a version in them too).
fn status_words(status: &str) -> SharedString {
    for (prefix, key) in [
        ("Downloading Mors ", "Downloading Mors {v}…"),
        ("Downloading Horizon's launcher ", "Downloading Horizon's program {v}…"),
    ] {
        if let Some(v) = status.strip_prefix(prefix) {
            return trf(key, &[("v", v.trim_end_matches('…'))]).into();
        }
    }
    t(status)
}

/// The Morse line, lit one sign after another, while the game opens.
fn morse() -> gpui::Div {
    morse_in(INK)
}

/// The Morse line in amber: Mors' "something is on its way" (Wardrobe, installs).
pub fn morse_dots() -> gpui::Div {
    morse_in(ACCENT)
}

fn morse_in(color: u32) -> gpui::Div {
    let total: usize = MORSE.iter().map(|l| l.len()).sum();
    let mut row = div().flex().items_center().gap(px(3.));
    let mut n = 0;
    for (li, letter) in MORSE.iter().enumerate() {
        if li > 0 {
            row = row.child(div().w(px(6.)));
        }
        for &dash in letter.iter() {
            let i = n;
            n += 1;
            row = row.child(
                div().h(px(3.)).w(px(if dash { 11. } else { 3. })).rounded(px(2.)).bg(rgb(color)).with_animation(
                    ("morse", i),
                    Animation::new(Duration::from_millis(2400)).repeat(),
                    move |d, delta| {
                        let lit = (delta * total as f32) as usize;
                        d.opacity(if lit == i || lit == i + 1 { 1. } else { 0.25 })
                    },
                ),
            );
        }
    }
    row
}

pub fn ago(when: SystemTime) -> String {
    let secs = SystemTime::now().duration_since(when).map(|d| d.as_secs()).unwrap_or(0);
    let ru = i18n::is_ru();
    let (n, unit) = match secs {
        0..=59 => return tr("just now").into_owned(),
        60..=3599 => (secs / 60, if ru { "мин" } else { "min" }),
        3600..=86_399 => (secs / 3600, if ru { "ч" } else { "h" }),
        _ => {
            let d = secs / 86_400;
            let w = if ru {
                i18n::plural_ru(d, "день", "дня", "дней")
            } else if d == 1 {
                "day"
            } else {
                "days"
            };
            (d, w)
        }
    };
    if ru { format!("{n} {unit} назад") } else { format!("{n} {unit} ago") }
}

fn dirs_downloads() -> std::path::PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    home.join("Downloads")
}
