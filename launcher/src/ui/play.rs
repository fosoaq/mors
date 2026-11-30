//! The Play page: the version, the time played and who plays now, the button that knows the next
//! step, then the screenshots and the game's log.

use super::{field::Key, t, theme::*, Launcher, LogLevel, Menu, Page, PlayTab, STATS_LINK};
use gpui::{
    div, img, prelude::*, px, rgb, Animation, AnimationExt, ClickEvent, Context, FontWeight, KeyDownEvent, ObjectFit,
    SharedString, Window,
};
use mors_launcher::{
    cli, flow,
    game::{self, Level},
    i18n::{self, tr, trf},
    stats,
};
use std::time::{Duration, SystemTime};

/// MORS in Morse: −− −−− ·−· ··· (true = dash), a gap between letters.
const MORSE: &[&[bool]] = &[&[true, true], &[true, true, true], &[false, true, false], &[false, false, false]];

impl Launcher {
    pub fn press_primary(&mut self, cx: &mut Context<Self>) {
        if self.playing {
            if let Some(pid) = self.pid {
                self.stopping = true;
                cli::stop(pid);
            }
            return;
        }
        if self.busy {
            return;
        }
        match (&self.installed, &self.newest) {
            (None, _) => self.start(cx, flow::install),
            (Some(_), Some((_, false))) => self.start(cx, flow::install),
            (Some(_), _) if self.account.is_none() => self.start(cx, flow::sign_in),
            (Some(_), _) => {
                self.starting = true;
                self.start(cx, flow::play);
            }
        }
    }

    fn play_anyway(&mut self, cx: &mut Context<Self>) {
        if !self.busy && !self.playing && self.account.is_some() {
            self.starting = true;
            self.start(cx, flow::play);
        }
    }

    /// The button and what it says now.
    fn primary_view(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        if self.playing {
            return quiet_big("primary")
                .cursor_pointer()
                .hover(|s| s.bg(rgb(S3)))
                .child(t("Close the game"))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.press_primary(cx)))
                .into_any_element();
        }
        if self.starting && self.busy && self.progress.is_none() && self.status.contains("Starting") {
            return quiet_big("primary").child(morse()).into_any_element();
        }
        if self.busy {
            let label = if self.status.is_empty() { t("Working…") } else { status_words(&self.status) };
            return quiet_big("primary").text_size(px(13.5)).child(label).into_any_element();
        }
        let label = match (&self.installed, &self.newest) {
            (None, _) => t("Install"),
            (Some(_), Some((_, false))) => t("Update"),
            (Some(_), _) if self.account.is_none() => t("Sign in with Microsoft"),
            (Some(_), _) => t("Play"),
        };
        primary("primary", label)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.press_primary(cx)))
            .into_any_element()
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
        if let (Some(v), Some((n, false))) = (&self.installed, &self.newest) {
            let v = v.clone();
            return div()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(text(12.5, DIM).child(trf("Mors {new} is out.", &[("new", n)])))
                .child(
                    link("notes-new", t("What's new"))
                        .text_size(px(12.5))
                        .text_color(rgb(ACCENT))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.release_selected = None;
                            this.set_page(Page::Versions);
                            cx.notify();
                        })),
                )
                .when(self.account.is_some(), |d| {
                    d.child(
                        link("play-old", trf("Play {version} instead", &[("version", &v)]))
                            .text_size(px(12.5))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.play_anyway(cx))),
                    )
                })
                .into_any_element();
        }
        div().into_any_element()
    }

    /// The facts under the buttons: when you last played, for how long, who plays now.
    fn facts(&self) -> gpui::AnyElement {
        let mut row = div().flex().flex_wrap().gap_x(px(40.)).gap_y(px(14.));
        if let Some(since) = self.since {
            row = row.child(fact(t("In the game now"), i18n::played(since.elapsed().as_secs())));
        } else if let Some(ms) = self.instance.as_ref().and_then(|i| i.last_played_ms) {
            row = row.child(fact(t("Last played"), ago(SystemTime::UNIX_EPOCH + Duration::from_millis(ms))));
        }
        if let Some(i) = self.instance.as_ref().filter(|i| i.played_secs > 0) {
            row = row.child(fact(t("Play time"), i18n::played(i.played_secs)));
        }
        if let Some(n) = self.playing_now {
            row = row.child(
                tip(
                    div()
                        .id("playing-now")
                        .cursor_pointer()
                        .child(fact(t("Playing Horizon now"), stats::thousands(n)))
                        .on_click(|_: &ClickEvent, _, cx| cx.open_url(STATS_LINK)),
                    t("Horizon's own count, every minute. Opens its statistics."),
                ),
            );
        }
        if let Some(n) = self.on_smp {
            row = row.child(fact(t("On Horizon SMP"), stats::thousands(n)));
        }
        row.into_any_element()
    }

    pub fn play_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let version_pick = div()
            .id("version-pick")
            .h(px(46.))
            .px(px(14.))
            .rounded(px(11.))
            .bg(rgb(if self.menu == Menu::Version { S2 } else { S1 }))
            .hover(|s| s.bg(rgb(S2)))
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
        let game_dir = self.instance.as_ref().map(|i| i.home.clone());
        let folder = icon_text_button("open-game", "folder", t("Game folder"))
            .h(px(46.))
            .px(px(16.))
            .rounded(px(11.))
            .on_click(move |_: &ClickEvent, _, cx| {
                if let Some(d) = &game_dir {
                    cx.open_with_system(d);
                }
            });
        let more = tip(
            div()
                .id("more")
                .size(px(46.))
                .rounded(px(11.))
                .bg(rgb(if self.menu == Menu::More { S2 } else { S1 }))
                .hover(|s| s.bg(rgb(S2)))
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
        let shots_label = if self.shots.is_empty() {
            t("Screenshots")
        } else {
            format!("{} {}", tr("Screenshots"), self.shots.len()).into()
        };
        let tabs = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(tab("tab-shots", shots_label, self.play_tab == PlayTab::Shots).child(icon("image", 14., DIM)).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.play_tab = PlayTab::Shots;
                    this.refresh_shots();
                    cx.notify();
                },
            )))
            .child(tab("tab-log", t("Log"), self.play_tab == PlayTab::Log).child(icon("scroll-text", 14., DIM)).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.play_tab = PlayTab::Log;
                    if !this.playing {
                        if let Some(i) = &this.instance {
                            this.log = game::read_log(&i.home, 5000);
                        }
                    }
                    cx.notify();
                },
            )));
        let below = match self.play_tab {
            PlayTab::Shots => self.shots_view(cx).into_any_element(),
            PlayTab::Log => self.log_view(window, cx).into_any_element(),
        };
        let header_right = match self.play_tab {
            PlayTab::Shots => self.shots_folder(cx).into_any_element(),
            PlayTab::Log => self.log_filters(window, cx).into_any_element(),
        };
        let name = match &self.installed {
            Some(v) => format!("Mors {v}"),
            None => "Mors".into(),
        };
        let hero = div()
            .relative()
            .h(px(236.))
            .flex_none()
            .child(
                img(self.hole.clone())
                    .absolute()
                    .top(px(-6.))
                    .right(px(-36.))
                    .w(px(560.))
                    .h(px(242.))
                    .object_fit(ObjectFit::Contain),
            )
            .child(
                div()
                    .absolute()
                    .top(px(44.))
                    .left_0()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().font_family(LOGO).font_weight(FontWeight::BOLD).text_size(px(34.)).text_color(rgb(INK)).child(name))
                    .child(text(13.5, DIM).child(t("A client for Horizon · Minecraft 26.3"))),
            );
        div()
            .id("play-page")
            .size_full()
            .overflow_y_scroll()
            .px(px(44.))
            .pb(px(28.))
            .flex()
            .flex_col()
            .child(hero)
            .child(
                div()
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
                            .child(folder)
                            .child(div().relative().child(more).when(self.menu == Menu::More, |d| {
                                d.child(gpui::deferred(div().absolute().top(px(52.)).left_0().child(self.more_menu(cx))).with_priority(1))
                            })),
                    )
                    .child(self.under_button(cx)),
            )
            .child(div().mt(px(26.)).child(self.facts()))
            .child(div().mt(px(34.)).mb(px(14.)).flex().items_center().gap(px(16.)).child(tabs).child(div().flex_1()).child(header_right))
            .child(below)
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

    fn shots_view(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.shots.is_empty() {
            return div()
                .pt(px(10.))
                .child(text(13., FAINT).child(t("No screenshots yet. Press F2 in the game.")))
                .into_any_element();
        }
        let shown = self.shots_shown.min(self.shots.len());
        let cells = self.shots.iter().take(shown).enumerate().map(|(i, s)| {
            let picture = self.thumbs.get(&s.path).cloned();
            div()
                .id(("shot", i))
                .h(px(150.))
                .rounded(px(10.))
                .overflow_hidden()
                .bg(rgb(S2))
                .cursor_pointer()
                .hover(|s| s.opacity(0.85))
                .when_some(picture, |d, p| d.child(img(p).size_full().object_fit(ObjectFit::Cover)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.viewer = Some(i);
                    this.viewer_zoom = false;
                    this.viewer_confirm = false;
                    cx.notify();
                }))
        }).collect::<Vec<_>>();
        let rest = self.shots.len() - shown;
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().grid().grid_cols(3).gap(px(10.)).children(cells))
            .when(rest > 0, |d| {
                d.child(
                    div().flex().child(
                        button("shots-more", trf("Show {count} more", &[("count", &rest.min(30).to_string())])).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.shots_shown += 30;
                                this.make_thumbs(cx);
                                cx.notify();
                            },
                        )),
                    ),
                )
            })
            .into_any_element()
    }

    /// A screenshot over the whole window: fitted or at its own size (Space or a click), the
    /// window full screen, copy, show, open, delete.
    pub fn viewer_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let i = self.viewer.unwrap_or(0).min(self.shots.len().saturating_sub(1));
        let Some(shot) = self.shots.get(i).cloned() else {
            return div().into_any_element();
        };
        let (path, path2, path3, path4) = (shot.path.clone(), shot.path.clone(), shot.path.clone(), shot.path.clone());
        let zoom = self.viewer_zoom;
        let confirming = self.viewer_confirm;
        let count = self.shots.len();
        let side = |id: &'static str, name: &'static str, enabled: bool| {
            div()
                .id(id)
                .size(px(44.))
                .flex_none()
                .rounded_full()
                .bg(rgb(S1))
                .flex()
                .items_center()
                .justify_center()
                .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(rgb(S2))))
                .when(!enabled, |d| d.opacity(0.3))
                .child(icon(name, 20., INK))
        };
        let tool = |id: &'static str, name: &'static str, words: SharedString| tip(icon_button(id, name, 34.), words);
        let scale = window.scale_factor();
        let picture = if zoom {
            let (w, h) = image::image_dimensions(&path).unwrap_or((1920, 1080));
            div()
                .id("viewer-scroll")
                .size_full()
                .overflow_scroll()
                .cursor_pointer()
                .child(img(path.clone()).w(px(w as f32 / scale)).h(px(h as f32 / scale)))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.viewer_zoom = false;
                    cx.notify();
                }))
                .into_any_element()
        } else {
            div()
                .id("viewer-fit")
                .size_full()
                .cursor_pointer()
                .child(img(path.clone()).size_full().object_fit(ObjectFit::Contain))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.viewer_zoom = true;
                    cx.notify();
                }))
                .into_any_element()
        };
        let name = shot.name.clone();
        div()
            .id("viewer")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(rgb(BG))
            .occlude()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(56.))
                    .flex_none()
                    .pl(px(if cfg!(target_os = "macos") && !window.is_fullscreen() { 90. } else { 20. }))
                    .pr(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .on_mouse_down(gpui::MouseButton::Left, |_, window, _| window.start_window_move())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(text(13., INK).font_weight(FontWeight::MEDIUM).child(name))
                            .child(text(11.5, DIM).child(format!(
                                "{} · {:.1} MB · {} / {count}",
                                ago(shot.modified),
                                shot.size as f64 / 1e6,
                                i + 1
                            ))),
                    )
                    .child(div().flex_1())
                    .child(
                        tool("v-zoom", if zoom { "zoom-out" } else { "zoom-in" }, if zoom { t("Fit to the window") } else { t("Actual size") })
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.viewer_zoom = !this.viewer_zoom;
                                cx.notify();
                            })),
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
                        tool("v-delete", "trash-2", if confirming { t("Press again to delete") } else { t("Delete") })
                            .when(confirming, |d| d.bg(dim_rgba(BAD, 0x30)))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                if this.viewer_confirm {
                                    this.delete_shot(i, cx);
                                } else {
                                    this.viewer_confirm = true;
                                }
                                cx.notify();
                            })),
                    )
                    .child(div().w(px(8.)))
                    .child(
                        tool("v-close", "x", t("Close · Esc"))
                            .bg(rgb(S1))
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
                        this.viewer_confirm = false;
                        cx.notify();
                    })))
                    .child(div().flex_1().h_full().min_w(px(0.)).rounded(px(10.)).overflow_hidden().child(picture))
                    .child(side("next", "chevron-right", i + 1 < count).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        let last = this.shots.len().saturating_sub(1);
                        this.viewer = this.viewer.map(|i| (i + 1).min(last));
                        this.viewer_confirm = false;
                        cx.notify();
                    }))),
            )
            .into_any_element()
    }

    fn delete_shot(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(shot) = self.shots.get(i).cloned() else { return };
        let home = self.home.clone();
        self.viewer_confirm = false;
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
            if let Some(i) = &self.instance {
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
            div()
                .whitespace_nowrap()
                .text_color(rgb(match lv {
                    Level::Error => BAD,
                    Level::Warn => WARN,
                    Level::Info => DIM,
                }))
                .child(l)
        });
        let scroll = gpui::ScrollHandle::new();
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
                    .bg(rgb(S1))
                    .px(px(16.))
                    .py(px(12.))
                    .font_family(MONO)
                    .text_size(px(11.5))
                    .line_height(px(19.))
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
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
            menu(250.)
                .when_some(installed, |d, v| {
                    d.child(
                        menu_item("ver-installed")
                            .bg(rgb(S2))
                            .child(two_lines(format!("Mors {v}"), Some(t("Installed"))))
                            .child(div().flex_1())
                            .child(icon("check", 15., ACCENT)),
                    )
                })
                .child(menu_item("ver-all").text_color(rgb(DIM)).child(icon("history", 15., DIM)).child(t("All versions…")).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.set_page(Page::Versions);
                        cx.notify();
                    },
                )))
    }

    /// "···": the game folder, a desktop shortcut, sharing the log.
    fn more_menu(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        menu(280.)
            .child(menu_item("more-shortcut").child(icon("monitor", 15., DIM)).child(two_lines(t("Desktop shortcut"), Some(t("Plays Mors in one click")))).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.menu = Menu::None;
                    let home = this.home.clone();
                    cx.spawn(async move |this, cx| {
                        let r = cx
                            .background_executor()
                            .spawn(async move {
                                let state = home.load();
                                let c = state.cli.filter(|c| c.present()).ok_or("Install Mors first.")?;
                                cli::Cli::new(c.program, &home).shortcut()
                            })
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
fn morse() -> impl IntoElement {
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
                    .bg(rgb(INK))
                    .with_animation(("morse", i), Animation::new(Duration::from_millis(2400)).repeat(), move |d, delta| {
                        let lit = (delta * total as f32) as usize;
                        d.opacity(if lit == i || lit == i + 1 { 1. } else { 0.25 })
                    }),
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
