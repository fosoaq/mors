//! Building the player's native mods into the game: one build at a time, one place for its
//! progress, log and result. Play and Library both show the same state (`Launcher::nb`); the log
//! itself lives only on Play's Build tab.

use super::{Ask, Launcher, Page, PlayTab, t, theme::*};
use gpui::{ClickEvent, Context, FontWeight, SharedString, div, prelude::*, px, rgb};
use mors_launcher::{
    i18n::{tr, trf},
    mods::What,
    native::{self, Report, Step, Update},
};
use std::{io::Write, path::PathBuf, time::Instant};

/// A build's state, from its start until the player dismisses its result.
pub struct NativeBuild {
    pub running: bool,
    pub step: Option<Step>,
    /// Whether this build began with the mod tools' download (its steps are four, not two).
    pub with_tools: bool,
    pub bytes: Option<(u64, u64)>,
    pub pane: super::log::LogPane,
    pub log_file: Option<PathBuf>,
    pub result: Option<Result<Report, String>>,
    pub then_play: bool,
    pub started: Option<Instant>,
}

impl Default for NativeBuild {
    fn default() -> Self {
        NativeBuild {
            running: false,
            step: None,
            with_tools: false,
            bytes: None,
            pane: super::log::LogPane::new(build_level),
            log_file: None,
            result: None,
            then_play: false,
            started: None,
        }
    }
}

/// A build line's weight, by its words.
fn build_level(line: &str) -> mors_launcher::game::Level {
    let low = line.to_lowercase();
    if low.contains("error") || low.contains("failed") {
        mors_launcher::game::Level::Error
    } else if low.contains("warning") {
        mors_launcher::game::Level::Warn
    } else {
        mors_launcher::game::Level::Info
    }
}

/// Whether the window may close now; with a build under way it asks first.
pub fn may_close() -> bool {
    !BUILDING.load(std::sync::atomic::Ordering::SeqCst) || CLOSE_OK.load(std::sync::atomic::Ordering::SeqCst)
}

const KEPT_LOGS: usize = 10;

/// Whether a build runs, and whether the player agreed to close the window anyway.
pub static BUILDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static CLOSE_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl NativeBuild {
    /// Which step of how many: the bar's place.
    fn place(&self) -> (usize, usize) {
        // A ready build is one download, put together.
        if matches!(self.step, Some(Step::Ready)) {
            return (1, 1);
        }
        let all = if self.with_tools { 4 } else { 2 };
        let at = match self.step {
            Some(Step::Tools) | None => 0,
            Some(Step::Unpacking) => 1,
            Some(Step::Preparing) => all - 2,
            Some(Step::Compiling(_)) | Some(Step::Ready) => all - 1,
        };
        (at + 1, all)
    }

    pub fn failed(&self, id: &str) -> Option<&str> {
        match &self.result {
            Some(Ok(r)) => r.failed.iter().find(|(i, _)| i == id).map(|(_, why)| why.as_str()),
            _ => None,
        }
    }
}

fn step_words(step: &Option<Step>) -> SharedString {
    match step {
        None => t("Starting…"),
        Some(Step::Tools) => t("Downloading the mod tools"),
        Some(Step::Unpacking) => t("Unpacking the mod tools"),
        Some(Step::Preparing) => t("Getting the game ready for your mods"),
        Some(Step::Ready) => t("Getting the ready build with your mods"),
        Some(Step::Compiling(0)) => t("Building Mors and Baritone"),
        Some(Step::Compiling(n)) => {
            trf("Building Mors, Baritone and {n} of your mods", &[("n", &n.to_string())]).into()
        }
    }
}

fn names(list: &[String]) -> String {
    match list {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} {} {last}", rest.join(", "), tr("and")),
    }
}

impl Launcher {
    /// The titles of the native mods that are on but not part of the game's build yet.
    pub fn pending_native(&self) -> Vec<String> {
        self.mods
            .installed
            .iter()
            .filter(|i| i.what == What::Native && i.on && !i.built)
            .map(|i| i.title.clone())
            .collect()
    }

    /// What waits for a build while the installed Mors has a ready build for every mod that is on: the build is made
    /// at once and without a question, since it is a download of a few megabytes (or a switch back to stock Mors) and
    /// no compile. A mod added, updated, switched on or off, or a new Mors, takes effect in a moment, with no Build
    /// pressed. Each state is tried once: a build that fails waits for the player.
    pub fn auto_build_ready(&mut self, cx: &mut Context<Self>) {
        if self.nb.running || !self.settings.mors_on {
            return;
        }
        let pending = self.pending_native();
        let stale = self.stale_native();
        if pending.is_empty() && stale.is_empty() {
            return;
        }
        let Some(cli) = self.mods_cli() else { return };
        if !native::ready_offline(&self.home, &cli) {
            return;
        }
        let active = native::active_build(&self.home, true).unwrap_or_default();
        if !self.mods.auto_built.insert(format!("{active}:{}:{}", pending.join(","), stale.join(","))) {
            return;
        }
        self.start_build(false, true, cx);
    }

    /// The mods the build holds that the next one would take out: turned off, or their file is gone.
    fn stale_native(&self) -> Vec<String> {
        self.mods
            .installed
            .iter()
            .filter(|i| i.what == What::Built || (i.what == What::Native && !i.on && i.built))
            .map(|i| i.title.clone())
            .collect()
    }

    /// Whether the build panel (Play's Build tab) has anything to show.
    pub fn has_build_log(&self) -> bool {
        self.nb.running || !self.nb.pane.is_empty() || self.nb.result.is_some()
    }

    /// The window is being closed while a build runs: the build would stop half way. Nothing is
    /// broken by it (the game keeps its last build), but the work is lost.
    pub fn ask_close_during_build(&mut self) {
        self.ask = Some(Ask {
            title: tr("Close while building?").into_owned(),
            note: tr("The build is still running. If you close the launcher now, it stops and your mods are not built. Your game stays as it was.").into_owned(),
            yes: tr("Close anyway").into_owned(),
            act: std::rc::Rc::new(|_, cx| {
                CLOSE_OK.store(true, std::sync::atomic::Ordering::SeqCst);
                cx.quit();
            }),
            calm: false,
        });
    }

    /// Opens the build's log, on Play (the only place it lives).
    pub fn show_build_log(&mut self, cx: &mut Context<Self>) {
        self.set_page(Page::Play);
        self.play_tab = PlayTab::Build;
        self.show_whole_log();
        cx.notify();
    }

    /// Asks, in words that fit what the build will do, then builds.
    pub fn ask_build(&mut self, then_play: bool) {
        if self.nb.running {
            return;
        }
        let pending = self.pending_native();
        let stale = self.stale_native();
        let horizon = self.home.load().client.map(|c| c.horizon).unwrap_or_default();
        // A ready build needs no mod tools.
        let tools = native::sdk_present(&self.home, &horizon)
            || self.mods_cli().is_some_and(|cli| native::ready_offline(&self.home, &cli));
        let count = self.mods.installed.iter().filter(|i| i.what == What::Native && i.on).count();
        let mut note;
        let title;
        if !tools {
            title = if then_play { "Build, then play?" } else { "Download the mod tools and build?" };
            note = trf(
                "The first build downloads Mors' mod tools (about 430 MB, once), then builds {mods}. It takes a few minutes.",
                &[("mods", &if pending.is_empty() { tr("your mods").into_owned() } else { names(&pending) })],
            );
        } else if pending.is_empty() && !stale.is_empty() {
            title = "Rebuild the game without them?";
            note = trf("{mods} will be taken out of the game. It takes about a minute.", &[("mods", &names(&stale))]);
        } else if pending.is_empty() {
            title = "Build again?";
            note = tr("Everything is built already. This makes the game once more from your mods folder.").into_owned();
        } else {
            title = if then_play { "Build, then play?" } else { "Build your mods?" };
            note = trf("{mods} will be part of the game. It takes about a minute.", &[("mods", &names(&pending))]);
            if !stale.is_empty() {
                note = format!("{note} {}", trf("{mods} will be taken out.", &[("mods", &names(&stale))]));
            }
        }
        let _ = count;
        if self.playing {
            note = format!("{note} {}", tr("The game is running: the new build starts with its next launch."));
        }
        note = format!(
            "{note} {}",
            tr("Native mods run with full access to your computer: build only mods whose source you have read.")
        );
        self.ask = Some(Ask {
            title: tr(title).into_owned(),
            note,
            yes: if then_play { tr("Build and play").into_owned() } else { tr("Build").into_owned() },
            act: std::rc::Rc::new(move |this, cx| this.start_build(then_play, false, cx)),
            calm: true,
        });
    }

    /// `ready_only`: the build the launcher makes by itself, which is only ever a ready build (never a compile).
    fn start_build(&mut self, then_play: bool, ready_only: bool, cx: &mut Context<Self>) {
        if self.nb.running {
            return;
        }
        let Some(cli) = self.mods_cli() else { return };
        let home = self.home.clone();
        let horizon = home.load().client.map(|c| c.horizon).unwrap_or_default();
        let logs = home.root.join("build-logs");
        let _ = std::fs::create_dir_all(&logs);
        let stamp =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let file = logs.join(format!("build-{stamp}.log"));
        prune_logs(&logs);
        BUILDING.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut pane = std::mem::replace(&mut self.nb.pane, super::log::LogPane::new(build_level));
        pane.clear();
        self.nb = NativeBuild {
            running: true,
            with_tools: !native::sdk_present(&home, &horizon) && !native::ready_offline(&home, &cli),
            then_play,
            started: Some(Instant::now()),
            log_file: Some(file.clone()),
            pane,
            ..Default::default()
        };
        let (tx, rx) = async_channel::unbounded::<Update>();
        cx.spawn(async move |this, cx| {
            while let Ok(update) = rx.recv().await {
                let alive = this.update(cx, |this, cx| {
                    match update {
                        Update::Step(s) => {
                            this.nb.step = Some(s);
                            this.nb.bytes = None;
                        }
                        Update::Bytes(d, t) => this.nb.bytes = Some((d, t)),
                        Update::Line(l) => this.nb.pane.push(vec![l]),
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let mut out = std::fs::File::create(&file).ok();
                    let make = if ready_only { native::build_ready } else { native::build };
                    let result = make(&home, &cli, &mut |u| {
                        if let (Update::Line(l), Some(f)) = (&u, out.as_mut()) {
                            let _ = writeln!(f, "{l}");
                        }
                        let _ = tx.send_blocking(u);
                    });
                    if let (Some(f), Err(e)) = (out.as_mut(), &result) {
                        let _ = writeln!(f, "The build failed: {e}");
                    }
                    result
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.nb.running = false;
                BUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
                if let Err(e) = &result {
                    this.nb.pane.push(vec![format!("The build failed: {e}")]);
                }
                let play_after = this.nb.then_play && result.is_ok();
                this.nb.result = Some(result);
                this.mods_reload(cx);
                cx.notify();
                if play_after {
                    this.press_play_after_build(cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// The bar and words of a build under way, or how the last one ended; nothing otherwise.
    pub fn build_status(&mut self, width: f32, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let show_log = |cx: &mut Context<Self>| {
            link("build-show-log", t("Show log"))
                .text_size(px(12.5))
                .text_color(rgb(ACCENT))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.show_build_log(cx)))
        };
        if self.nb.running {
            let (at, all) = self.nb.place();
            let frac = self.nb.bytes.filter(|(_, t)| *t > 0).map_or(0., |(d, t)| (d as f32 / t as f32).min(1.));
            let share = ((at - 1) as f32 + frac) / all as f32;
            let words = trf(
                "{at} of {all} · {step}",
                &[("at", &at.to_string()), ("all", &all.to_string()), ("step", &step_words(&self.nb.step))],
            );
            let more = self.nb.bytes.filter(|(_, t)| *t > 0).map(|(d, t)| {
                trf(
                    "{done} of {total} MB",
                    &[("done", &format!("{:.0}", d as f64 / 1e6)), ("total", &format!("{:.0}", t as f64 / 1e6))],
                )
            });
            return Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(progress(share.max(0.02), width))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(text(12.5, INK).child(words))
                            .children(more.map(|m| text(12.5, DIM).child(m)))
                            .child(show_log(cx)),
                    )
                    .into_any_element(),
            );
        }
        let result = self.nb.result.clone()?;
        let dismiss = |cx: &mut Context<Self>| {
            link("build-dismiss", t("Dismiss")).text_size(px(12.5)).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.nb.result = None;
                    cx.notify();
                },
            ))
        };
        let row = |color: u32, words: String| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().size(px(6.)).rounded_full().bg(rgb(color)))
                .child(text(12.5, INK).max_w(px(560.)).child(words))
        };
        Some(match result {
            Err(e) => div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(4.))
                .child(row(BAD, trf("The build failed: {error}", &[("error", &e)])))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .child(
                            link("build-again", t("Try again")).text_size(px(12.5)).text_color(rgb(ACCENT)).on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.ask_build(false);
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(show_log(cx))
                        .child(dismiss(cx)),
                )
                .into_any_element(),
            Ok(report) if !report.failed.is_empty() => {
                let ids: Vec<String> = report.failed.iter().map(|(i, _)| i.clone()).collect();
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(4.))
                    .child(row(
                        WARN,
                        trf(
                            "{mods} did not build, so the game is without {them}. The rest is built.",
                            &[("mods", &names(&ids)), ("them", &tr(if ids.len() == 1 { "it" } else { "them" }))],
                        ),
                    ))
                    .child(div().flex().items_center().gap(px(2.)).child(show_log(cx)).child(dismiss(cx)))
                    .into_any_element()
            }
            Ok(report) => div()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(row(
                    GOOD,
                    if report.built.is_empty() {
                        tr("Built. The game has Mors and Baritone.").into_owned()
                    } else {
                        trf("Built {mods}. It works from the game's next start.", &[("mods", &names(&report.built))])
                    },
                ))
                .child(div().w(px(8.)))
                .child(dismiss(cx))
                .into_any_element(),
        })
    }

    /// The Build tab's buttons: copy, the whole log, its folder.
    pub fn build_log_tools(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let file = self.nb.log_file.clone();
        let folder = file.as_ref().and_then(|f| f.parent().map(|p| p.to_path_buf()));
        let file2 = file.clone();
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(link("build-copy", t("Copy")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(this.nb.pane.copied()));
                this.toast(tr("Copied to the clipboard.").into_owned());
            })))
            .child(link("build-open", t("Open the whole log")).on_click(move |_: &ClickEvent, _, cx| {
                if let Some(f) = file2.as_ref().filter(|f| f.is_file()) {
                    cx.open_with_system(f);
                }
            }))
            .child(icon_text_button("build-folder", "folder-open", t("Logs folder")).on_click(
                move |_: &ClickEvent, _, cx| {
                    if let Some(d) = &folder {
                        cx.reveal_path(file.as_deref().filter(|f| f.is_file()).unwrap_or(d));
                    }
                },
            ))
            .into_any_element()
    }

    /// The words under Play when mods wait for a build: which, and the way around it.
    pub fn pending_line(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let pending = self.pending_native();
        if pending.is_empty() {
            return None;
        }
        let words = if pending.len() == 1 {
            trf("{mods} needs a build to be part of the game.", &[("mods", &names(&pending))])
        } else {
            trf("{n} mods need a build: {mods}.", &[("n", &pending.len().to_string()), ("mods", &names(&pending))])
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(text(12.5, DIM).max_w(px(520.)).child(words))
                .child(
                    link("play-without", t("Play without them"))
                        .text_size(px(12.5))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.play_without_build(cx))),
                )
                .into_any_element(),
        )
    }

    /// Library's banner over the mods: the state of the build, or what waits for one.
    pub fn build_banner(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let pending = self.pending_native();
        let status = self.build_status(420., cx);
        if status.is_none() && pending.is_empty() {
            return None;
        }
        let body = match status {
            Some(s) => s,
            None => {
                let words = if pending.len() == 1 {
                    trf("{mods} waits for a build.", &[("mods", &names(&pending))])
                } else {
                    trf(
                        "{n} mods wait for a build: {mods}.",
                        &[("n", &pending.len().to_string()), ("mods", &names(&pending))],
                    )
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(text(13., INK).font_weight(FontWeight::MEDIUM).child(words))
                    .child(
                        primary("banner-build", t("Build"))
                            .h(px(32.))
                            .min_w(px(0.))
                            .px(px(16.))
                            .text_size(px(13.))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.ask_build(false);
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            }
        };
        Some(
            div()
                .flex()
                .items_center()
                .px(px(16.))
                .py(px(12.))
                .mb(px(6.))
                .rounded(px(12.))
                .bg(rgb(S1()))
                .child(body)
                .into_any_element(),
        )
    }
}

/// Keeps the newest build logs.
fn prune_logs(dir: &std::path::Path) {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "log"))
        .collect();
    files.sort();
    while files.len() >= KEPT_LOGS {
        let _ = std::fs::remove_file(files.remove(0));
    }
}
