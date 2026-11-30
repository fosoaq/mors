//! The Versions page: every Mors release with its notes, which one is in use, installing another
//! (an older one too), new versions by themselves, checking now, and a star on GitHub.

use super::{t, theme::*, Launcher, REPO_LINK};
use gpui::{div, prelude::*, px, rgb, ClickEvent, Context, FontWeight};
use mors_launcher::{
    flow,
    i18n::{tr, trf},
};

impl Launcher {
    pub fn versions_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let installed = self.installed.clone();
        let selected = self
            .release_selected
            .clone()
            .or_else(|| self.releases.first().map(|r| r.tag_name.clone()));
        let list = self.releases.iter().map(|r| {
            let tag = r.tag_name.clone();
            let version = r.version().unwrap_or(&r.tag_name).to_owned();
            let on = selected.as_deref() == Some(&r.tag_name);
            let in_use = installed.as_deref() == Some(version.as_str());
            div()
                .id(gpui::ElementId::Name(format!("rel-{tag}").into()))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(9.))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .when(on, |d| d.bg(rgb(S2)))
                .hover(|s| s.bg(rgb(S2)))
                .child(text(13.5, if on { INK } else { DIM }).child(version))
                .child(div().flex_1())
                .child(text(11.5, if in_use { ACCENT } else { FAINT }).child(if in_use {
                    t("in use")
                } else {
                    date(r.published_at.as_deref()).into()
                }))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.release_selected = Some(tag.clone());
                    cx.notify();
                }))
        }).collect::<Vec<_>>();
        let release = selected.as_deref().and_then(|s| self.releases.iter().find(|r| r.tag_name == s)).cloned();
        let right = match release {
            None => div()
                .child(text(13., DIM).child(if self.releases.is_empty() {
                    t("Looking for Mors' versions…")
                } else {
                    t("Pick a version on the left.")
                }))
                .into_any_element(),
            Some(r) => {
                let version = r.version().unwrap_or(&r.tag_name).to_owned();
                let in_use = installed.as_deref() == Some(version.as_str());
                let tag = r.tag_name.clone();
                let notes = r.body.clone().unwrap_or_default();
                let note_lines = notes.lines().filter(|l| !l.trim().is_empty()).map(|l| {
                    let l = l.trim();
                    match l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
                        Some(item) => text(13., DIM).child(format!("·  {item}")),
                        None => text(13., INK).child(l.trim_start_matches('#').trim().to_owned()),
                    }
                });
                let action = if in_use {
                    text(13., FAINT).px(px(4.)).child(t("In use")).into_any_element()
                } else {
                    button("rel-install", trf("Install {version}", &[("version", &version)]))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let tag = tag.clone();
                            this.start(cx, move |h, tx| flow::install_tag(h, tx, &tag));
                        }))
                        .into_any_element()
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(text(22., INK).font_weight(FontWeight::SEMIBOLD).child(format!("Mors {version}")))
                            .child(text(12.5, DIM).child(format!(
                                "{} · {}",
                                date(r.published_at.as_deref()),
                                tr("signature checked on install")
                            ))),
                    )
                    .child(div().flex().flex_col().gap(px(8.)).max_w(px(620.)).children(note_lines))
                    .child(div().flex().items_center().gap(px(6.)).child(action))
                    .into_any_element()
            }
        };
        div()
            .size_full()
            .flex()
            .child(
                div()
                    .w(px(280.))
                    .flex_none()
                    .pl(px(32.))
                    .pr(px(14.))
                    .pt(px(24.))
                    .pb(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(text(12.5, FAINT).px(px(10.)).pb(px(6.)).child(t("Mors versions")))
                    .child(div().id("rel-list").flex().flex_col().gap(px(2.)).overflow_y_scroll().children(list)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .pl(px(24.))
                    .pr(px(48.))
                    .pt(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(22.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(switch("auto-install", self.settings.auto_install).on_click(cx.listener(
                                        |this, _: &ClickEvent, _, cx| {
                                            this.settings.auto_install = !this.settings.auto_install;
                                            this.save_settings();
                                            cx.notify();
                                        },
                                    )))
                                    .child(text(13., DIM).child(t("Install new versions by themselves"))),
                            )
                            .child(div().flex_1())
                            .child(
                                link("check-now", if self.busy { t("Checking…") } else { t("Check for updates") })
                                    .child(icon("refresh", 14., DIM))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.check_now(cx);
                                        this.toast(tr("Asking GitHub…").into_owned());
                                    })),
                            )
                            .child(
                                button("star", t("Star on GitHub"))
                                    .child(icon("star", 14., ACCENT))
                                    .on_click(|_: &ClickEvent, _, cx| cx.open_url(REPO_LINK)),
                            ),
                    )
                    .child(div().id("rel-notes").flex_1().overflow_y_scroll().child(right)),
            )
    }
}

/// `2026-11-30T00:13:28Z` → `30.11.2026`.
fn date(iso: Option<&str>) -> String {
    let Some(d) = iso.and_then(|s| s.get(..10)) else { return String::new() };
    let parts: Vec<&str> = d.split('-').collect();
    match parts.as_slice() {
        [y, m, d] => format!("{d}.{m}.{y}"),
        _ => d.to_owned(),
    }
}
