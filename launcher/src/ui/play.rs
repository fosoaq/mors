//! The Play page: the version, the time played and who plays now, the button that knows the next
//! step, then the screenshots and the game's log.

use super::{field::Key, t, theme::*, Ask, Launcher, LogLevel, Menu, Page, PlayTab, SIDE_W, TITLE_H};
use gpui::{
    div, img, prelude::*, px, rgb, Animation, AnimationExt, ClickEvent, Context, FontWeight, KeyDownEvent, ObjectFit,
    SharedString, Window,
};
use mors_launcher::{
    cli, manifest, flow,
    game::{self, Level},
    i18n::{self, tr, trf},
    settings::{GameWindow, HoleLayout},
};
use std::time::{Duration, SystemTime};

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
    gpui::linear_gradient(angle, gpui::linear_color_stop(dim_rgba(BG(), from), start), gpui::linear_color_stop(dim_rgba(BG(), to), end))
}

/// MORS in Morse: −− −−− ·−· ··· (true = dash), a gap between letters.
const MORSE: &[&[bool]] = &[&[true, true], &[true, true, true], &[false, true, false], &[false, false, false]];

/// What the Play page holds besides its picture, above and under the log; the log's least height.
const LOG_ABOVE: f32 = 186.;
const LOG_MIN: f32 = 240.;

impl Launcher {
    pub fn press_primary(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.nb.running || self.starting_account.is_some() {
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
        let size = |w: f32, h: f32| vec!["--width".to_owned(), (w.round() as u32).to_string(), "--height".to_owned(), (h.round() as u32).to_string()];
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

    /// The button and what it says now.
    fn primary_view(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        if self.nb.running {
            return quiet_big("primary").text_size(px(13.5)).child(t("Building…")).into_any_element();
        }
        if self.starting_account.is_some() {
            if self.progress.is_none() && (self.status.is_empty() || self.status.contains("Starting")) {
                return quiet_big("primary").child(morse()).into_any_element();
            }
            return quiet_big("primary").text_size(px(13.5)).child(status_words(&self.status)).into_any_element();
        }
        if self.busy {
            let label = if self.status.is_empty() { t("Working…") } else { status_words(&self.status) };
            return quiet_big("primary").text_size(px(13.5)).child(label).into_any_element();
        }
        let label = if self.installed.is_none() {
            t("Install")
        } else if self.offers_update() {
            t("Update")
        } else if !self.has_playable_account() {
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
            pill.child(text(11.5, FAINT).child(elapsed))
                .child(
                    tip(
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
                    ),
                )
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
        if self.has_playable_account() && !self.offers_update() {
            if let Some(line) = self.pending_line(cx) {
                return line;
            }
        }
        self.update_line(cx)
    }

    /// The newer release under the button: coming down, waiting for the game to close, offered,
    /// or just come in.
    fn update_line(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let on_its_way = |words: String| div().flex().items_center().gap(px(12.)).child(morse_dots()).child(text(12.5, DIM).child(words)).into_any_element();
        if let Some(v) = &self.applying {
            return on_its_way(trf("Installing Mors {v}…", &[("v", v)]));
        }
        if let Some(words) = self.updating.as_ref().map(updating_words) {
            return on_its_way(words);
        }
        let row = || div().flex().items_center().gap(px(2.));
        let notes = |id: &'static str, version: String, cx: &mut Context<Self>| {
            link(id, t("What's new")).text_size(px(12.5)).text_color(rgb(ACCENT)).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.open_notes(&version);
                cx.notify();
            }))
        };
        if let Some(new) = self.pending().map(str::to_owned) {
            if let Some((_, why)) = self.update_failed.as_ref().filter(|(v, _)| *v == new) {
                return div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(4.))
                    .child(text(12.5, BAD).max_w(px(620.)).child(trf("Mors {v} was not installed: {why}", &[("v", &new), ("why", why)])))
                    .child(link("update-again", t("Try again")).ml(px(-8.)).text_size(px(12.5)).text_color(rgb(ACCENT)).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.ask_update(cx))))
                    .into_any_element();
            }
            if self.waiting.as_deref() == Some(new.as_str()) && !self.offers_update() {
                return text(12.5, DIM).child(trf("Mors {v} is downloaded: it installs when the game closes.", &[("v", &new)])).into_any_element();
            }
            let size = self.releases.iter().find(|r| r.version() == Some(new.as_str())).and_then(|r| r.package_size(manifest::platform()));
            let mut words = trf("Mors {new} is out.", &[("new", &new)]);
            if let Some(size) = size.filter(|_| self.offers_update() && self.waiting.is_none()) {
                words = format!("{words} {}", trf("{size} MB to download.", &[("size", &format!("{:.0}", size as f64 / 1e6))]));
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
                line = line.child(link("update-anyway", t("Update")).text_size(px(12.5)).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.ask_update(cx))));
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
        if self.since.is_none() && self.instance.as_ref().is_none_or(|i| i.played_secs == 0 && i.last_played_ms.is_none()) {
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
        row.px(px(16.))
            .py(px(10.))
            .rounded(px(12.))
            .bg(rgb(S1()))
            .into_any_element()
    }

    pub fn play_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The mods that wait for a build change the button: know them without the Library opened.
        self.watch_folders(cx);
        if !self.mods.loaded {
            self.mods_reload(cx);
        }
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
            .gap(px(10.))
            .child(text(13., INK).child(match &self.installed {
                Some(v) => format!("Mors {v}"),
                None => tr("No version yet").into_owned(),
            }))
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
            .child(icon_tab("tab-shots", "image", t("Screenshots"), self.play_tab == PlayTab::Shots).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.play_tab = PlayTab::Shots;
                    this.refresh_shots();
                    cx.notify();
                },
            )))
            .child(icon_tab("tab-log", "scroll-text", t("Log"), self.play_tab == PlayTab::Log).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.play_tab = PlayTab::Log;
                    if !this.playing {
                        if let Some(i) = &this.instance {
                            this.log = game::read_log(&i.home, 5000);
                        }
                    }
                    cx.notify();
                },
            )))
            .when(self.has_build_log(), |d| {
                d.child(icon_tab("tab-build", "box", t("Build"), self.play_tab == PlayTab::Build).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.play_tab = PlayTab::Build;
                    cx.notify();
                })))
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
                .child(div().font_family(LOGO).font_weight(FontWeight::BOLD).text_size(px(title)).line_height(px(title * 1.15)).text_color(rgb(INK)).child(name))
                .child(text(13.5, DIM).child(t("A client for Horizon"))),
        );
        // The log scrolls by itself, so it takes what the window has left under the tabs (the
        // buttons, the tabs and the page's foot are `LOG_ABOVE`), never less than a few lines.
        let below = match self.play_tab {
            PlayTab::Shots => self.shots_view(window, cx).into_any_element(),
            PlayTab::Log => {
                let left = (page_h - hero_h - LOG_ABOVE).max(LOG_MIN);
                div().h(px(left)).flex().flex_col().child(self.log_view(window, cx)).into_any_element()
            }
            PlayTab::Build => {
                let left = (page_h - hero_h - LOG_ABOVE).max(LOG_MIN);
                div().h(px(left)).flex().flex_col().child(self.build_log_view(cx)).into_any_element()
            }
        };
        if let Some(at) = self.page_pin.take() {
            self.page_scroll.set_offset(at);
        }
        self.page_rest = self.page_scroll.offset();
        let content = div()
            .id("play-page")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.page_scroll)
            .pb(px(28.))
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
                                d.child(gpui::deferred(div().absolute().top(px(52.)).left_0().child(self.version_menu(cx))).with_priority(1))
                            }))
                            .child(div().relative().child(more).when(self.menu == Menu::More, |d| {
                                d.child(gpui::deferred(div().absolute().top(px(52.)).left_0().child(self.more_menu(cx))).with_priority(1))
                            }))
                            .child(div().flex_1())
                            .child(self.facts()),
                    )
                    .child(self.running_sessions_bar(cx))
                    .child(self.under_button(cx)),
            )
            .child(
                div()
                    .px(px(44.))
                    .mt(px(34.))
                    .mb(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(tabs)
                    .child(div().flex_1())
                    .child(header_right),
            )
            .child(div().px(px(44.)).child(below));
        // Behind the whole page: the picture stays while the page scrolls over it.
        div()
            .relative()
            .size_full()
            .when(full, |d| {
                d.child(
                    img(picture)
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                )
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

    fn shots_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.shots.is_empty() {
            return div()
                .pt(px(10.))
                .child(text(13., FAINT).child(t("No screenshots yet. Press F2 in the game.")))
                .into_any_element();
        }
        let cols = self.shot_cols(window);
        let gap = 10.;
        let content = f32::from(window.viewport_size().width) - SIDE_W - 88.;
        let cell_h = ((content - gap * (cols as f32 - 1.)) / cols as f32 / self.shot_aspect).floor();
        // Whole rows only.
        let shown = self.shots_shown.div_ceil(cols).max(1) * cols;
        let shown = shown.min(self.shots.len());
        let cells = self.shots.iter().take(shown).enumerate().map(|(i, s)| {
            let picture = self.thumbs.get(&s.path).cloned();
            div()
                .id(("shot", i))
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
        }).collect::<Vec<_>>();
        let rest = self.shots.len() - shown;
        let more = cols * 4;
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().grid().grid_cols(cols as u16).gap(px(gap)).children(cells))
            .when(rest > 0, |d| {
                d.child(
                    div().flex().child(
                        button("shots-more", trf("Show {count} more", &[("count", &rest.min(more).to_string())])).on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                let cols = this.shot_cols(window);
                                this.shots_shown = this.shots_shown.div_ceil(cols) * cols + cols * 4;
                                this.make_thumbs(cx);
                                cx.notify();
                            },
                        )),
                    ),
                )
            })
            .into_any_element()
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
            .child(img(path.clone()).absolute().left(px((cw - dw) / 2. + px_)).top(px((ch - dh) / 2. + py_)).w(px(dw)).h(px(dh)))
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
                    .child(tool("v-copy", "copy", t("Copy")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Ok(bytes) = std::fs::read(&path2) {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_image(&gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes)));
                            this.toast(tr("Copied to the clipboard.").into_owned());
                        }
                    })))
                    .child(tool("v-open", "external-link", t("Open in another app")).on_click(move |_: &ClickEvent, _, cx| cx.open_with_system(&path3)))
                    .child(tool("v-reveal", "folder-open", t("Show in folder")).on_click(move |_: &ClickEvent, _, cx| cx.reveal_path(&path4)))
                    .child(
                        tool("v-delete", "trash-2", t("Delete"))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.ask = Some(Ask::new(
                                    "Delete this screenshot?",
                                    "",
                                    "It goes to the trash; you can bring it back from there.",
                                    "Delete",
                                    move |this, cx| this.delete_shot(i, cx),
                                ));
                                cx.notify();
                            })),
                    )
                    .child(div().w(px(8.)))
                    .child(
                        tool("v-close", "x", t("Close · Esc"))
                            .bg(rgb(S1()))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.viewer = None;
                                cx.notify();
                            })),
                    ),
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
                    .child(side("next", "chevron-right", i + 1 < count).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        let last = this.shots.len().saturating_sub(1);
                        this.viewer = this.viewer.map(|i| (i + 1).min(last));
                        this.viewer_zoom = 1.;
                        this.viewer_pan = (0., 0.);
                        cx.notify();
                    }))),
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
                    cli::Cli::new(c.program, &home).run_quiet(&["screenshots", "delete", &shot.name, "--instance", cli::INSTANCE]).map(drop)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(()) => {
                        this.refresh_shots();
                        if this.shots.is_empty() {
                            this.viewer = None;
                        } else {
                            this.viewer = Some(i.min(this.shots.len() - 1));
                        }
                        this.toast(tr("The screenshot is in the trash.").into_owned());
                    }
                    Err(e) => this.toast(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn visible_log(&self) -> Vec<(Level, String)> {
        let floor = match self.log_level {
            LogLevel::All => Level::Info,
            LogLevel::Warnings => Level::Warn,
            LogLevel::Errors => Level::Error,
        };
        let q = self.log_search.text.to_lowercase();
        self.log
            .iter()
            .map(|l| (game::level(l), l))
            .filter(|(lv, l)| *lv >= floor && (q.is_empty() || l.to_lowercase().contains(&q)))
            .map(|(lv, l)| (lv, l.clone()))
            .collect()
    }

    fn log_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let warns = self.log.iter().filter(|l| game::level(l) == Level::Warn).count();
        let errs = self.log.iter().filter(|l| game::level(l) == Level::Error).count();
        let lv = |this: &Launcher, id: &'static str, label: SharedString, level: LogLevel, cx: &mut Context<Self>| {
            tab(id, label, this.log_level == level).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.log_level = level;
                cx.notify();
            }))
        };
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(lv(self, "lv-all", t("All"), LogLevel::All, cx))
            .child(lv(self, "lv-warn", format!("{} {warns}", tr("Warnings")).into(), LogLevel::Warnings, cx))
            .child(lv(self, "lv-err", format!("{} {errs}", tr("Errors")).into(), LogLevel::Errors, cx))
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
                                cx.stop_propagation();
                            }
                            cx.notify();
                        })),
                ),
            )
            .child(div().w(px(6.)))
            .child({
                let dir = self.instance.as_ref().map(|i| i.home.join("logs"));
                tip(icon_text_button("open-logs", "folder-open", t("Logs folder")), t("latest.log and the crash reports"))
                    .on_click(move |_: &ClickEvent, _, cx| {
                        if let Some(d) = &dir {
                            cx.open_with_system(d);
                        }
                    })
            })
    }

    fn log_view(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.playing {
            let launched = self.since.map(|s| std::time::SystemTime::now() - s.elapsed());
            if let Some(i) = self.instance.as_ref().filter(|i| launched.is_some_and(|at| game::wrote_log_since(&i.home, at))) {
                let fresh = game::read_log(&i.home, 5000);
                if !fresh.is_empty() {
                    self.log = fresh;
                }
            }
        }
        let lines = self.visible_log();
        let empty = lines.is_empty();
        let shown: Vec<_> = lines.iter().rev().take(400).rev().cloned().collect();
        let all_text = lines.iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>().join("\n");
        let save_text = all_text.clone();
        let log_file = self.instance.as_ref().map(|i| game::log_path(&i.home));
        let rows = shown.into_iter().map(|(lv, l)| {
            // A long line wraps: the panel scrolls only up and down.
            div()
                .w_full()
                .text_color(rgb(match lv {
                    Level::Error => BAD,
                    Level::Warn => WARN,
                    Level::Info => DIM,
                }))
                .child(l)
        });
        // The window's own, so a redraw leaves the place the player scrolled to.
        let scroll = self.log_scroll.clone();
        if self.log_follow {
            scroll.scroll_to_bottom();
        }
        div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .id("log")
                    .flex_1()
                    .min_h(px(0.))
                    .rounded(px(12.))
                    .bg(rgb(S1()))
                    .px(px(16.))
                    .py(px(12.))
                    .font_family(MONO)
                    .text_size(px(11.5))
                    .line_height(px(19.))
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    // The wheel turned up: the player is reading, so following stops.
                    .on_scroll(cx.listener(|this, ev: &gpui::ScrollEvent, _, cx| {
                        // The log takes the wheel: the page behind it must not move with it.
                        cx.stop_propagation();
                        this.page_pin = Some(this.page_rest);
                        let up = match ev.delta {
                            gpui::ScrollDelta::Lines(p) => p.y > 0.,
                            gpui::ScrollDelta::Pixels(p) => f32::from(p.y) > 0.,
                        };
                        if up && this.log_follow {
                            this.log_follow = false;
                            cx.notify();
                        }
                    }))
                    .when(empty, |d| {
                        d.child(text(12.5, FAINT).font_family(UI).child(if self.log.is_empty() {
                            t("The game's log shows here as soon as it starts.")
                        } else {
                            t("No line matches. Clear the search or pick All.")
                        }))
                    })
                    .children(rows),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(switch("follow", self.log_follow).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.log_follow = !this.log_follow;
                                cx.notify();
                            })))
                            .child(text(12.5, DIM).child(t("Follow new lines"))),
                    )
                    .child(div().flex_1())
                    .child(link("log-copy", t("Copy")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(all_text.clone()));
                        this.toast(tr("Copied to the clipboard.").into_owned());
                    })))
                    .child(link("log-save", t("Save…")).on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        let text_ = save_text.clone();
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
                        d.child(link("log-open", t("Open file")).on_click(move |_: &ClickEvent, _, cx| cx.open_with_system(&f)))
                    }),
            )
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

    /// The version picker's menu: the installed version, and the way to the others.
    fn version_menu(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let installed = self.installed.clone();
        let kept = self.kept.clone();
        let playing = self.playing;
        menu(260.)
            .when_some(installed, |d, v| {
                d.child(
                    menu_item("ver-installed")
                        .bg(rgb(S2()))
                        .child(two_lines(format!("Mors {v}"), Some(t("Selected|version"))))
                        .child(div().flex_1())
                        .child(icon("check", 15., ACCENT)),
                )
            })
            .children(kept.into_iter().map(|v| {
                let v2 = v.clone();
                menu_item(format!("ver-{v}"))
                    .when(self.busy && !playing, |d| d.opacity(0.4))
                    .child(two_lines(
                        format!("Mors {v}"),
                        Some(if playing { t("Start it as a second game") } else { t("Installed: switch to it") }),
                    ))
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
            }))
            .child(menu_item("ver-all").text_color(rgb(DIM)).child(icon("history", 15., DIM)).child(t("All versions…")).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.set_page(Page::Versions);
                    cx.notify();
                },
            )))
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
            .child(menu_item("more-shortcut").child(icon("monitor", 15., DIM)).child(two_lines(t("Desktop shortcut"), Some(t("Plays Mors in one click")))).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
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
                }),
            ))
            .child(menu_item("more-share").child(icon("share-2", 15., DIM)).child(two_lines(t("Share the last log"), Some(t("Uploads it to mclo.gs, the link copied")))).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.menu = Menu::None;
                    this.share_log(cx);
                }),
            ))
    }
}

pub fn status_words_pub(status: &str) -> SharedString {
    status_words(status)
}

/// A step's words in the window's language (the ones with a version in them too).
fn status_words(status: &str) -> SharedString {
    for (prefix, key) in [("Downloading Mors ", "Downloading Mors {v}…"), ("Downloading Horizon's launcher ", "Downloading Horizon's program {v}…")] {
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
                div()
                    .h(px(3.))
                    .w(px(if dash { 11. } else { 3. }))
                    .rounded(px(2.))
                    .bg(rgb(color))
                    .with_animation(("morse", i), Animation::new(Duration::from_millis(2400)).repeat(), move |d, delta| {
                        let lit = (delta * total as f32) as usize;
                        d.opacity(if lit == i || lit == i + 1 { 1. } else { 0.25 })
                    }),
            );
        }
    }
    row
}


/// How far the download of a newer release is, in words.
pub fn updating_words(u: &super::Updating) -> String {
    if u.unpacking {
        trf("Unpacking Mors {v}…", &[("v", &u.version)])
    } else if u.total > 0 {
        trf(
            "Downloading Mors {v} · {done} of {total} MB",
            &[("v", &u.version), ("done", &format!("{:.0}", u.done as f64 / 1e6)), ("total", &format!("{:.0}", u.total as f64 / 1e6))],
        )
    } else {
        trf("Downloading Mors {v}…", &[("v", &u.version)])
    }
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
            let w = if ru { i18n::plural_ru(d, "день", "дня", "дней") } else if d == 1 { "day" } else { "days" };
            (d, w)
        }
    };
    if ru {
        format!("{n} {unit} назад")
    } else {
        format!("{n} {unit} ago")
    }
}

fn dirs_downloads() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(std::path::PathBuf::from).unwrap_or_default();
    home.join("Downloads")
}
