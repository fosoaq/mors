//! The Versions page: every Mors release on the left (which one plays, which are installed, which
//! is new), the chosen one on the right: when it came out, its size, what it does next (install,
//! play this one, remove) with the progress where the button was, and its notes.

use super::{Ask, Found, Launcher, t, theme::*};
use gpui::{ClickEvent, Context, FontWeight, SharedString, div, prelude::*, px, rgb};
use mors_launcher::{
    content::{self, Block},
    flow, github,
    i18n::{self, tr, trf},
    manifest,
    selfupdate::{self, VERSION},
};

/// What a release is to this computer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Is {
    Active,
    Installed,
    New,
    Older,
}

impl Launcher {
    fn release_state(&self, r: &github::Release, newest: bool) -> Is {
        let v = r.version().unwrap_or(&r.tag_name);
        if self.installed.as_deref() == Some(v) {
            Is::Active
        } else if self.kept.iter().any(|k| k == v) {
            Is::Installed
        } else if newest {
            Is::New
        } else {
            Is::Older
        }
    }

    pub fn versions_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let (list, main) = if self.launcher_notes { self.launcher_versions(cx) } else { self.mors_versions(cx) };
        // Mors' releases, or the launcher's own: one place for every "What's new".
        let which = div()
            .flex()
            .gap(px(2.))
            .px(px(4.))
            .child(tab("ver-mors", t("Mors|versions"), !self.launcher_notes).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.launcher_notes = false;
                    cx.notify();
                },
            )))
            .child(tab("ver-launcher", t("Launcher"), self.launcher_notes).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.launcher_notes = true;
                    cx.notify();
                },
            )));
        let side = div()
            .w(px(280.))
            .flex_none()
            .h_full()
            .pl(px(24.))
            .pr(px(10.))
            .pt(px(24.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(4.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(text(18., INK).font_weight(FontWeight::SEMIBOLD).child(t("Versions")))
                            .child(self.check_view()),
                    )
                    .child(
                        tip(icon_button("check-now", "refresh-cw", 32.), t("Check for updates"))
                            .when(self.checking, |d| d.opacity(0.35).cursor_default())
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.check_by_hand(cx))),
                    ),
            )
            .child(which)
            .child(list);
        div().size_full().flex().child(side).child(
            div()
                .id("rel-main")
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .overflow_y_scroll()
                .pl(px(14.))
                .pr(px(36.))
                .pt(px(24.))
                .pb(px(30.))
                .child(main),
        )
    }

    /// The list of a row each, the page's way to choose.
    fn version_row(
        &self,
        id: String,
        name: String,
        when: String,
        on: bool,
        chip: Option<(SharedString, u32)>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(gpui::ElementId::Name(id.into()))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(11.))
            .flex()
            .items_center()
            .gap(px(10.))
            .cursor_pointer()
            .when(on, |d| d.bg(rgb(S2())))
            .hover(|s| s.bg(rgb(S2())))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(text(14., if on { INK } else { DIM }).font_weight(FontWeight::SEMIBOLD).child(name))
                    .when(!when.is_empty(), |d| d.child(text(11.5, FAINT).child(when))),
            )
            .children(chip.map(|(w, c)| {
                div()
                    .px(px(8.))
                    .py(px(2.))
                    .rounded(px(6.))
                    .bg(dim_rgba(c, 0x22))
                    .text_size(px(11.))
                    .text_color(rgb(c))
                    .child(w)
            }))
    }

    /// The launcher's versions: a newer one out first, then every one this launcher knows the
    /// changes of, its own on top. Nothing here needs the network but the newer one's notes.
    fn launcher_versions(&mut self, cx: &mut Context<Self>) -> (gpui::AnyElement, gpui::AnyElement) {
        let newer = self.newer_launcher();
        let selected = self.launcher_selected.clone().unwrap_or_else(|| VERSION.to_owned());
        let mut list = div()
            .id("launcher-list")
            .flex()
            .flex_col()
            .gap(px(4.))
            .overflow_y_scroll()
            .flex_1()
            .min_h(px(0.))
            .pb(px(20.));
        // This one and older from its own changes (a newer one's are in its release's notes).
        let known = selfupdate::versions().into_iter().filter(|v| !selfupdate::newer(v));
        for v in newer.iter().map(String::as_str).chain(known) {
            let chip = if Some(v) == newer.as_deref() {
                Some((t("New"), GOOD))
            } else if v == VERSION {
                Some((t("Current|launcher"), ACCENT))
            } else {
                None
            };
            let pick = (v != VERSION).then(|| v.to_owned());
            list = list.child(
                self.version_row(
                    format!("lv-{v}"),
                    trf("Launcher {v}", &[("v", v)]),
                    String::new(),
                    v == selected,
                    chip,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.launcher_selected = pick.clone();
                    cx.notify();
                })),
            );
        }
        let is_new = newer.as_deref() == Some(selected.as_str());
        let notes = if is_new {
            // A newer one's notes are in the notes of the release that brings it.
            let tag = self.own_offer_tag();
            self.releases
                .iter()
                .find(|r| Some(&r.tag_name) == tag.as_ref())
                .and_then(|r| selfupdate::notes_in(r.body.as_deref()?, &selected))
        } else {
            selfupdate::changes_in(&selected)
        };
        let (pill, color) = if is_new {
            (t("New"), GOOD)
        } else if selected == VERSION {
            (t("Current|launcher"), ACCENT)
        } else {
            (t("Earlier|launcher"), FAINT)
        };
        let words = is_new.then(|| self.launcher_words()).flatten();
        let header = div()
            .p(px(22.))
            .rounded(px(16.))
            .bg(rgb(S1()))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .font_family(LOGO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(22.))
                            .text_color(rgb(INK))
                            .child(trf("Launcher {v}", &[("v", &selected)])),
                    )
                    .child(
                        div()
                            .px(px(9.))
                            .py(px(3.))
                            .rounded(px(7.))
                            .bg(dim_rgba(color, 0x22))
                            .text_size(px(12.))
                            .text_color(rgb(color))
                            .child(pill),
                    ),
            )
            .child(text(12.5, DIM).line_height(px(18.)).child(match (&words, selected == VERSION) {
                (Some(w), _) => w.line.clone(),
                (None, true) => t("The launcher you are using now."),
                (None, false) => t("An earlier launcher: what it brought."),
            }))
            .children(words.and_then(|w| w.progress).map(|s| progress(s, 300.)));
        let notes = match notes {
            Some(blocks) if !blocks.is_empty() => notes_column(blocks),
            _ => div().child(text(13., DIM).child(t("No notes for this version."))),
        };
        let main = div().flex().flex_col().gap(px(14.)).max_w(px(760.)).child(header).child(
            div()
                .p(px(22.))
                .rounded(px(16.))
                .bg(rgb(S1()))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(text(13., FAINT).font_weight(FontWeight::MEDIUM).child(t("What's new")))
                .child(notes),
        );
        (list.into_any_element(), main.into_any_element())
    }

    fn mors_versions(&mut self, cx: &mut Context<Self>) -> (gpui::AnyElement, gpui::AnyElement) {
        let all_releases = self.listed_releases();
        // Distinct Minecraft versions present across releases and installed builds (newest first).
        let mut games: Vec<String> = Vec::new();
        for r in &all_releases {
            let g = self.release_game(r);
            if !games.contains(&g) {
                games.push(g);
            }
        }
        games.sort_by(|a, b| manifest::version_key(b).cmp(&manifest::version_key(a)));
        // Drop a stale filter if that game version is no longer present.
        if self.game_filter.as_ref().is_some_and(|f| !games.contains(f)) {
            self.game_filter = None;
        }
        let newest_tag = (!self.releases.is_empty()).then(|| self.releases[0].tag_name.clone());
        let releases: Vec<github::Release> = match &self.game_filter {
            Some(filter) => all_releases.into_iter().filter(|r| self.release_game(r) == *filter).collect(),
            None => all_releases,
        };
        let selected = self
            .release_selected
            .clone()
            .filter(|s| releases.iter().any(|r| r.tag_name == *s))
            .or_else(|| releases.first().map(|r| r.tag_name.clone()));

        let filter_bar = (games.len() > 1).then(|| {
            let pill = |id: String, label: SharedString, active: bool| {
                div()
                    .id(gpui::ElementId::Name(id.into()))
                    .h(px(26.))
                    .px(px(10.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(12.))
                    .when(active, |d| d.bg(rgb(S2())).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM))
                    .when(!active, |d| d.text_color(rgb(DIM)).hover(|s| s.bg(rgb(S1()))))
                    .child(label)
            };
            let mut bar = div().flex().flex_wrap().gap(px(4.)).px(px(4.)).child(
                pill("mc-filter-all".into(), t("All|versions"), self.game_filter.is_none()).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.game_filter = None;
                        cx.notify();
                    },
                )),
            );
            for g in games {
                let active = self.game_filter.as_deref() == Some(g.as_str());
                let g_click = g.clone();
                bar = bar.child(pill(format!("mc-filter-{g}"), SharedString::from(g), active).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.game_filter = Some(g_click.clone());
                        cx.notify();
                    },
                )));
            }
            bar
        });

        let mut list =
            div().id("rel-list").flex().flex_col().gap(px(4.)).overflow_y_scroll().flex_1().min_h(px(0.)).pb(px(20.));
        for r in &releases {
            let tag = r.tag_name.clone();
            let version = r.version().unwrap_or(&r.tag_name).to_owned();
            let mc = self.release_game(r);
            let on = selected.as_deref() == Some(&r.tag_name);
            let is = self.release_state(r, newest_tag.as_deref() == Some(r.tag_name.as_str()));
            let chip = match is {
                Is::Active => Some((t("Selected|version"), ACCENT)),
                Is::Installed => Some((t("Installed"), DIM)),
                Is::New => Some((t("New"), GOOD)),
                Is::Older => None,
            };
            let date = short_date(r.published_at.as_deref());
            let when = if date.is_empty() { format!("Minecraft {mc}") } else { format!("{date} · {mc}") };
            list =
                list.child(self.version_row(format!("rel-{tag}"), format!("Mors {version}"), when, on, chip).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.release_selected = Some(tag.clone());
                        this.read_notes(&tag);
                        cx.notify();
                    }),
                ));
        }
        let side_body = div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(filter_bar)
            .child(list)
            .into_any_element();
        let main = match selected.as_deref().and_then(|s| releases.iter().position(|r| r.tag_name == s)) {
            None => div()
                .pt(px(40.))
                .child(super::mods::empty_state(
                    "history",
                    if releases.is_empty() { t("Looking for Mors' versions…") } else { t("Pick a version") },
                    t("Every Mors release, its notes, and the ones on this computer."),
                ))
                .into_any_element(),
            Some(i) => {
                let is_newest = newest_tag.as_deref() == Some(releases[i].tag_name.as_str());
                self.release_view(releases[i].clone(), is_newest, cx).into_any_element()
            }
        };
        (side_body, main)
    }

    fn release_game(&self, r: &github::Release) -> String {
        if let Some(v) = r.version() {
            if let Some(g) = self.version_games.get(v) {
                return g.clone();
            }
        }
        r.game_version()
    }

    /// The line of the update check: when it last looked; while the player's own check runs, the
    /// Morse line; then its answer.
    pub fn check_view(&self) -> gpui::AnyElement {
        let line = || div().min_h(px(18.)).flex().items_center().gap(px(7.));
        let said = |name: &'static str, color: u32, words: SharedString| {
            line().child(icon(name, 13., color)).child(text(11.5, color).child(words)).into_any_element()
        };
        if self.checking {
            return line()
                .gap(px(10.))
                .child(super::play::morse_dots())
                .child(text(11.5, DIM).child(t("Checking…")))
                .into_any_element();
        }
        match &self.found {
            Some((Found::Latest, _)) => said("check", GOOD, t("Nothing newer is out")),
            Some((Found::New { mors, launcher }, _)) => {
                // Installed since the check: no longer news.
                let mors = mors.as_ref().filter(|v| self.installed.as_ref() != Some(v) && !self.kept.contains(v));
                // As it is now: the launcher's may have come or gone since.
                let launcher = launcher.as_ref().and(self.newer_launcher());
                match (mors, launcher) {
                    (Some(m), Some(_)) => {
                        said("download", ACCENT, trf("Mors {new} and a launcher update are out.", &[("new", m)]).into())
                    }
                    (Some(m), None) => said("download", ACCENT, trf("Mors {new} is out.", &[("new", m)]).into()),
                    (None, Some(v)) => {
                        said("download", ACCENT, trf("A launcher update is out: {v}.", &[("v", &v)]).into())
                    }
                    (None, None) => line().child(text(11.5, FAINT).child(t("Checked just now"))).into_any_element(),
                }
            }
            Some((Found::Failed(why), _)) => div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(said("info", BAD, t("The check failed")))
                .child(text(11.5, FAINT).w_full().line_height(px(16.)).child(why.clone()))
                .into_any_element(),
            _ => {
                let checked: SharedString = match self.checked {
                    Some(at) if self.offline => trf(
                        "No connection · checked {when}",
                        &[("when", &super::play::ago(std::time::SystemTime::now() - at.elapsed()))],
                    )
                    .into(),
                    Some(at) => trf(
                        "Checked {when}",
                        &[("when", &super::play::ago(std::time::SystemTime::now() - at.elapsed()))],
                    )
                    .into(),
                    None if self.offline => t("No connection to GitHub"),
                    None => t("Checking every minute"),
                };
                line().child(text(11.5, FAINT).child(checked)).into_any_element()
            }
        }
    }

    /// GitHub's releases, then every installed version they don't name (no network, or a release
    /// taken back): what is on the computer can always be seen and removed here.
    fn listed_releases(&self) -> Vec<github::Release> {
        let mut list = self.releases.clone();
        for version in self.installed.iter().chain(&self.kept) {
            if !list.iter().any(|r| r.version() == Some(version.as_str())) {
                list.push(github::Release {
                    tag_name: format!("mors-v{version}"),
                    assets: Vec::new(),
                    body: None,
                    published_at: None,
                    prerelease: false,
                    draft: false,
                });
            }
        }
        list
    }

    /// The Remove button of an installed version: it asks first.
    fn remove_button(&self, version: &str, disabled: Option<SharedString>, cx: &mut Context<Self>) -> gpui::AnyElement {
        let button = icon_text_button("rel-remove", "trash-2", t("Remove")).h(px(38.));
        if let Some(why) = disabled {
            return tip(button.opacity(0.4).cursor_default(), why).into_any_element();
        }
        let note = if self.installed.as_deref() != Some(version) {
            "Its build leaves the computer; your worlds, settings and profiles stay. You can install it again from this page."
        } else if self.kept.is_empty() {
            "It is the only version here: Mors has to be installed again to play. Your worlds, settings and profiles stay."
        } else {
            "This is the selected version: the newest of the other installed ones gets selected instead. Your worlds, settings and profiles stay."
        };
        let v = version.to_owned();
        button
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let v = v.clone();
                this.ask = Some(Ask::new("Remove Mors {name}?", &v.clone(), note, "Remove", move |this, cx| {
                    let v = v.clone();
                    this.version_job = Some((v.clone(), "Removing…"));
                    this.start(cx, move |h, tx| flow::remove_version(h, tx, &v));
                }));
                cx.notify();
            }))
            .into_any_element()
    }

    fn release_view(&mut self, r: github::Release, newest: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let version = r.version().unwrap_or(&r.tag_name).to_owned();
        let mc = self.release_game(&r);
        let active_game = self.active_game();
        let cross_mc = self.installed.is_some() && mc != active_game;
        let is = self.release_state(&r, newest);
        let tag = r.tag_name.clone();
        let size = r.package_size(manifest::platform());
        // This version's own job (install, switch, remove) while it runs.
        let job = self.version_job.clone().filter(|(v, _)| *v == version && self.busy);
        let other_busy = self.busy && job.is_none();
        // The newer release's own way in, beside whatever else runs.
        let pending = self.pending() == Some(version.as_str());
        let coming = if self.applying.as_deref() == Some(version.as_str()) {
            Some((trf("Installing Mors {v}…", &[("v", &version)]), None))
        } else {
            self.updating.as_ref().filter(|u| u.version == version).map(|u| {
                let share = (u.total > 0 && !u.unpacking).then(|| u.done as f32 / u.total as f32);
                (updating_words(u), share)
            })
        };
        let waits = pending
            && coming.is_none()
            && !self.offers_update()
            && self.waiting.as_deref() == Some(version.as_str())
            && self.update_failed.is_none();
        let (pill_word, pill_color) = match is {
            Is::Active => (t("Selected|version"), ACCENT),
            Is::Installed => (t("Installed"), DIM),
            Is::New => (t("New"), GOOD),
            Is::Older => (t("Not installed"), FAINT),
        };
        let meta = |name: &'static str, words: String| {
            div().flex().items_center().gap(px(7.)).child(icon(name, 13., FAINT)).child(text(12.5, DIM).child(words))
        };
        let mut metas = div().flex().flex_wrap().gap_x(px(20.)).gap_y(px(8.));
        if r.published_at.is_some() {
            metas = metas.child(meta("clock", date_time(r.published_at.as_deref())));
        }
        if let Some(s) = size {
            metas = metas
                .child(meta("download", format!("{:.0} {}", s as f64 / 1e6, if i18n::is_ru() { "МБ" } else { "MB" })));
        }
        metas = metas.child(meta("shield", tr("Signed: checked before it installs").into_owned()));
        if r.prerelease {
            metas = metas.child(meta("info", tr("Pre-release").into_owned()));
        }
        // The actions, or the progress where they were.
        let actions: gpui::AnyElement = if let Some((words, share)) = coming.clone() {
            div()
                .w(px(300.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(super::play::morse_dots())
                        .child(text(12.5, DIM).child(words)),
                )
                .children(share.map(|s| progress(s, 300.)))
                .into_any_element()
        } else if waits {
            text(13., DIM)
                .child(trf("Mors {v} is downloaded: it installs when the game closes.", &[("v", &version)]))
                .into_any_element()
        } else if let Some((_, what)) = &job {
            let (label, share, mb) = match &self.progress {
                Some((what_, done, total)) if *total > 0 => (
                    trf("Downloading {what}", &[("what", what_)]),
                    *done as f32 / *total as f32,
                    format!("{:.0} / {:.0} MB", *done as f64 / 1e6, *total as f64 / 1e6),
                ),
                _ => (
                    if self.status.is_empty() {
                        tr(what).into_owned()
                    } else {
                        super::play::status_words_pub(&self.status).to_string()
                    },
                    0.,
                    String::new(),
                ),
            };
            div()
                .w(px(300.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(text(13., INK).flex_1().child(label))
                        .child(text(12., DIM).child(mb)),
                )
                .child(progress(share, 300.))
                .into_any_element()
        } else {
            let disabled = other_busy || self.playing;
            let why = if self.playing {
                t("Close the game first.")
            } else {
                t("Wait: the launcher is busy with another step.")
            };
            let v1 = version.clone();
            let blocked = disabled.then(|| why.clone());
            let mut row = div().flex().items_center().gap(px(8.));
            match is {
                Is::Active => {
                    let dir = self.instance.as_ref().map(|i| i.home.clone());
                    row = row
                        .child(icon_text_button("rel-folder", "folder-open", t("Game folder")).h(px(38.)).on_click(
                            move |_: &ClickEvent, _, cx| {
                                if let Some(d) = &dir {
                                    cx.open_with_system(d);
                                }
                            },
                        ))
                        .child(self.remove_button(&version, blocked, cx));
                }
                Is::Installed => {
                    let play =
                        primary("rel-use", t("Select this version")).h(px(38.)).min_w(px(0.)).text_size(px(13.5));
                    if disabled {
                        row = row.child(tip(play.opacity(0.4).cursor_default(), why.clone()));
                    } else {
                        row = row.child(play.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let v = v1.clone();
                            this.version_job = Some((v.clone(), "Switching…"));
                            this.start(cx, move |h, tx| flow::activate(h, tx, &v));
                        })));
                    }
                    row = row.child(self.remove_button(&version, blocked, cx));
                }
                Is::New | Is::Older => {
                    let install = primary("rel-install", trf("Install {version}", &[("version", &version)]))
                        .h(px(38.))
                        .min_w(px(0.))
                        .text_size(px(13.5))
                        .child(icon("download", 15., ON_ACCENT));
                    if pending {
                        // It downloads beside the game, so nothing is in its way.
                        row =
                            row.child(install.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.ask_update(cx))));
                    } else if disabled {
                        row = row.child(tip(install.opacity(0.4).cursor_default(), why));
                    } else {
                        let v = version.clone();
                        row = row.child(install.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let tag = tag.clone();
                            this.version_job = Some((v.clone(), "Getting ready…"));
                            this.start(cx, move |h, tx| flow::install_tag(h, tx, &tag));
                        })));
                    }
                }
            }
            row.into_any_element()
        };
        let hint: Option<SharedString> = match is {
            _ if coming.is_some() || waits => None,
            Is::New | Is::Older if job.is_none() => Some(match &self.installed {
                Some(_) if cross_mc => trf(
                    "Minecraft {mc}: your {cur_game} build stays installed, and your worlds, settings and profiles stay.",
                    &[("mc", &mc), ("cur_game", &active_game)],
                )
                .into(),
                Some(cur) => trf(
                    "The Play button starts it from then on; Mors {cur} stays installed to go back to.",
                    &[("cur", cur)],
                )
                .into(),
                None => t("The Play button starts it from then on."),
            }),
            Is::Installed if job.is_none() && cross_mc => {
                Some(trf("Installed for Minecraft {mc}: switching needs no download.", &[("mc", &mc)]).into())
            }
            Is::Installed if job.is_none() => Some(t("Installed: switching to it needs no download.")),
            _ => None,
        };
        let failed = self
            .version_error
            .as_ref()
            .or(self.update_failed.as_ref())
            .filter(|(v, _)| *v == version)
            .map(|(_, e)| e.clone());
        let header = div()
            .p(px(22.))
            .rounded(px(16.))
            .bg(rgb(S1()))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .font_family(LOGO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(26.))
                            .text_color(rgb(INK))
                            .child(format!("Mors {version}")),
                    )
                    .child(
                        div()
                            .px(px(9.))
                            .py(px(3.))
                            .rounded(px(7.))
                            .bg(dim_rgba(pill_color, 0x22))
                            .text_size(px(12.))
                            .text_color(rgb(pill_color))
                            .child(pill_word),
                    )
                    .child(
                        div()
                            .px(px(9.))
                            .py(px(3.))
                            .rounded(px(7.))
                            .bg(rgb(S2()))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(icon("gamepad-2", 12., DIM))
                            .child(text(12., DIM).child(format!("Minecraft {mc}"))),
                    ),
            )
            .child(metas)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(actions)
                    .children(failed.map(|e| text(12.5, BAD).line_height(px(18.)).child(e)))
                    .children(hint.map(|h| text(12., FAINT).child(h))),
            );
        // The notes, as headings, points and paragraphs.
        let blocks = content::blocks(&content::changes(r.body.as_deref().unwrap_or_default()));
        let notes = if blocks.is_empty() {
            div().child(text(13., DIM).child(t("No notes for this version.")))
        } else {
            notes_column(blocks)
        };
        div().flex().flex_col().gap(px(14.)).max_w(px(760.)).child(header).child(
            div()
                .p(px(22.))
                .rounded(px(16.))
                .bg(rgb(S1()))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(text(13., FAINT).font_weight(FontWeight::MEDIUM).child(t("What's new")))
                .child(notes),
        )
    }
}

/// Notes as headings, points and paragraphs.
pub fn notes_column(blocks: Vec<Block>) -> gpui::Div {
    let mut notes = div().flex().flex_col().gap(px(10.));
    for b in blocks {
        notes = notes.child(match b {
            Block::Heading(h) => text(15., INK).font_weight(FontWeight::SEMIBOLD).pt(px(6.)).child(h),
            Block::Para(p) => text(13., DIM).line_height(px(20.)).child(p),
            Block::Item(s) => div()
                .flex()
                .gap(px(10.))
                .child(div().mt(px(8.)).size(px(5.)).flex_none().rounded_full().bg(rgb(ACCENT)))
                .child(text(13., INK).flex_1().min_w(px(0.)).line_height(px(20.)).child(s)),
        });
    }
    notes
}

/// `2026-11-30T00:13:28Z` → `30.11.2026`.
fn short_date(iso: Option<&str>) -> String {
    let Some(d) = iso.and_then(|s| s.get(..10)) else { return String::new() };
    let parts: Vec<&str> = d.split('-').collect();
    match parts.as_slice() {
        [y, m, d] => format!("{d}.{m}.{y}"),
        _ => d.to_owned(),
    }
}

/// `2026-11-30T00:13:28Z` → `30 November 2026, 03:13 · 10 h ago` in the computer's time zone.
fn date_time(iso: Option<&str>) -> String {
    let Some(when) = iso.and_then(super::mods::iso_time) else { return String::new() };
    let (y, mo, d, h, mi) = local_time(when);
    let months_ru = [
        "января",
        "февраля",
        "марта",
        "апреля",
        "мая",
        "июня",
        "июля",
        "августа",
        "сентября",
        "октября",
        "ноября",
        "декабря",
    ];
    let months_en = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let month = if i18n::is_ru() { months_ru[(mo - 1) as usize] } else { months_en[(mo - 1) as usize] };
    format!("{d} {month} {y}, {h:02}:{mi:02} · {}", super::play::ago(when))
}

/// A time as the computer's clock shows it: year, month, day, hour, minute.
fn local_time(when: std::time::SystemTime) -> (i64, i64, i64, i64, i64) {
    let secs = when.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    static OFFSET: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    let offset = *OFFSET.get_or_init(|| {
        mors_launcher::quiet(&mut std::process::Command::new("date"))
            .arg("+%z")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| {
                let s = s.trim();
                let sign = if s.starts_with('-') { -1 } else { 1 };
                let n: i64 = s.trim_start_matches(['+', '-']).parse().ok()?;
                Some(sign * ((n / 100) * 3600 + (n % 100) * 60))
            })
            .unwrap_or(0)
    });
    let t = secs + offset;
    let days = t.div_euclid(86_400);
    let rem = t.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, rem / 3600, rem % 3600 / 60)
}

/// How far the download of a newer release is, in words.
fn updating_words(u: &super::Updating) -> String {
    if u.unpacking {
        trf("Unpacking Mors {v}…", &[("v", &u.version)])
    } else if u.total > 0 {
        trf(
            "Downloading Mors {v} · {done} of {total} MB",
            &[("v", &u.version), ("done", &super::play::mb(u.done)), ("total", &super::play::mb(u.total))],
        )
    } else {
        trf("Downloading Mors {v}…", &[("v", &u.version)])
    }
}
