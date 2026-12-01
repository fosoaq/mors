//! The Versions page: every Mors release on the left (which one plays, which are installed, which
//! is new), the chosen one on the right: when it came out, its size, what it does next (install,
//! play this one, remove) with the progress where the button was, and its notes.

use super::{t, theme::*, Ask, Found, Launcher};
use gpui::{div, prelude::*, px, rgb, ClickEvent, Context, FontWeight, SharedString};
use mors_launcher::{
    content::{self, Block},
    flow, github, manifest,
    i18n::{self, tr, trf},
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
        let releases = self.listed_releases();
        let selected = self.release_selected.clone().or_else(|| releases.first().map(|r| r.tag_name.clone()));
        let mut list = div().id("rel-list").flex().flex_col().gap(px(4.)).overflow_y_scroll().flex_1().min_h(px(0.)).pb(px(20.));
        for (n, r) in releases.iter().enumerate() {
            let tag = r.tag_name.clone();
            let version = r.version().unwrap_or(&r.tag_name).to_owned();
            let on = selected.as_deref() == Some(&r.tag_name);
            let is = self.release_state(r, n == 0 && !self.releases.is_empty());
            let chip = match is {
                Is::Active => Some((t("Selected|version"), ACCENT)),
                Is::Installed => Some((t("Installed"), DIM)),
                Is::New => Some((t("New"), GOOD)),
                Is::Older => None,
            };
            list = list.child(
                div()
                    .id(gpui::ElementId::Name(format!("rel-{tag}").into()))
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
                            .child(text(14., if on { INK } else { DIM }).font_weight(FontWeight::SEMIBOLD).child(format!("Mors {version}")))
                            .child(text(11.5, FAINT).child(short_date(r.published_at.as_deref()))),
                    )
                    .children(chip.map(|(w, c)| {
                        div().px(px(8.)).py(px(2.)).rounded(px(6.)).bg(dim_rgba(c, 0x22)).text_size(px(11.)).text_color(rgb(c)).child(w)
                    }))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.release_selected = Some(tag.clone());
                        this.read_notes(&tag);
                        cx.notify();
                    })),
            );
        }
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
            .child(list);
        let main = match selected.as_deref().and_then(|s| releases.iter().position(|r| r.tag_name == s)) {
            None => div()
                .pt(px(40.))
                .child(super::mods::empty_state(
                    "history",
                    if releases.is_empty() { t("Looking for Mors' versions…") } else { t("Pick a version") },
                    t("Every Mors release, its notes, and the ones on this computer."),
                ))
                .into_any_element(),
            Some(i) => self.release_view(releases[i].clone(), i == 0 && !self.releases.is_empty(), cx).into_any_element(),
        };
        div().size_full().flex().child(side).child(div().id("rel-main").flex_1().min_w(px(0.)).h_full().overflow_y_scroll().pl(px(14.)).pr(px(36.)).pt(px(24.)).pb(px(30.)).child(main))
    }

    /// The line of the update check: when it last looked; while the player's own check runs, the
    /// Morse line; then its answer.
    pub fn check_view(&self) -> gpui::AnyElement {
        let line = || div().min_h(px(18.)).flex().items_center().gap(px(7.));
        let said = |name: &'static str, color: u32, words: SharedString| {
            line().child(icon(name, 13., color)).child(text(11.5, color).child(words)).into_any_element()
        };
        if self.checking {
            return line().gap(px(10.)).child(super::play::morse_dots()).child(text(11.5, DIM).child(t("Checking…"))).into_any_element();
        }
        match &self.found {
            Some((Found::Latest, _)) => said("check", GOOD, t("Nothing newer is out")),
            Some((Found::New { mors, launcher }, _)) => {
                // Installed since the check: no longer news.
                let mors = mors.as_ref().filter(|v| self.installed.as_ref() != Some(v) && !self.kept.contains(v));
                // As it is now: the launcher's may have come or gone since.
                let launcher = launcher.as_ref().and(self.newer_launcher());
                match (mors, launcher) {
                    (Some(m), Some(_)) => said("download", ACCENT, trf("Mors {new} and a launcher update are out.", &[("new", m)]).into()),
                    (Some(m), None) => said("download", ACCENT, trf("Mors {new} is out.", &[("new", m)]).into()),
                    (None, Some(v)) => said("download", ACCENT, trf("A launcher update is out: {v}.", &[("v", &v)]).into()),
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
                    Some(at) => trf("Checked {when}", &[("when", &super::play::ago(std::time::SystemTime::now() - at.elapsed()))]).into(),
                    None => t("Checking every five minutes"),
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
                (super::play::updating_words(u), share)
            })
        };
        let waits = pending && coming.is_none() && !self.offers_update() && self.waiting.as_deref() == Some(version.as_str()) && self.update_failed.is_none();
        let (pill_word, pill_color) = match is {
            Is::Active => (t("Selected|version"), ACCENT),
            Is::Installed => (t("Installed"), DIM),
            Is::New => (t("New"), GOOD),
            Is::Older => (t("Not installed"), FAINT),
        };
        let meta = |name: &'static str, words: String| div().flex().items_center().gap(px(7.)).child(icon(name, 13., FAINT)).child(text(12.5, DIM).child(words));
        let mut metas = div().flex().flex_wrap().gap_x(px(20.)).gap_y(px(8.));
        if r.published_at.is_some() {
            metas = metas.child(meta("clock", date_time(r.published_at.as_deref())));
        }
        if let Some(s) = size {
            metas = metas.child(meta("download", format!("{:.0} {}", s as f64 / 1e6, if i18n::is_ru() { "МБ" } else { "MB" })));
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
                .child(div().flex().items_center().gap(px(12.)).child(super::play::morse_dots()).child(text(12.5, DIM).child(words)))
                .children(share.map(|s| progress(s, 300.)))
                .into_any_element()
        } else if waits {
            text(13., DIM).child(trf("Mors {v} is downloaded: it installs when the game closes.", &[("v", &version)])).into_any_element()
        } else if let Some((_, what)) = &job {
            let (label, share, mb) = match &self.progress {
                Some((what_, done, total)) if *total > 0 => (
                    trf("Downloading {what}", &[("what", what_)]),
                    *done as f32 / *total as f32,
                    format!("{:.0} / {:.0} MB", *done as f64 / 1e6, *total as f64 / 1e6),
                ),
                _ => (
                    if self.status.is_empty() { tr(what).into_owned() } else { super::play::status_words_pub(&self.status).to_string() },
                    0.,
                    String::new(),
                ),
            };
            div()
                .w(px(300.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().flex().items_center().gap(px(8.)).child(text(13., INK).flex_1().child(label)).child(text(12., DIM).child(mb)))
                .child(progress(share, 300.))
                .into_any_element()
        } else {
            let disabled = other_busy || self.playing;
            let why = if self.playing { t("Close the game first.") } else { t("Wait: the launcher is busy with another step.") };
            let v1 = version.clone();
            let blocked = disabled.then(|| why.clone());
            let mut row = div().flex().items_center().gap(px(8.));
            match is {
                Is::Active => {
                    let dir = self.instance.as_ref().map(|i| i.home.clone());
                    row = row
                        .child(icon_text_button("rel-folder", "folder-open", t("Game folder")).h(px(38.)).on_click(move |_: &ClickEvent, _, cx| {
                            if let Some(d) = &dir {
                                cx.open_with_system(d);
                            }
                        }))
                        .child(self.remove_button(&version, blocked, cx));
                }
                Is::Installed => {
                    let play = primary("rel-use", t("Select this version")).h(px(38.)).min_w(px(0.)).text_size(px(13.5));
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
                    let install = primary("rel-install", trf("Install {version}", &[("version", &version)])).h(px(38.)).min_w(px(0.)).text_size(px(13.5)).child(icon("download", 15., ON_ACCENT));
                    if pending {
                        // It downloads beside the game, so nothing is in its way.
                        row = row.child(install.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.ask_update(cx))));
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
                Some(cur) => trf("The Play button starts it from then on; Mors {cur} stays installed to go back to.", &[("cur", cur)]).into(),
                None => t("The Play button starts it from then on."),
            }),
            Is::Installed if job.is_none() => Some(t("Installed: switching to it needs no download.")),
            _ => None,
        };
        let failed = self.version_error.as_ref().or(self.update_failed.as_ref()).filter(|(v, _)| *v == version).map(|(_, e)| e.clone());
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
                    .child(div().font_family(LOGO).font_weight(FontWeight::BOLD).text_size(px(26.)).text_color(rgb(INK)).child(format!("Mors {version}")))
                    .child(div().px(px(9.)).py(px(3.)).rounded(px(7.)).bg(dim_rgba(pill_color, 0x22)).text_size(px(12.)).text_color(rgb(pill_color)).child(pill_word)),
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
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .max_w(px(760.))
            .child(header)
            .child(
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
    let months_ru = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
    let months_en = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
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
