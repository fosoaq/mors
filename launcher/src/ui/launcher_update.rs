//! A newer launcher: its download, going in, and the row in Settings → Updates that says it is out,
//! downloading, ready or why it did not go in. The update as a whole, with the game's, is in
//! `updates`.

use super::{Launcher, t, theme::*};
use gpui::{ClickEvent, Context, SharedString, div, prelude::*, px};
use mors_launcher::{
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
pub enum Act {
    Download,
    Restart,
    Retry,
}

/// The words of one state: what happened, what comes next, and the way on.
pub struct Words {
    pub color: u32,
    pub title: SharedString,
    pub line: SharedString,
    pub progress: Option<f32>,
    pub act: Option<(Act, SharedString)>,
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
        let offered =
            self.own.offer.as_ref().map(|o| (o.launcher.version.as_str(), o.launcher.archive.sha256.as_str()));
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
            Phase::Offered(v) | Phase::Downloading(v) | Phase::Ready(v) | Phase::Failed(v) | Phase::Blocked(v) => {
                Some(v.to_owned())
            }
        }
    }

    /// The tag of the release that names the newer launcher.
    pub fn own_offer_tag(&self) -> Option<String> {
        self.own.offer.as_ref().map(|o| o.release.tag_name.clone())
    }

    pub fn launcher_downloading(&self) -> bool {
        self.own.download.is_some()
    }

    /// The launcher's part of the update, in bytes: come so far, and in all. None: no part.
    pub fn launcher_bytes(&self) -> Option<(u64, u64)> {
        let size = self.own.offer.as_ref()?.launcher.archive.size;
        match self.own_phase() {
            Phase::Downloading(_) => Some((self.own.download.as_ref().map_or(0, |d| d.1), size)),
            Phase::Ready(_) => Some((size, size)),
            _ => None,
        }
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
        cx.spawn(async move |this, cx| {
            loop {
                let event = rx
                    .recv()
                    .await
                    .unwrap_or_else(|_| Event::Done(Err("The download stopped without an answer.".into())));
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
                                    this.log.push(vec![format!("Launcher update: {e}")]);
                                    this.own.failed = Some(Failure::Download(e));
                                }
                            }
                            // The game's part waited for this one.
                            this.after_check(cx);
                        }
                        event => this.apply(event, cx),
                    }
                    cx.notify();
                });
                if done || alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub fn launcher_act(&mut self, act: Act, cx: &mut Context<Self>) {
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

    /// Why the launcher can't restart this moment; what waits goes in at the next close anyway. A
    /// download is no reason: it goes on from the same place after the restart.
    pub fn launcher_restart_wait(&self) -> Option<SharedString> {
        if self.playing || self.starting {
            Some(t("It goes in when you close the game and then the launcher."))
        } else if self.nb.running
            || !self.mods.jobs.is_empty()
            || (self.busy && !self.looking && self.applying.is_none())
        {
            Some(t("You can restart once the launcher finishes the step it is on."))
        } else {
            None
        }
    }

    fn launcher_restart(&mut self, cx: &mut Context<Self>) {
        if self.launcher_restart_wait().is_some() || self.applying.is_some() {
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
                self.log.push(vec![format!("Launcher update: {e}")]);
                self.own.failed = Some(Failure::Install);
            }
            Err(RestartError::Start(e)) => {
                self.log.push(vec![format!("Launcher update: {e}")]);
                self.own.failed = Some(Failure::Start);
            }
        }
    }

    /// Whether what waits goes in by itself when the launcher is closed.
    fn installs_on_close(&self) -> bool {
        self.settings.launcher_auto || self.own.staged.as_ref().is_some_and(|s| s.asked)
    }

    /// The words for the newer launcher; None when there is none.
    pub fn launcher_words(&self) -> Option<Words> {
        let out = t("A launcher update is out");
        let words = |color: u32, title: SharedString, line: String| Words {
            color,
            title,
            line: line.into(),
            progress: None,
            act: None,
        };
        Some(match self.own_phase() {
            Phase::Nothing => return None,
            Phase::Offered(_) => {
                let size = self.own.offer.as_ref().map(|o| megabytes(o.launcher.archive.size)).unwrap_or_default();
                Words {
                    act: Some((Act::Download, t("Update"))),
                    ..words(ACCENT, out, trf("{size} MB to download.", &[("size", &size)]))
                }
            }
            Phase::Downloading(_) => {
                let (done, total) = self.own.download.as_ref().map_or((0, 0), |d| (d.1, d.2));
                let line = if total > 0 {
                    trf(
                        "Downloading · {done} of {total} MB",
                        &[("done", &megabytes(done)), ("total", &megabytes(total))],
                    )
                } else {
                    tr("Downloading…").into_owned()
                };
                Words {
                    progress: Some(if total > 0 { done as f32 / total as f32 } else { 0. }),
                    ..words(ACCENT, out, line)
                }
            }
            Phase::Ready(_) => {
                let line = if self.installs_on_close() {
                    tr("Downloaded. Restart to use it, or it goes in by itself when you close the launcher.")
                        .into_owned()
                } else {
                    tr("Downloaded. Restart to use it.").into_owned()
                };
                Words { act: Some((Act::Restart, t("Restart to update"))), ..words(ACCENT, out, line) }
            }
            Phase::Failed(_) => {
                let why = match &self.own.failed {
                    Some(Failure::Download(e)) => download_words(e),
                    Some(Failure::Start) => {
                        tr("The new version is in place but did not start. Close the launcher and open it again.")
                            .into_owned()
                    }
                    _ => tr("The new version could not be put in place. The old one still works.").into_owned(),
                };
                let act = (!matches!(self.own.failed, Some(Failure::Start))).then(|| (Act::Retry, t("Try again")));
                Words { act, ..words(BAD, t("The launcher was not updated"), why) }
            }
            Phase::Blocked(_) => {
                let line = if cfg!(target_os = "macos") {
                    tr(
                        "The launcher can't update itself where it is. Move Mors to Applications and open it from there.",
                    )
                } else {
                    tr(
                        "The launcher can't update itself where it is. Move it to a folder you can write to and open it from there.",
                    )
                };
                Words { act: Some((Act::Retry, t("Try again"))), ..words(WARN, out, line.into_owned()) }
            }
        })
    }

    pub fn read_launcher_news(&mut self) {
        if self.settings.launcher_news.take().is_some() {
            self.save_settings();
        }
    }

    /// Settings → Updates: the launcher's version, what its update does now, and the way on.
    pub fn launcher_row(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let words = self.launcher_words();
        let (note, color): (SharedString, u32) = match (&words, self.newer_launcher()) {
            (Some(w), Some(v)) => {
                (format!("{}: {v}. {}", w.title, w.line).into(), if w.color == ACCENT { INK } else { w.color })
            }
            _ if self.checked.is_none() => (t("Not checked yet"), DIM),
            _ => (t("This is the newest the last check found"), DIM),
        };
        let share = words.as_ref().and_then(|w| w.progress);
        let act = words.and_then(|w| w.act);
        let wait = act.as_ref().filter(|a| matches!(a.0, Act::Restart)).and_then(|_| self.launcher_restart_wait());
        let button = act.filter(|_| wait.is_none()).map(|(act, label)| {
            button("launcher-row-act", label)
                .flex_none()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.launcher_act(act, cx)))
        });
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
                    .children(wait.map(|why| text(11.5, DIM).w_full().child(why))),
            )
            .child(link("launcher-row-changes", t("What's new")).flex_none().on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.open_launcher_notes(None);
                    cx.notify();
                },
            )))
            .children(button)
            .into_any_element()
    }
}

/// A failed download in the player's words; what exactly went wrong goes to the log.
fn download_words(e: &str) -> String {
    tr(if e == selfupdate::MISMATCH {
        selfupdate::MISMATCH
    } else if e.starts_with("No connection to GitHub") {
        "No connection to GitHub."
    } else if e.starts_with("The download") {
        "The download broke off."
    } else {
        "The new version could not be downloaded."
    })
    .into_owned()
}
