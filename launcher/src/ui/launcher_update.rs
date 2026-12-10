//! A newer launcher, as the player meets it: a card at the foot of the pages' column (and a row in
//! Settings → Updates) that says it is out, downloading, ready or why it did not go in, and after
//! the update that the launcher was updated, with what changed.

use super::{sheet, t, theme::*, Launcher, REPO_LINK, SIDE_W};
use gpui::{div, prelude::*, px, rgb, ClickEvent, Context, FontWeight, SharedString};
use mors_launcher::{
    content,
    flow::{self, Event},
    i18n::{tr, trf},
    selfupdate::{self, Offer, Phase, RestartError, Staged, VERSION},
    settings::Settings,
};

#[derive(Default)]
pub struct SelfUpdate {
    /// The newer launcher the newest release names.
    offer: Option<Box<Offer>>,
    /// The one downloaded, from this run or an earlier one.
    staged: Option<Staged>,
    /// The download under way: its version, bytes so far and in all.
    download: Option<(String, u64, u64)>,
    /// The version the player pressed Download for.
    asked: Option<String>,
    failed: Option<Failure>,
    /// It can't replace itself where it is.
    blocked: bool,
    /// "What's new" over the window: the version and its notes.
    pub sheet: Option<(String, Vec<content::Block>)>,
}

#[derive(Clone)]
enum Failure {
    Download(String),
    /// Putting it in place, at once or as the launcher closed.
    Install,
    /// It is in place but did not start.
    Start,
}

/// What the player can press about it.
#[derive(Clone, Copy)]
enum Act {
    Download,
    Restart,
    Retry,
}

/// The words of one state: what happened, what comes next, and the way on.
struct Words {
    icon: &'static str,
    color: u32,
    title: SharedString,
    line: SharedString,
    progress: Option<f32>,
    act: Option<(Act, SharedString)>,
}

fn megabytes(n: u64) -> String {
    format!("{:.0}", n as f64 / 1e6)
}

impl Launcher {
    /// At the window's start: what waits from before, and whether this run is a fresh update.
    pub fn launcher_update_start(&mut self, used_before: bool) {
        self.own.staged = selfupdate::staged(&self.home);
        self.own.blocked = !selfupdate::replaceable();
        if selfupdate::arrived(self.settings.launcher_seen.as_deref(), used_before) {
            self.settings.launcher_news = Some(VERSION.into());
        }
        // Why the waiting one did not go in last time; with nothing waiting, nothing to say.
        if self.own.staged.is_some() && self.settings.launcher_apply_error.is_some() {
            self.own.failed = Some(Failure::Install);
        } else {
            self.settings.launcher_apply_error = None;
        }
        self.settings.launcher_seen = Some(VERSION.into());
        // Only these, onto what the file holds, and only when they change: the window's settings
        // may carry a look that is only being tried (`MORS_LAUNCHER_LOOK`).
        let mut on_disk = Settings::load(&self.home);
        let before = on_disk.clone();
        on_disk.launcher_seen = self.settings.launcher_seen.clone();
        on_disk.launcher_news = self.settings.launcher_news.clone();
        on_disk.launcher_apply_error = self.settings.launcher_apply_error.clone();
        if on_disk != before {
            if let Err(e) = on_disk.save(&self.home) {
                self.toast(e);
            }
        }
    }

    fn own_situation(&self) -> selfupdate::Situation<'_> {
        let offered = self.own.offer.as_ref().map(|o| (o.launcher.version.as_str(), o.launcher.archive.sha256.as_str()));
        let version = offered.map(|o| o.0);
        selfupdate::Situation {
            offered,
            staged: self.own.staged.as_ref().map(|s| (s.version.as_str(), s.sha256.as_str())),
            downloading: self.own.download.as_ref().map(|d| d.0.as_str()),
            failed: self.own.failed.is_some(),
            blocked: self.own.blocked,
            auto: self.settings.launcher_auto,
            asked: version.is_some() && self.own.asked.as_deref() == version,
        }
    }

    pub fn own_phase(&self) -> Phase<'_> {
        self.own_situation().phase()
    }

    /// The newer launcher's version, whatever state it is in.
    pub fn newer_launcher(&self) -> Option<String> {
        match self.own_phase() {
            Phase::Nothing => None,
            Phase::Offered(v) | Phase::Downloading(v) | Phase::Ready(v) | Phase::Failed(v) | Phase::Blocked(v) => Some(v.to_owned()),
        }
    }

    pub fn launcher_downloading(&self) -> bool {
        self.own.download.is_some()
    }

    pub fn launcher_offer(&mut self, offer: Option<Box<Offer>>, cx: &mut Context<Self>) {
        self.own.offer = offer;
        self.launcher_step(cx);
    }

    /// A new check: a download that broke off gets another try.
    pub fn launcher_retry_download(&mut self) {
        if matches!(self.own.failed, Some(Failure::Download(_))) {
            self.own.failed = None;
        }
    }

    /// Starts the download if it is time for one.
    pub fn launcher_step(&mut self, cx: &mut Context<Self>) {
        if self.own.blocked {
            self.own.blocked = !selfupdate::replaceable();
        }
        let Some(version) = self.own_situation().wanted().map(str::to_owned) else { return };
        let Some(offer) = self.own.offer.clone() else { return };
        let asked = self.own.asked.as_deref() == Some(version.as_str());
        self.own.download = Some((version, 0, offer.launcher.archive.size));
        let (tx, rx) = async_channel::unbounded();
        let home = self.home.clone();
        std::thread::spawn(move || flow::download_launcher(&home, &tx, &offer, asked));
        cx.spawn(async move |this, cx| loop {
            let event = rx.recv().await.unwrap_or_else(|_| Event::Done(Err("The download stopped without an answer.".into())));
            let done = matches!(event, Event::Done(_));
            let alive = this.update(cx, |this, cx| {
                match event {
                    Event::Progress(_, so_far, total) => {
                        if let Some(d) = &mut this.own.download {
                            (d.1, d.2) = (so_far, total);
                        }
                    }
                    Event::Done(result) => {
                        this.own.download = None;
                        match result {
                            Ok(()) => {
                                this.own.staged = selfupdate::staged(&this.home);
                                // A newer one may have been named while this one came down.
                                this.launcher_step(cx);
                            }
                            Err(e) => {
                                this.log.push(format!("Launcher update: {e}"));
                                this.own.failed = Some(Failure::Download(e));
                            }
                        }
                    }
                    event => this.apply(event, cx),
                }
                cx.notify();
            });
            if done || alive.is_err() {
                break;
            }
        })
        .detach();
        cx.notify();
    }

    fn launcher_act(&mut self, act: Act, cx: &mut Context<Self>) {
        match act {
            Act::Download => {
                self.own.asked = self.own.offer.as_ref().map(|o| o.launcher.version.clone());
                self.own.failed = None;
                self.launcher_step(cx);
            }
            Act::Retry => {
                let was_install = matches!(self.own.failed, Some(Failure::Install));
                self.own.failed = None;
                self.settings.launcher_apply_error = None;
                self.save_settings();
                self.own.blocked = !selfupdate::replaceable();
                self.own.asked = self.own.offer.as_ref().map(|o| o.launcher.version.clone());
                if was_install && matches!(self.own_phase(), Phase::Ready(_)) {
                    self.launcher_restart(cx);
                } else {
                    self.launcher_step(cx);
                }
            }
            Act::Restart => self.launcher_restart(cx),
        }
        cx.notify();
    }

    /// Why the launcher can't restart this moment; what waits goes in at the next close anyway.
    fn launcher_restart_wait(&self) -> Option<SharedString> {
        if self.playing || self.starting {
            Some(t("You can update now once the game is closed."))
        } else if self.busy || self.updating.is_some() || !self.mods.jobs.is_empty() {
            Some(t("You can update now once the launcher finishes its work."))
        } else {
            None
        }
    }

    fn launcher_restart(&mut self, cx: &mut Context<Self>) {
        if self.launcher_restart_wait().is_some() {
            return;
        }
        let Some(staged) = self.own.staged.clone() else { return };
        self.own.blocked = !selfupdate::replaceable();
        if self.own.blocked {
            return;
        }
        // The new one reads these at its start.
        self.save_settings();
        match selfupdate::restart_into(&staged.path(&self.home)) {
            Ok(()) => cx.quit(),
            Err(RestartError::Replace(e)) => {
                self.log.push(format!("Launcher update: {e}"));
                self.own.failed = Some(Failure::Install);
            }
            Err(RestartError::Start(e)) => {
                self.log.push(format!("Launcher update: {e}"));
                self.own.failed = Some(Failure::Start);
            }
        }
    }

    /// Whether what waits goes in by itself when the launcher is closed.
    fn installs_on_close(&self) -> bool {
        self.settings.launcher_auto || self.own.staged.as_ref().is_some_and(|s| s.asked)
    }

    /// The words for the newer launcher; None when there is none.
    fn launcher_words(&self) -> Option<Words> {
        let out = t("A launcher update is out");
        let words = |icon: &'static str, color: u32, title: SharedString, line: String| Words {
            icon,
            color,
            title,
            line: line.into(),
            progress: None,
            act: None,
        };
        Some(match self.own_phase() {
            Phase::Nothing => return None,
            Phase::Offered(v) => {
                let size = self.own.offer.as_ref().map(|o| megabytes(o.launcher.archive.size)).unwrap_or_default();
                Words {
                    act: Some((Act::Download, t("Download|launcher"))),
                    ..words("download", ACCENT, out, trf("Version {v} · {mb} MB", &[("v", v), ("mb", &size)]))
                }
            }
            Phase::Downloading(v) => {
                let (done, total) = self.own.download.as_ref().map_or((0, 0), |d| (d.1, d.2));
                let line = if total > 0 && done > 0 {
                    trf("Downloading {v} · {done} of {total} MB", &[("v", v), ("done", &megabytes(done)), ("total", &megabytes(total))])
                } else {
                    trf("Downloading {v}…", &[("v", v)])
                };
                Words { progress: Some(if total > 0 { done as f32 / total as f32 } else { 0. }), ..words("download", ACCENT, out, line) }
            }
            Phase::Ready(v) => {
                let line = if self.installs_on_close() {
                    trf("Version {v} is downloaded. It installs when you close the launcher.", &[("v", v)])
                } else {
                    trf("Version {v} is downloaded.", &[("v", v)])
                };
                Words { act: Some((Act::Restart, t("Update now"))), ..words("download", ACCENT, out, line) }
            }
            Phase::Failed(_) => {
                let why = match &self.own.failed {
                    Some(Failure::Download(e)) => download_words(e),
                    Some(Failure::Start) => tr("The new version is in place but did not start. Close the launcher and open it again.").into_owned(),
                    _ => tr("The new version could not be put in place. The old one still works.").into_owned(),
                };
                let act = (!matches!(self.own.failed, Some(Failure::Start))).then(|| (Act::Retry, t("Try again")));
                Words { act, ..words("info", BAD, t("The launcher was not updated"), why) }
            }
            Phase::Blocked(_) => {
                let line = if cfg!(target_os = "macos") {
                    tr("The launcher can't update itself where it is. Move Mors to Applications and open it from there.")
                } else {
                    tr("The launcher can't update itself where it is. Move it to a folder you can write to and open it from there.")
                };
                Words { act: Some((Act::Retry, t("Try again"))), ..words("info", WARN, out, line.into_owned()) }
            }
        })
    }

    /// The button of `words`, dimmed while it has to wait.
    fn launcher_button(&self, id: &'static str, act: Act, label: SharedString, cx: &mut Context<Self>) -> gpui::AnyElement {
        let wait = matches!(act, Act::Restart).then(|| self.launcher_restart_wait()).flatten();
        let button = div()
            .id(id)
            .h(px(30.))
            .px(px(12.))
            .rounded(px(8.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .bg(dim_rgba(ACCENT, 0x24))
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(ACCENT))
            .child(label);
        match wait {
            Some(why) => tip(button.opacity(0.4), why).into_any_element(),
            None => {
                let button = button
                    .cursor_pointer()
                    .hover(|s| s.bg(dim_rgba(ACCENT, 0x38)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.launcher_act(act, cx)));
                if matches!(act, Act::Restart) {
                    tip(button, t("The launcher closes and opens again, updated")).into_any_element()
                } else {
                    button.into_any_element()
                }
            }
        }
    }

    /// The newer launcher's own notes, if the release that brought it has any.
    fn pending_notes(&self) -> Option<(String, Vec<content::Block>)> {
        let offer = self.own.offer.as_ref()?;
        if self.newer_launcher()? != offer.launcher.version {
            return None;
        }
        Some((offer.launcher.version.clone(), content::blocks(&offer.notes()?)))
    }

    /// Opens what changed in this launcher; the news of the update counts as read.
    pub fn open_launcher_changes(&mut self) {
        if let Some(blocks) = selfupdate::changes_in(VERSION) {
            self.own.sheet = Some((VERSION.into(), blocks));
        }
        self.read_launcher_news();
    }

    pub fn read_launcher_news(&mut self) {
        if self.settings.launcher_news.take().is_some() {
            self.save_settings();
        }
    }

    fn notes_link(&self, id: &'static str, notes: (String, Vec<content::Block>), cx: &mut Context<Self>) -> gpui::AnyElement {
        link(id, t("What's new"))
            .px(px(0.))
            .py(px(2.))
            .text_size(px(12.))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.own.sheet = Some(notes.clone());
                cx.notify();
            }))
            .into_any_element()
    }

    /// The card at the foot of the pages' column.
    pub fn launcher_card(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let inside = SIDE_W - 20. - 24.;
        let card = || div().mb(px(6.)).p(px(12.)).rounded(px(11.)).bg(rgb(S1())).flex().flex_col().gap(px(8.));
        let head = |name: &'static str, color: u32, title: SharedString| {
            div()
                .flex()
                .gap(px(8.))
                .child(div().pt(px(2.)).child(icon(name, 14., color)))
                .child(text(12.5, INK).flex_1().min_w(px(0.)).font_weight(FontWeight::SEMIBOLD).line_height(px(17.)).child(title))
        };
        let said = |words: SharedString| text(11.5, DIM).w_full().line_height(px(16.)).child(words);
        if let Some(words) = self.launcher_words() {
            let waits = words.act.as_ref().filter(|a| matches!(a.0, Act::Restart)).and_then(|_| self.launcher_restart_wait());
            return Some(
                card()
                    .child(head(words.icon, words.color, words.title))
                    .child(said(words.line))
                    .children(words.progress.map(|share| progress(share, inside)))
                    .children(words.act.map(|(act, label)| self.launcher_button("launcher-act", act, label, cx)))
                    .children(waits.map(|why| text(11., FAINT).w_full().line_height(px(15.)).child(why)))
                    .children(self.pending_notes().map(|n| self.notes_link("launcher-notes", n, cx)))
                    .into_any_element(),
            );
        }
        // The first look at a fresh update.
        let version = self.settings.launcher_news.as_deref()?;
        Some(
            card()
                .child(head("check", GOOD, t("The launcher is updated")).child(
                    icon_button("launcher-news-close", "x", 20.).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.read_launcher_news();
                        cx.notify();
                    })),
                ))
                .child(said(trf("You now have version {v}.", &[("v", version)]).into()))
                .child(link("launcher-news-notes", t("What's new")).px(px(0.)).py(px(2.)).text_size(px(12.)).text_color(rgb(ACCENT)).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.open_launcher_changes();
                        cx.notify();
                    }),
                ))
                .into_any_element(),
        )
    }

    /// Settings → Updates: the launcher's version, the same state as the card, and its way on.
    pub fn launcher_row(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let words = self.launcher_words();
        let (note, color) = match &words {
            Some(w) if w.color == ACCENT => (SharedString::from(format!("{}. {}", w.title, w.line)), INK),
            Some(w) => (SharedString::from(format!("{}. {}", w.title, w.line)), w.color),
            None => (t("This is the newest the last check found"), DIM),
        };
        let note = if words.is_none() && self.checked.is_none() { t("Not checked yet") } else { note };
        let waits = words.as_ref().and_then(|w| w.act.as_ref()).filter(|a| matches!(a.0, Act::Restart)).and_then(|_| self.launcher_restart_wait());
        let share = words.as_ref().and_then(|w| w.progress);
        let act = words.and_then(|w| w.act);
        let own_notes = self.pending_notes();
        let notes = match own_notes {
            Some(n) => Some(self.notes_link("launcher-row-notes", n, cx)),
            None if self.newer_launcher().is_none() => Some(
                link("launcher-row-changes", t("What's new"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.open_launcher_changes();
                        cx.notify();
                    }))
                    .into_any_element(),
            ),
            None => None,
        };
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(18.))
            .py(px(10.))
            .text_size(px(13.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().child(trf("Launcher {v}", &[("v", VERSION)])))
                    .child(text(11.5, color).w_full().line_height(px(16.)).child(note))
                    .children(share.map(|s| progress(s, 300.)))
                    .children(waits.map(|why| text(11., FAINT).child(why))),
            )
            .children(notes)
            .children(act.map(|(act, label)| self.launcher_button("launcher-row-act", act, label, cx)))
            .into_any_element()
    }

    /// "What's new" in the launcher, over the window.
    pub fn launcher_sheet(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (version, blocks) = self.own.sheet.clone()?;
        Some(
            sheet(540.)
                .relative()
                .occlude()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    tip(icon_button("changes-close", "x", 30.), t("Close · Esc"))
                        .absolute()
                        .top(px(14.))
                        .right(px(14.))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.own.sheet = None;
                            cx.notify();
                        })),
                )
                .child(
                    text(17., INK)
                        .pr(px(32.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(trf("What's new in launcher {v}", &[("v", &version)])),
                )
                .child(
                    div()
                        .id("changes-body")
                        .max_h(px(400.))
                        .overflow_y_scroll()
                        .child(super::versions::notes_column(blocks)),
                )
                .child(
                    link("changes-all", t("All releases on GitHub"))
                        .px(px(0.))
                        .on_click(|_: &ClickEvent, _, cx| cx.open_url(&format!("{REPO_LINK}/releases"))),
                )
                .into_any_element(),
        )
    }
}

/// A failed download in the player's words; what exactly went wrong goes to the log.
fn download_words(e: &str) -> String {
    tr(if e == selfupdate::MISMATCH {
        selfupdate::MISMATCH
    } else if e.starts_with("No connection to GitLab") {
        "No connection to GitLab."
    } else if e.starts_with("No connection to GitHub") {
        "No connection to GitHub."
    } else if e.starts_with("The download") {
        "The download broke off."
    } else {
        "The new version could not be downloaded."
    })
    .into_owned()
}
