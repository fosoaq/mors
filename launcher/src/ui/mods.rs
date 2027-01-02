//! The Content page: everything in Mors' game folder and the catalogue to add more. Mods (Mors
//! first, with its switch), resource packs, shaders, data packs, worlds and the server list, each
//! installed list a click from its catalogue (Modrinth's, like Modrinth's own app: pictures,
//! counts, sorting, categories, pages; or Horizon's registry). A click on anything opens its page.

use super::{Ask, Launcher, field::Key, t, theme::*};
use gpui::{
    ClickEvent, Context, FontWeight, Image, ImageFormat, KeyDownEvent, ObjectFit, SharedString, Window, div, img,
    prelude::*, px, rgb,
};
use mors_launcher::{
    cli::{Cli, INSTANCE},
    content::{self, Block, Datapack, Hit, Kind as CKind, Project, Server, Sort, World},
    i18n::{self, tr, trf},
    mods::{self, Item, Tag, What},
    registry,
    stats::{self, Status},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, SystemTime},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Mods,
    Resource,
    Shaders,
    Datapacks,
    Worlds,
    Servers,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Mods => "Mods",
            Tab::Resource => "Resource packs",
            Tab::Shaders => "Shaders",
            Tab::Datapacks => "Data packs",
            Tab::Worlds => "Worlds",
            Tab::Servers => "Servers",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Tab::Mods => "box",
            Tab::Resource => "palette",
            Tab::Shaders => "sun",
            Tab::Datapacks => "database",
            Tab::Worlds => "earth",
            Tab::Servers => "server",
        }
    }

    fn kind(self) -> Option<CKind> {
        match self {
            Tab::Mods => Some(CKind::Mod),
            Tab::Resource => Some(CKind::Resource),
            Tab::Shaders => Some(CKind::Shader),
            Tab::Datapacks => Some(CKind::Datapack),
            _ => None,
        }
    }
}

/// An open page of one thing.
#[derive(Clone)]
pub struct Detail {
    pub hit: Hit,
    pub project: Option<Project>,
    pub error: Option<String>,
    pub installed: Option<Item>,
    /// From Horizon's registry (no Modrinth page to load).
    pub horizon: bool,
}

pub struct Job {
    pub step: &'static str,
    pub done: u64,
    pub total: u64,
}

pub struct ModsState {
    /// The Library's folders watch: running, and what they held at the last look.
    pub watching: bool,
    pub seen: u64,
    pub tab: Tab,
    pub find: bool,
    pub horizon: bool,
    pub installed: Vec<Item>,
    pub loaded: bool,
    pub results: Vec<Hit>,
    pub total: u64,
    pub page: u64,
    pub per_page: u64,
    pub sort: Sort,
    pub category: Option<String>,
    pub categories: HashMap<&'static str, Vec<String>>,
    pub everything: bool,
    pub searching: bool,
    pub error: Option<String>,
    /// Support words from Horizon's program for Modrinth's Java mods, by slug.
    pub support: HashMap<String, String>,
    pub menu: Option<String>,
    /// Installs under way, by the catalogue row's id: the step and how far (bytes; 0 = unknown).
    pub jobs: HashMap<String, Job>,
    /// Rows installed in this run (shown as installed before the list is read again).
    pub done: HashSet<String>,
    /// Rows whose install failed, and why (the button offers to try again).
    pub failed: HashMap<String, String>,
    /// Pictures by address, and the ones on their way.
    pub pictures: HashMap<String, Arc<Image>>,
    pub fetching: HashSet<String>,
    /// Installed projects' icon addresses.
    pub project_icons: HashMap<String, String>,
    pub detail: Option<Detail>,
    pub open_first: bool,
    /// An open dropdown: "sort", "per", "cat", "world".
    pub drop: Option<&'static str>,
    pub mors_menu: bool,
    /// A Build under way: its latest step.
    pub build: Option<String>,
    pub worlds: Vec<World>,
    pub worlds_loaded: bool,
    pub world_open: Option<String>,
    pub datapacks: Vec<Datapack>,
    /// The world a data pack goes into.
    pub target_world: Option<String>,
    pub servers: Vec<Server>,
    pub servers_loaded: bool,
    pub statuses: HashMap<String, Option<Status>>,
    pub adding_server: bool,
    /// Horizon's registry entries, once read.
    pub registry: Option<Vec<registry::Entry>>,
    pub registry_reading: bool,
    /// Mors' signed first-party optional mods (`EMI`, `Horizonmatica`, …), pinned at the top of Discover → Mods.
    pub first_party: mors_launcher::first_party::Index,
    /// The ready builds of the installed Mors: a first-party mod is shown, installed and switched on only once one of
    /// them holds its version (nothing is listed for a release before 0.29.0: all are).
    pub ready: Vec<mors_launcher::manifest::PrebuiltBuild>,
    /// The mods an automatic build was started for (so a build that failed is not tried again at once).
    pub auto_built: HashSet<String>,
}

impl Default for ModsState {
    fn default() -> Self {
        ModsState {
            watching: false,
            seen: 0,
            tab: Tab::Mods,
            find: false,
            horizon: true,
            installed: Vec::new(),
            loaded: false,
            results: Vec::new(),
            total: 0,
            page: 0,
            per_page: 20,
            sort: Sort::Relevance,
            category: None,
            categories: HashMap::new(),
            everything: false,
            searching: false,
            error: None,
            support: HashMap::new(),
            menu: None,
            jobs: HashMap::new(),
            done: HashSet::new(),
            failed: HashMap::new(),
            pictures: HashMap::new(),
            fetching: HashSet::new(),
            project_icons: HashMap::new(),
            detail: None,
            open_first: false,
            drop: None,
            mors_menu: false,
            build: None,
            worlds: Vec::new(),
            worlds_loaded: false,
            world_open: None,
            datapacks: Vec::new(),
            target_world: None,
            servers: Vec::new(),
            servers_loaded: false,
            statuses: HashMap::new(),
            adding_server: false,
            registry: None,
            registry_reading: false,
            first_party: mors_launcher::first_party::embedded(),
            ready: Vec::new(),
            auto_built: HashSet::new(),
        }
    }
}

fn kind_key(k: CKind) -> &'static str {
    k.cli()
}

/// Mors' own icon as the app's is drawn (assets/icon): an amber M in the logo's font, on a plate
/// that stands off the page (the app's graphite would be lost in it).
fn mors_tile(size: f32) -> impl IntoElement {
    div()
        .size(px(size))
        .rounded(px((size * 0.24).round()))
        .bg(rgb(S2()))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .font_family(LOGO)
                .font_weight(FontWeight::BOLD)
                .text_size(px((size * 0.52).round()))
                .text_color(rgb(ACCENT))
                .child("M"),
        )
}

impl Launcher {
    pub(super) fn mods_cli(&self) -> Option<Cli> {
        let c = self.home.load().cli.filter(|c| c.present())?;
        Some(Cli::new(c.program, &self.home))
    }

    /// A picture from the web, once it is here; asked for the first time it is wanted.
    pub fn picture(&mut self, url: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        if let Some(p) = self.mods.pictures.get(url) {
            return Some(p.clone());
        }
        if !self.mods.fetching.insert(url.to_owned()) {
            return None;
        }
        let cache = self.home.root.join("pictures");
        let url = url.to_owned();
        cx.spawn(async move |this, cx| {
            let u = url.clone();
            let bytes = cx.background_executor().spawn(async move { content::picture(&cache, &u) }).await;
            let format = bytes.as_deref().and_then(content::format_of).and_then(|f| match f {
                "png" => Some(ImageFormat::Png),
                "jpeg" => Some(ImageFormat::Jpeg),
                "gif" => Some(ImageFormat::Gif),
                "webp" => Some(ImageFormat::Webp),
                "svg" => Some(ImageFormat::Svg),
                _ => None,
            });
            let _ = this.update(cx, |this, cx| {
                if let (Some(b), Some(f)) = (bytes, format) {
                    this.mods.pictures.insert(url, Arc::new(Image::from_bytes(f, b)));
                }
                cx.notify();
            });
        })
        .detach();
        None
    }

    /// A project's picture (or a quiet tile while it comes).
    fn tile(
        &mut self,
        url: Option<&str>,
        size: f32,
        fallback: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let picture = url.and_then(|u| self.picture(u, cx));
        let r = (size * 0.24).round();
        match picture {
            Some(p) => img(p).size(px(size)).rounded(px(r)).flex_none().object_fit(ObjectFit::Cover).into_any_element(),
            None => div()
                .size(px(size))
                .rounded(px(r))
                .bg(rgb(S2()))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon(fallback, (size * 0.42).round(), FAINT))
                .into_any_element(),
        }
    }

    /// Lists what is installed again (on opening the page and after a change).
    pub fn mods_reload(&mut self, cx: &mut Context<Self>) {
        let Some(cli) = self.mods_cli() else { return };
        self.mods.loaded = true;
        let home_for_reload = self.home.clone();
        let mors_on = self.settings.mors_on;
        let versions = self.home.versions();
        cx.spawn(async move |this, cx| {
            let list = cx
                .background_executor()
                .spawn(async move {
                    mors_launcher::first_party::migrate_once(&home_for_reload, &cli);
                    mods::adopt_content(&cli);
                    mods::installed(&cli).map(|mut l| {
                        // Compare against the build Play will actually start for the installed Mors
                        // version (not `instances.json`, which lags right after a Mors update).
                        let active = mors_launcher::native::active_build(&home_for_reload, mors_on).unwrap_or_default();
                        let off = mods::disabled_ids(&cli.instance_home());
                        let mut built = if mors_on { mods::built_in(&versions, &active, &off) } else { Vec::new() };
                        // A mod from the native mods folder has its own row (core built-in mods stay).
                        let own = mors_launcher::native::folder_ids(&cli.native_home());
                        built.retain(|b| b.what == What::Core || !own.contains(&b.id));
                        built.extend(mods::native_files(
                            &cli.native_home(),
                            &versions,
                            if mors_on { &active } else { "" },
                            &off,
                        ));
                        built.append(&mut l);
                        built
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match list {
                    Ok(mut l) => {
                        // A pack from the registry is listed by its file: its name instead.
                        for i in l.iter_mut().filter(|i| matches!(i.what, What::Pack { .. }) && i.title == i.id) {
                            if let Some(e) = this.mods.registry.as_ref().and_then(|r| {
                                r.iter().find(|e| !e.name.is_empty() && e.versions.iter().any(|v| v.file == i.id))
                            }) {
                                i.title = e.name.clone();
                            }
                        }
                        let want: Vec<String> = l
                            .iter()
                            .filter_map(|i| i.project.clone())
                            .filter(|p| !this.mods.project_icons.contains_key(p))
                            .collect();
                        this.mods.installed = l;
                        if !want.is_empty() {
                            cx.spawn(async move |this, cx| {
                                let found =
                                    cx.background_executor().spawn(async move { content::icons_of(&want) }).await;
                                let _ = this.update(cx, |this, cx| {
                                    this.mods.project_icons.extend(found);
                                    cx.notify();
                                });
                            })
                            .detach();
                        }
                    }
                    Err(e) => this.toast(e),
                }
                this.auto_build_ready(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Fills the catalogue's page: Horizon's registry (read once an hour) or Modrinth.
    pub fn mods_search(&mut self, cx: &mut Context<Self>) {
        let Some(kind) = self.mods.tab.kind() else { return };
        let (q, sort, category, everything, page, per, horizon, game) = (
            self.mods_query.text.clone(),
            self.mods.sort,
            self.mods.category.clone(),
            self.mods.everything,
            self.mods.page,
            self.mods.per_page,
            self.mods.horizon,
            self.active_game(),
        );
        self.mods.searching = true;
        self.mods.error = None;
        if horizon {
            if let Some(all) = self.mods.registry.clone() {
                self.registry_page(&all, kind, &q);
                return;
            }
            self.registry_load(cx);
            return;
        }
        if !self.mods.categories.contains_key(kind_key(kind)) {
            cx.spawn(async move |this, cx| {
                let list = cx.background_executor().spawn(async move { content::categories(kind) }).await;
                if let Ok(list) = list {
                    let _ = this.update(cx, |this, cx| {
                        this.mods.categories.insert(kind_key(kind), list);
                        cx.notify();
                    });
                }
            })
            .detach();
        }
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    content::search(kind, &q, sort, category.as_deref(), everything, &game, page * per, per)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.mods.searching = false;
                match r {
                    Ok(p) => {
                        this.mods.results = p.hits;
                        this.mods.total = p.total;
                        this.open_first_if_asked(cx);
                    }
                    Err(e) => {
                        this.mods.results.clear();
                        this.mods.total = 0;
                        this.mods.error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Horizon's registry for Discover: the entries kept from last time at once, then its index
    /// read again behind them when they are over an hour old (at the launcher's start, so the page
    /// is ready when it opens). One reading at a time.
    pub fn registry_load(&mut self, cx: &mut Context<Self>) {
        if self.mods.registry_reading {
            return;
        }
        let home = self.home.root.clone();
        let mut fresh = false;
        if self.mods.registry.is_none() {
            if let Some((entries, f)) = registry::cached(&home) {
                self.mods.registry = Some(entries);
                fresh = f;
                self.registry_shown(cx);
            }
        }
        if fresh {
            return;
        }
        self.mods.registry_reading = true;
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { registry::refresh(&home) }).await;
            let _ = this.update(cx, |this, cx| {
                this.mods.registry_reading = false;
                match r {
                    Ok(all) => {
                        this.mods.registry = Some(all);
                        this.registry_shown(cx);
                    }
                    // With a kept list on the page, a failed re-read changes nothing.
                    Err(e) if this.mods.registry.is_none() => {
                        this.mods.searching = false;
                        this.mods.error = Some(e);
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The registry changed: the catalogue's page shows it, if it is the one open.
    fn registry_shown(&mut self, cx: &mut Context<Self>) {
        if self.mods.horizon && self.mods.find && self.mods.tab.kind().is_some() {
            self.mods_search(cx);
        }
    }

    /// The registry's entries for this tab as the page's rows.
    fn registry_page(&mut self, all: &[registry::Entry], kind: CKind, q: &str) {
        let kinds: &[&str] = match kind {
            CKind::Mod => &["native-mod", "mod"],
            CKind::Resource => &["resourcepack"],
            CKind::Shader => &["shader", "shaderpack"],
            CKind::Datapack => &["datapack"],
        };
        let game = self.active_game();
        let mut found: Vec<&registry::Entry> = registry::search(all, kinds, q, &game);
        match self.mods.sort {
            Sort::Newest | Sort::Updated => found.sort_by(|a, b| {
                let d = |e: &registry::Entry| e.versions.iter().map(|v| v.published.clone()).max().unwrap_or_default();
                d(b).cmp(&d(a))
            }),
            _ => {}
        }
        self.mods.total = found.len() as u64;
        let per = self.mods.per_page as usize;
        let start = (self.mods.page as usize * per).min(found.len());
        self.mods.results = found[start..(start + per).min(found.len())]
            .iter()
            .map(|e| Hit {
                id: e.id.clone(),
                slug: e.id.clone(),
                title: if e.name.is_empty() { e.id.clone() } else { e.name.clone() },
                summary: e.summary.clone(),
                author: e.authors.join(", "),
                icon: e.icon_url(),
                updated: e
                    .versions
                    .iter()
                    .map(|v| v.published.clone())
                    .max()
                    .map(|d| format!("{d}T12:00:00Z"))
                    .unwrap_or_default(),
                categories: e.categories.clone(),
                page: e.source.clone(),
                ..Default::default()
            })
            .collect();
        self.mods.searching = false;
    }

    fn open_first_if_asked(&mut self, cx: &mut Context<Self>) {
        if self.mods.open_first {
            self.mods.open_first = false;
            if let Some(h) = self.mods.results.first().cloned() {
                let horizon = self.mods.horizon;
                self.open_detail(h, None, horizon, cx);
            }
        }
    }

    /// Looks up a signed first-party mod entry by id (`"emi"`, `"mors:emi"`).
    fn first_party_entry(&self, id_or_slug: &str) -> Option<mors_launcher::first_party::Entry> {
        let id = id_or_slug.strip_prefix("mors:").unwrap_or(id_or_slug);
        self.mods.first_party.mods.iter().find(|e| e.id == id).cloned()
    }

    fn first_party_hit(&self, e: &mors_launcher::first_party::Entry) -> Hit {
        Hit {
            id: format!("mors:{}", e.id),
            slug: e.id.clone(),
            title: e.name.clone(),
            summary: e.summary.clone(),
            author: e.authors.join(", "),
            icon: mors_launcher::first_party::icon_url(&self.home, e),
            updated: e.published.clone(),
            categories: e.categories.clone(),
            page: e.homepage.clone(),
            ..Default::default()
        }
    }

    fn first_party_project(&self, e: &mors_launcher::first_party::Entry) -> Project {
        let mut links = Vec::new();
        if e.issues.starts_with("https://") {
            links.push(("Issues", e.issues.clone()));
        }
        let mut body = e.description.clone();
        if !e.changelog.is_empty() {
            body.push_str(&format!("\n\n## What's in {}\n{}", e.version, e.changelog));
        }
        if !e.credits.is_empty() {
            body.push_str(&format!("\n\n## Credits\n{}", e.credits));
        }
        Project {
            id: format!("mors:{}", e.id),
            slug: e.id.clone(),
            title: e.name.clone(),
            summary: e.summary.clone(),
            body: body.trim().to_owned(),
            icon: mors_launcher::first_party::icon_url(&self.home, e),
            updated: e.published.clone(),
            license: e.license.clone(),
            categories: e.categories.clone(),
            versions: vec![self.active_game()],
            links,
            page: if e.homepage.starts_with("https://") { e.homepage.clone() } else { String::new() },
            ..Default::default()
        }
    }

    /// Opens a thing's page and loads it from Modrinth.
    pub fn open_detail(&mut self, hit: Hit, installed: Option<Item>, horizon: bool, cx: &mut Context<Self>) {
        if let Some(fp) = hit.id.strip_prefix("mors:").and_then(|id| self.first_party_entry(id)) {
            let project = Some(self.first_party_project(&fp));
            self.mods.detail = Some(Detail { hit, project, error: None, installed, horizon: true });
            cx.notify();
            return;
        }
        let id = if hit.id.is_empty() { hit.slug.clone() } else { hit.id.clone() };
        self.mods.detail = Some(Detail { hit, project: None, error: None, installed, horizon });
        if horizon || id.is_empty() {
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn({
                    let id = id.clone();
                    async move { content::project(&id) }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(d) = this.mods.detail.as_mut().filter(|d| d.hit.id == id || d.hit.slug == id) {
                    match r {
                        Ok(p) => d.project = Some(p),
                        Err(e) => d.error = Some(e),
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Asks before a mod or pack leaves the game.
    pub fn ask_remove(&mut self, item: Item) {
        let name = if item.title.is_empty() { item.id.clone() } else { item.title.clone() };
        let note = match item.what {
            What::Native => "Its file leaves the native mods folder. The mod stays in the game until you press Build.",
            What::Mod | What::Hmod | What::Built | What::Core => {
                "It leaves the game, and the worlds lose what only it adds. You can install it again from Discover."
            }
            What::Pack { shader: true } => "The shader leaves the game. You can install it again from Discover.",
            What::Pack { .. } => "The pack leaves the game. You can install it again from Discover.",
        };
        self.ask = Some(Ask::new("Remove “{name}”?", &name, note, "Remove", move |this, cx| {
            this.mods.detail = None;
            let it = item.clone();
            this.mods_do(cx, move |cli| mods::remove(cli, &it));
        }));
    }

    /// Builds the native mods in the instance's `horizon-native-mods/` after the player agrees:
    /// they run with full access to the computer, so nothing builds unasked.
    /// Runs a change in the background, then lists again.
    fn mods_do(&mut self, cx: &mut Context<Self>, job: impl FnOnce(&Cli) -> Result<(), String> + Send + 'static) {
        let Some(cli) = self.mods_cli() else { return };
        self.mods.auto_built.clear();
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { job(&cli) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(e) = r {
                    this.toast(e);
                }
                this.mods_reload(cx);
                this.worlds_reload(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Why a catalogue row can't be installed now, if it can't.
    fn cannot_install(&self, h: &Hit, horizon: bool, no_world: bool) -> Option<SharedString> {
        if h.id.starts_with("mors:") {
            return None;
        }
        let entry =
            horizon.then(|| self.mods.registry.as_ref().and_then(|r| r.iter().find(|e| e.id == h.id))).flatten();
        if no_world {
            return Some(t("Make a world in the game first: a data pack goes into a world."));
        }
        if entry.is_some_and(|e| !e.installable()) {
            return Some(t("Horizon's registry has no file for it."));
        }
        if self.mods.support.get(&h.slug).is_some_and(|s| s == "Doesn't run") {
            return Some(t("Everything it does is Java code, which Horizon doesn't run."));
        }
        None
    }

    /// Installs a catalogue row, its progress on the row: a Modrinth project through Horizon's
    /// program; a registry entry's file from its author's GitHub (a `.hmod` into `horizon-mods/`,
    /// a pack through `packs add`, a data pack into the world). A pack is turned on after, or it
    /// would do nothing in the game.
    fn install_hit(&mut self, hit: &Hit, cx: &mut Context<Self>) {
        let kind = self.mods.tab.kind();
        let world = (kind == Some(CKind::Datapack)).then(|| self.target_world()).flatten();
        let horizon = self.mods.horizon;
        if let Some(why) = self.cannot_install(hit, horizon, kind == Some(CKind::Datapack) && world.is_none()) {
            self.toast(why.to_string());
            return;
        }
        if self.mods.jobs.contains_key(&hit.id) {
            return;
        }
        let Some(cli) = self.mods_cli() else {
            self.toast(tr("Install Mors first.").into_owned());
            return;
        };
        let first_party = hit.id.strip_prefix("mors:").and_then(|id| self.first_party_entry(id));
        // Never a version that is not built yet (it is not listed either; this is for a page opened before).
        if first_party.as_ref().is_some_and(|fp| !mors_launcher::first_party::offered(&self.mods.ready, fp)) {
            self.toast(tr("This version is being prepared and comes in a few minutes.").into_owned());
            return;
        }
        let entry = if first_party.is_some() {
            None
        } else {
            horizon
                .then(|| self.mods.registry.as_ref().and_then(|r| r.iter().find(|e| e.id == hit.id).cloned()))
                .flatten()
        };
        let id = hit.id.clone();
        let name = hit.title.clone();
        let native_added = first_party.is_some() || entry.as_ref().is_some_and(|e| e.native());
        self.mods.failed.remove(&id);
        self.mods.jobs.insert(id.clone(), Job { step: "Starting…", done: 0, total: 0 });
        let home_for_dl = self.home.clone();
        let dir = self.home.downloads().join("registry");
        let slug = if hit.slug.is_empty() { hit.id.clone() } else { hit.slug.clone() };
        let (tx, rx) = async_channel::unbounded::<(&'static str, u64, u64)>();
        let job_id = id.clone();
        cx.spawn(async move |this, cx| {
            while let Ok((step, done, total)) = rx.recv().await {
                let alive = this.update(cx, |this, cx| {
                    if let Some(j) = this.mods.jobs.get_mut(&job_id) {
                        *j = Job { step, done, total };
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        let game_for_dl = self.active_game();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    if let Some(fp) = first_party {
                        let _ = tx.send_blocking(("Downloading…", 0, fp.size));
                        let file = mors_launcher::first_party::download(&home_for_dl, &fp, &mut |d, t| {
                            let _ = tx.try_send(("Downloading…", d, t));
                        })?;
                        let _ = tx.send_blocking(("Installing…", 0, 0));
                        let r = mods::add_native(&cli, &file).map(drop);
                        let _ = std::fs::remove_file(&file);
                        return r;
                    }
                    match entry {
                        Some(e) => {
                            let _ = tx.send_blocking(("Downloading…", 0, 0));
                            let file = registry::download(&e, &game_for_dl, &dir, &mut |d, t| {
                                let _ = tx.try_send(("Downloading…", d, t));
                            })?;
                            let _ = tx.send_blocking(("Installing…", 0, 0));
                            let version = e.latest_for(&game_for_dl).map(|v| v.version.clone()).unwrap_or_default();
                            let title = if e.name.is_empty() { e.id.clone() } else { e.name.clone() };
                            let r = match (e.kind.as_str(), &world) {
                                (_, Some(w)) => cli.run_quiet(&["worlds", "datapack-add", w, &file.to_string_lossy(), "--instance", INSTANCE]).map(drop),
                                ("mod", _) => mods::add_hmod(&cli, &file, &e.id, &title, &version, e.icon_url()),
                                // A native mod waits in its folder for Build.
                                ("native-mod", _) => registry::verify_native(&e, &game_for_dl).and_then(|()| mods::add_native(&cli, &file).map(drop)),
                                _ => mods::add_pack(&cli, &file),
                            };
                            let _ = std::fs::remove_file(&file);
                            r
                        }
                        None => {
                            let _ = tx.send_blocking(("Downloading and checking…", 0, 0));
                            let before = mods::pack_files(&cli).unwrap_or_default();
                            content::install(&cli, &slug, false, world.as_deref())?;
                            if matches!(kind, Some(CKind::Resource | CKind::Shader)) {
                                let _ = tx.send_blocking(("Turning it on…", 0, 0));
                                mods::turn_on_new_packs(&cli, &before)?;
                            }
                            Ok(())
                        }
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.mods.jobs.remove(&id);
                match r {
                    Ok(()) => {
                        this.mods.done.insert(id.clone());
                        this.toast(if native_added {
                            trf("{name} is in the native mods folder. Press Build on the Mods page to add it to the game.", &[("name", &name)])
                        } else {
                            trf("{name} is installed and on. It works from the game's next start.", &[("name", &name)])
                        });
                    }
                    Err(e) => {
                        this.toast(trf("{name} didn't install: {error}", &[("name", &name), ("error", &tr(&e))]));
                        this.mods.failed.insert(id.clone(), e);
                    }
                }
                this.mods_reload(cx);
                this.worlds_reload(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// A row's install place: installed, its progress, why it can't, or the button.
    fn install_control(
        &mut self,
        h: &Hit,
        horizon: bool,
        installed: bool,
        no_world: bool,
        big: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let id = h.id.clone();
        if installed || self.mods.done.contains(&id) {
            return div()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .py(px(8.))
                .child(icon("check", 14., GOOD))
                .child(text(12.5, GOOD).child(t("Installed|item")))
                .into_any_element();
        }
        if let Some(j) = self.mods.jobs.get(&id) {
            let share = (j.total > 0).then(|| j.done as f32 / j.total as f32);
            let words = match share {
                Some(s) => format!("{} {}%", tr(j.step).trim_end_matches('…'), (s * 100.).round() as u32),
                None => tr(j.step).into_owned(),
            };
            return div()
                .w(px(if big { 220. } else { 168. }))
                .flex()
                .flex_col()
                .gap(px(7.))
                .py(px(6.))
                .child(text(12., DIM).child(words))
                .child(match share {
                    Some(s) => progress(s, if big { 220. } else { 168. }).into_any_element(),
                    None => super::play::morse_dots().into_any_element(),
                })
                .into_any_element();
        }
        if let Some(why) = self.cannot_install(h, horizon, no_world) {
            let b = icon_text_button(format!("inst-{id}"), "download", t("Install")).opacity(0.35).cursor_default();
            return tip(b, why).into_any_element();
        }
        let failed = self.mods.failed.get(&id).cloned();
        let hit = h.clone();
        let mut b = if big {
            primary(format!("d-install-{id}"), if failed.is_some() { t("Try again") } else { t("Install") })
                .h(px(38.))
                .min_w(px(0.))
                .text_size(px(13.5))
        } else {
            icon_text_button(
                format!("inst-{id}"),
                if failed.is_some() { "refresh-cw" } else { "download" },
                if failed.is_some() { t("Try again") } else { t("Install") },
            )
        };
        if failed.is_some() && !big {
            b = b.text_color(rgb(BAD));
        }
        let b = b.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            this.install_hit(&hit, cx);
            cx.notify();
        }));
        match failed {
            Some(e) => tip(b, trf("It didn't install: {error}", &[("error", &tr(&e))])).into_any_element(),
            None => b.into_any_element(),
        }
    }

    /// The world a data pack goes into: the one picked, else the first.
    fn target_world(&self) -> Option<String> {
        self.mods
            .target_world
            .clone()
            .filter(|w| self.mods.worlds.iter().any(|x| &x.folder == w))
            .or_else(|| self.mods.worlds.first().map(|w| w.folder.clone()))
    }

    pub fn worlds_reload(&mut self, cx: &mut Context<Self>) {
        let Some(cli) = self.mods_cli() else { return };
        self.mods.worlds_loaded = true;
        let open = self.mods.world_open.clone();
        cx.spawn(async move |this, cx| {
            let (list, packs) = cx
                .background_executor()
                .spawn(async move {
                    let list = content::worlds(&cli);
                    let packs = open.map(|w| content::datapacks(&cli, &w).unwrap_or_default()).unwrap_or_default();
                    (list, packs)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match list {
                    Ok(l) => this.mods.worlds = l,
                    Err(e) => this.toast(e),
                }
                this.mods.datapacks = packs;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn servers_reload(&mut self, cx: &mut Context<Self>) {
        let Some(cli) = self.mods_cli() else { return };
        self.mods.servers_loaded = true;
        cx.spawn(async move |this, cx| {
            let list = cx.background_executor().spawn(async move { content::servers(&cli) }).await;
            let _ = this.update(cx, |this, cx| {
                match list {
                    Ok(l) => {
                        for s in &l {
                            this.ping_server(s.address.clone(), cx);
                        }
                        this.mods.servers = l;
                    }
                    Err(e) => this.toast(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ping_server(&mut self, address: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let a = address.clone();
            let status =
                cx.background_executor().spawn(async move { stats::server_status(&a, Duration::from_secs(4)) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(png) = status.as_ref().and_then(|s| s.icon.clone()) {
                    this.mods
                        .pictures
                        .insert(format!("server:{address}"), Arc::new(Image::from_bytes(ImageFormat::Png, png)));
                }
                this.mods.statuses.insert(address, status);
                cx.notify();
            });
        })
        .detach();
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.mods.tab = tab;
        self.mods.menu = None;
        self.mods.drop = None;
        self.mods.category = None;
        self.mods.page = 0;
        self.mods.results.clear();
        self.mods.error = None;
        if tab == Tab::Datapacks && !self.mods.worlds_loaded {
            self.worlds_reload(cx);
        }
        if self.page == super::Page::Discover {
            self.mods_search(cx);
        }
        cx.notify();
    }

    /// Opens the catalogue on `tab` (from a library list's "Find more").
    fn discover(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.set_page(super::Page::Discover);
        self.set_tab(tab, cx);
    }

    /// What the folders the Library lists hold, as one number: names, sizes and times.
    fn folders_look(cli: &Cli, instance: Option<&std::path::Path>) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut folders = vec![cli.native_home()];
        if let Some(i) = instance {
            folders.extend(["horizon-mods", "resourcepacks", "shaderpacks", "saves"].map(|f| i.join(f)));
            i.join("horizon-mods.txt").hash(&mut h);
            std::fs::metadata(i.join("horizon-mods.txt")).ok().and_then(|m| m.modified().ok()).hash(&mut h);
        }
        for f in folders {
            f.hash(&mut h);
            let mut names: Vec<_> = std::fs::read_dir(&f)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| (e.file_name(), e.metadata().ok().map(|m| (m.len(), m.modified().ok()))))
                .collect();
            names.sort_by(|a, b| a.0.cmp(&b.0));
            names.hash(&mut h);
        }
        h.finish()
    }

    /// While the window lives: looks at the Library's folders twice a second and lists them
    /// again when something came or went (a file dropped in by hand, a pack from another tool).
    pub(super) fn watch_folders(&mut self, cx: &mut Context<Self>) {
        if self.mods.watching {
            return;
        }
        self.mods.watching = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(1500)).await;
                let Ok(Some((cli, instance, seen))) = this.update(cx, |this, _| {
                    let page = matches!(this.page, super::Page::Library | super::Page::Discover | super::Page::Play);
                    (this.mods.loaded && page && !this.nb.running)
                        .then(|| {
                            this.mods_cli().map(|c| (c, this.instance.as_ref().map(|i| i.home.clone()), this.mods.seen))
                        })
                        .flatten()
                }) else {
                    if this.update(cx, |_, _| ()).is_err() {
                        break;
                    }
                    continue;
                };
                let now =
                    cx.background_executor().spawn(async move { Self::folders_look(&cli, instance.as_deref()) }).await;
                let changed = this
                    .update(cx, |this, cx| {
                        if seen != 0 && now != seen && this.mods.seen == seen {
                            this.mods.seen = now;
                            this.mods_reload(cx);
                            this.worlds_reload(cx);
                            cx.notify();
                        } else if this.mods.seen == 0 || this.mods.seen == seen {
                            this.mods.seen = now;
                        }
                    })
                    .is_ok();
                if !changed {
                    break;
                }
            }
        })
        .detach();
    }

    /// Files dropped on the Library: mods into the mods folders, packs into the game's packs.
    fn drop_files(&mut self, paths: Vec<std::path::PathBuf>, tab: Tab, cx: &mut Context<Self>) {
        let Some(cli) = self.mods_cli() else { return };
        cx.spawn(async move |this, cx| {
            let said = cx
                .background_executor()
                .spawn(async move {
                    let mut said: Vec<String> = Vec::new();
                    let mut native = false;
                    let mut replaced: Vec<String> = Vec::new();
                    for file in paths {
                        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                        let done = match tab {
                            Tab::Mods if ext == "hmod" => match mors_launcher::native::read(&file) {
                                Ok(p) if p.native => {
                                    native = true;
                                    mods::add_native(&cli, &file).map(|gone| {
                                        if !gone.is_empty() {
                                            replaced.push(format!("{} replaces {}.", name, gone.join(", ")));
                                        }
                                    })
                                }
                                Ok(p) => mods::add_hmod(
                                    &cli,
                                    &file,
                                    &p.id,
                                    &if p.name.is_empty() { p.id.clone() } else { p.name.clone() },
                                    &p.version,
                                    None,
                                ),
                                Err(e) => Err(e),
                            },
                            Tab::Mods => {
                                Err(format!("{name} is not a Horizon mod (.hmod). Java mods do not run in Horizon."))
                            }
                            Tab::Resource | Tab::Shaders if matches!(ext.as_str(), "zip" | "hshader") => {
                                mods::add_pack(&cli, &file)
                            }
                            _ => Err(format!("{name} is not a pack (.zip).")),
                        };
                        if let Err(e) = done {
                            said.push(format!("{name}: {e}"));
                        }
                    }
                    if said.is_empty() && native {
                        said.append(&mut replaced);
                        said.push("Added. A native mod waits for Build: press it to make it part of the game.".into());
                    }
                    said
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if !said.is_empty() {
                    this.toast(said.join(" "));
                }
                this.mods_reload(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The Library (what is in the game) or Discover (the catalogue), by the page.
    pub fn mods_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let discover = self.page == super::Page::Discover;
        self.mods.find = discover;
        self.watch_folders(cx);
        let tabs_here: &[Tab] = if discover {
            &[Tab::Mods, Tab::Resource, Tab::Shaders, Tab::Datapacks]
        } else {
            &[Tab::Mods, Tab::Resource, Tab::Shaders, Tab::Worlds, Tab::Servers]
        };
        if !tabs_here.contains(&self.mods.tab) {
            self.mods.tab = Tab::Mods;
        }
        if !self.mods.loaded {
            self.mods_reload(cx);
        }
        if discover && self.mods.results.is_empty() && !self.mods.searching && self.mods.error.is_none() {
            self.mods_search(cx);
        }
        let tabs = tabs_here
            .iter()
            .map(|&tb| {
                icon_tab(format!("ct-{tb:?}"), tb.icon(), t(tb.label()), self.mods.tab == tb)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_tab(tb, cx)))
            })
            .collect::<Vec<_>>();
        let body = match self.mods.tab {
            Tab::Worlds => self.worlds_view(cx).into_any_element(),
            Tab::Servers => self.servers_view(window, cx).into_any_element(),
            _ if discover => self.find_view(window, cx).into_any_element(),
            _ => self.installed_view(cx).into_any_element(),
        };
        let drop_tab = self.mods.tab;
        let droppable = !discover && matches!(drop_tab, Tab::Mods | Tab::Resource | Tab::Shaders);
        let drop_words = match drop_tab {
            Tab::Mods => t("Drop a mod here to add it"),
            Tab::Resource => t("Drop a resource pack here to add it"),
            _ => t("Drop a shader pack here to add it"),
        };
        div()
            .group("lib-drop")
            .relative()
            .size_full()
            .px(px(36.))
            .pt(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .when(droppable, |d| {
                d.on_drop(cx.listener(move |this, paths: &gpui::ExternalPaths, _, cx| {
                    this.drop_files(paths.paths().to_vec(), drop_tab, cx)
                }))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .m(px(12.))
                        .rounded(px(16.))
                        .border_2()
                        .border_color(rgb(ACCENT))
                        .bg(gpui::rgba(0x0b0b0ce6))
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(0.)
                        .group_drag_over::<gpui::ExternalPaths>("lib-drop", |s| s.opacity(1.))
                        .child(text(16., INK).font_weight(FontWeight::MEDIUM).child(drop_words)),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(text(22., INK).font_weight(FontWeight::SEMIBOLD).child(if discover {
                        t("Discover")
                    } else {
                        t("Library")
                    }))
                    .child(text(12.5, DIM).child(if discover {
                        t("Mods, packs and data packs for Horizon, from Horizon's registry and Modrinth")
                    } else {
                        t("What Mors' game has: mods, packs, worlds and servers")
                    })),
            )
            .child(div().flex().flex_wrap().gap(px(2.)).children(tabs))
            .child(div().id("content-body").flex_1().min_h(px(0.)).overflow_y_scroll().pb(px(24.)).child(body))
    }

    fn installed_rows(&self) -> Vec<Item> {
        self.mods
            .installed
            .iter()
            .filter(|i| match self.mods.tab {
                Tab::Mods => matches!(i.what, What::Core | What::Mod | What::Hmod | What::Built | What::Native),
                Tab::Resource => i.what == What::Pack { shader: false },
                Tab::Shaders => i.what == What::Pack { shader: true },
                _ => false,
            })
            .cloned()
            .collect()
    }

    fn installed_view(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.installed_rows();
        let tab = self.mods.tab;
        // Each tab's button opens its own folder; the Mods tab's takes any `.hmod` (a native one waits
        // for Build, another goes to `horizon-mods/` by itself).
        let folder = match tab {
            Tab::Mods => self.mods_cli().map(|c| c.native_home()),
            Tab::Resource => self.instance.as_ref().map(|i| i.home.join("resourcepacks")),
            Tab::Shaders => self.instance.as_ref().map(|i| i.home.join("shaderpacks")),
            _ => self.instance.as_ref().map(|i| i.home.join("horizon-mods")),
        };
        let building = self.nb.running;
        // Build is offered when there is something to make part of the game, or to take out of it.
        let has_native = self.mods.installed.iter().any(|i| matches!(i.what, What::Native | What::Built));
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .pb(px(6.))
            .child(div().flex_1())
            .when(tab == Tab::Mods && (building || has_native), |d| {
                let label: SharedString = if building { t("Building…") } else { t("Build") };
                d.child(icon_text_button("lib-build", "box", label).when(building, |b| b.opacity(0.5)).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.ask_build(false);
                        cx.notify();
                    }),
                ))
            })
            .child(icon_text_button("lib-folder", "folder-open", t("Open folder")).on_click(
                move |_: &ClickEvent, _, cx| {
                    if let Some(f) = &folder {
                        let _ = std::fs::create_dir_all(f);
                        cx.open_with_system(f);
                    }
                },
            ))
            .child(
                icon_text_button("lib-find", "search", t("Find more"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.discover(tab, cx))),
            );
        let mut list = div().flex().flex_col().gap(px(2.));
        if tab == Tab::Mods {
            if let Some(banner) = self.build_banner(cx) {
                list = list.child(banner);
            }
            list = list.child(self.mors_row(cx));
        }
        let empty = rows.is_empty();
        for item in rows {
            list = list.child(self.item_row(item, cx));
        }
        let mut col = div().flex().flex_col().child(head).child(list);
        if empty && tab != Tab::Mods {
            let (ic, words) = match tab {
                Tab::Resource => ("palette", "No resource packs yet"),
                _ => ("sun", "No shaders yet"),
            };
            col = col.child(empty_state(ic, t(words), t("Find one in Discover, or put a file in the folder.")));
        }
        col
    }

    fn mors_row(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self.settings.mors_on;
        let open = self.mods.mors_menu;
        let state = self.home.load();
        let build = state.client.as_ref().map(|c| c.build.clone()).unwrap_or_default();
        let base = state.client.as_ref().map(|c| c.horizon.chars().take(7).collect::<String>()).unwrap_or_default();
        let version_dir = self.home.versions().join(&build);
        let more = div()
            .id("mors-more")
            .size(px(30.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(open, |d| d.bg(rgb(S2())))
            .hover(|s| s.bg(rgb(S2())))
            .child(icon("more", 16., DIM))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.mods.mors_menu = !this.mods.mors_menu;
                cx.notify();
            }));
        let menu_ = open.then(|| {
            let dir = version_dir.clone();
            gpui::deferred(
                div().absolute().top(px(34.)).right_0().child(
                    menu(300.)
                        .occlude()
                        .child(
                            div()
                                .px(px(10.))
                                .py(px(8.))
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(text(14., INK).font_weight(FontWeight::MEDIUM).child(if on { t("Built for this game") } else { t("Switched off") }))
                                .child(text(12., DIM).child(if on {
                                    trf("Mors comes built for Horizon {base}: nothing builds on this computer, so there is no build log. A new Mors comes built the same way.", &[("base", &base)])
                                } else {
                                    tr("The game starts as plain Horizon, without Mors. Switch it back on to play with it.").into_owned()
                                })),
                        )
                        .child(
                            menu_item("mors-toggle")
                                .child(icon(if on { "x" } else { "check" }, 15., DIM))
                                .child(two_lines(if on { t("Switch Mors off") } else { t("Switch Mors on") }, Some(t("Takes effect at the next start"))))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.settings.mors_on = !this.settings.mors_on;
                                    this.save_settings();
                                    this.mods.mors_menu = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            menu_item("mors-folder")
                                .child(icon("folder-open", 15., DIM))
                                .child(two_lines(t("Open the build's folder"), Some(build.clone().into())))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.mods.mors_menu = false;
                                    cx.open_with_system(&dir);
                                })),
                        )
                        .child(
                            menu_item("mors-notes")
                                .child(icon("history", 15., DIM))
                                .child(two_lines(t("What's new"), Some(t("Every Mors version and its notes"))))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.mods.mors_menu = false;
                                    this.set_page(super::Page::Versions);
                                    cx.notify();
                                })),
                        ),
                ),
            )
            .with_priority(1)
        });
        let mors = Item {
            what: What::Mod,
            id: "mors".into(),
            title: "Mors".into(),
            version: self.installed.clone().unwrap_or_default(),
            note: String::new(),
            on,
            path: Some(version_dir),
            project: None,
            icon: None,
            built: false,
        };
        row_box("mors-row", false)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let hit = Hit {
                    title: "Mors".into(),
                    summary: tr("The client itself: 235 modules, the click GUI, the HUD, profiles.").into_owned(),
                    author: "fosoaq".into(),
                    ..Default::default()
                };
                this.open_detail(hit, Some(mors.clone()), true, cx);
            }))
            .child(mors_tile(40.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child("Mors"))
                            .children(self.installed.clone().map(|v| text(12., DIM).child(v))),
                    )
                    .child(text(12., DIM).child(if on {
                        t("The client itself")
                    } else {
                        t("Off: the game starts as plain Horizon")
                    })),
            )
            .child(status(if on { (t("On"), GOOD) } else { (t("Off"), FAINT) }))
            .child(div().on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(
                switch("mors-switch", on).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.settings.mors_on = !this.settings.mors_on;
                    this.save_settings();
                    cx.notify();
                })),
            ))
            .child(
                div()
                    .relative()
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(more)
                    .children(menu_),
            )
    }

    fn item_row(&mut self, item: Item, cx: &mut Context<Self>) -> impl IntoElement {
        // Two files of one mod (two versions of a native mod) share the id: the file tells their
        // rows, switches and menus apart, or both menus open at once and neither takes a click.
        let file = item
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let key = format!("{:?}:{}:{file}", item.what, item.id);
        let open = self.mods.menu.as_deref() == Some(key.as_str());
        let (sw_item, menu_item_, click_item) = (item.clone(), item.clone(), item.clone());
        let key2 = key.clone();
        let mut more = div()
            .id(gpui::ElementId::Name(format!("more-{key}").into()))
            .size(px(30.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(open, |d| d.bg(rgb(S2())))
            .hover(|s| s.bg(rgb(S2())))
            .child(icon("more", 16., DIM))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.mods.menu =
                    if this.mods.menu.as_deref() == Some(key2.as_str()) { None } else { Some(key2.clone()) };
                cx.notify();
            }))
            .into_any_element();
        if open {
            more = div()
                .relative()
                .child(more)
                .child(
                    gpui::deferred(div().absolute().top(px(34.)).right_0().child(self.item_menu(menu_item_, cx)))
                        .with_priority(1),
                )
                .into_any_element();
        }
        let fallback = match item.what {
            What::Core | What::Mod | What::Hmod | What::Built | What::Native => "box",
            What::Pack { shader: false } => "palette",
            What::Pack { shader: true } => "sun",
        };
        // The registry's picture for a pack it gave (the pack list has none), else Modrinth's.
        let from_registry = matches!(item.what, What::Pack { .. })
            .then(|| {
                self.mods.registry.as_ref()?.iter().find(|e| e.versions.iter().any(|v| v.file == item.id)).cloned()
            })
            .flatten();
        let registry_icon = from_registry.as_ref().and_then(|e| e.icon_url());
        let icon_url = item
            .icon
            .clone()
            .or(registry_icon)
            .or_else(|| item.project.as_ref().and_then(|p| self.mods.project_icons.get(p).cloned()));
        let tile = self.tile(icon_url.as_deref(), 40., fallback, cx);
        let is_first_party = self.first_party_entry(&item.id).is_some();
        // Where it came from, for a mod that says nothing of itself. Never what its tag says.
        let source = match (&item.what, &item.project) {
            (What::Mod, Some(_)) => tr("From Modrinth").into_owned(),
            (What::Mod | What::Hmod, _) => tr("From Horizon's registry").into_owned(),
            (What::Core, _) => tr("Comes with Mors").into_owned(),
            (What::Built, _) => tr("Its file is gone: the next Build takes it out").into_owned(),
            (What::Native, _) if is_first_party => tr("From Mors").into_owned(),
            (What::Native, _) => tr("Added by you").into_owned(),
            (What::Pack { .. }, _) => item
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        };
        let note = if let Some(why) = self.nb.failed(&item.id) {
            why.chars().take(120).collect::<String>()
        } else if item.what == What::Core && !item.on {
            tr("Off: takes effect live or at the next start").into_owned()
        } else if item.what == What::Core && !item.note.is_empty() {
            tr(&item.note).into_owned()
        } else if item.note.is_empty() || item.note.starts_with('"') || item.what == What::Mod {
            source
        } else {
            item.note.clone()
        };
        let built = matches!(item.what, What::Built | What::Native);
        let failed = self.nb.failed(&item.id).map(str::to_owned);
        let waiting = built && item.on && !item.built;
        row_box(gpui::ElementId::Name(format!("row-{key}").into()), open)
            .when(item.what != What::Built, |d| d.cursor_pointer())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                // A mod only the build holds (its file is gone) has no page; a native mod's file has.
                if click_item.what == What::Built {
                    return;
                }
                if click_item.what == What::Core {
                    let it = click_item.clone();
                    let hit = Hit {
                        id: it.id.clone(),
                        slug: it.id.clone(),
                        title: it.title.clone(),
                        summary: tr(&it.note).into_owned(),
                        author: "fosoaq".into(),
                        icon: it.icon.clone(),
                        page: "https://github.com/fosoaq/baritone-mors".into(),
                        ..Default::default()
                    };
                    this.open_detail(hit, Some(it), true, cx);
                    if let Some(d) = this.mods.detail.as_mut() {
                        d.project = Some(content::Project {
                            id: "baritone".into(),
                            slug: "baritone".into(),
                            title: "Baritone".into(),
                            summary: tr("Baritone for Horizon: a pathfinder that walks, mines, follows, explores, builds, farms and flies an elytra.").into_owned(),
                            body: tr("Baritone comes built directly into Mors on every platform. Switching it on or off takes effect without rebuilding the game.\n\n## Commands\n- /b goto <x> <y> <z> or <block>: walk and dig to coordinates or a block\n- /b mine <block...>: locate and mine blocks\n- /b follow players | entities: follow targets\n- /b explore [x z]: explore unvisited chunks\n- /b elytra: automated Nether and Overworld elytra flight\n- /b help and /b stop\n\n## Credits\nA Rust port of Baritone (cabaletta/baritone, LGPL-3.0), forked from awake-devel/baritone-rs.").into_owned(),
                            license: "LGPL-3.0-or-later".into(),
                            links: vec![("Issues", "https://github.com/fosoaq/baritone-mors/issues".into())],
                            page: "https://github.com/fosoaq/baritone-mors".into(),
                            ..Default::default()
                        });
                    }
                    return;
                }
                let it = click_item.clone();
                if let Some(fp) = this.first_party_entry(&it.id) {
                    let hit = this.first_party_hit(&fp);
                    this.open_detail(hit, Some(it), true, cx);
                    return;
                }
                let hit = Hit {
                    id: it.project.clone().unwrap_or_default(),
                    slug: it.id.clone(),
                    title: it.title.clone(),
                    summary: it.note.clone(),
                    icon: it.icon.clone().or_else(|| it.project.as_ref().and_then(|p| this.mods.project_icons.get(p).cloned())),
                    ..Default::default()
                };
                let local = it.project.is_none();
                // A native mod's page is made from its own file: author, licence, links, credits.
                let own = (it.what == What::Native).then(|| it.path.as_ref().and_then(|p| mors_launcher::native::read(p).ok())).flatten();
                let mut hit = hit;
                if let Some(p) = &own {
                    hit.author = p.authors.join(", ");
                }
                this.open_detail(hit, Some(it), local, cx);
                if let (Some(p), Some(d)) = (own, this.mods.detail.as_mut()) {
                    let https = |u: &str| u.starts_with("https://");
                    let mut links = Vec::new();
                    if https(&p.issues) {
                        links.push(("Issues", p.issues.clone()));
                    }
                    // A long description (some run to a paragraph) keeps its first sentence on top and the whole below.
                    let first = p.description.split_inclusive(['.', ';']).next().unwrap_or("").trim().to_owned();
                    let (summary, long) = if p.description.chars().count() > 140 && !first.is_empty() && first.chars().count() <= 140 {
                        (first, p.description.clone())
                    } else if p.description.chars().count() > 140 {
                        (p.description.chars().take(137).collect::<String>().trim_end().to_owned() + "…", p.description.clone())
                    } else {
                        (p.description.clone(), String::new())
                    };
                    let mut body = long;
                    if !p.credits.is_empty() {
                        body.push_str(&format!("\n\n## Credits\n{}", p.credits));
                    }
                    d.project = Some(content::Project {
                        id: p.id.clone(),
                        slug: p.id.clone(),
                        title: p.name.clone(),
                        summary,
                        body: body.trim().to_owned(),
                        license: p.license.clone(),
                        links,
                        page: if https(&p.homepage) { p.homepage.clone() } else { String::new() },
                        ..Default::default()
                    });
                }
            }))
            .child(tile)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child(item.title.clone()))
                            .when(!item.version.is_empty(), |d| d.child(text(12., DIM).child(item.version.clone())))
                            .children(Tag::of(&item).map(|tag| tag_pill(&key, tag))),
                    )
                    .child(text(12., DIM).whitespace_nowrap().overflow_hidden().text_ellipsis().child(note)),
            )
            .child(status(if failed.is_some() { (t("Failed to build"), BAD) } else if waiting && self.nb.running && is_first_party { (t("Getting ready"), FAINT) } else if waiting { (t("Needs a build"), FAINT) } else if item.on { (t("On"), GOOD) } else { (t("Off"), FAINT) }))
            .child(div().on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(switch(format!("sw-{key}"), item.on).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    let (it, on) = (sw_item.clone(), !sw_item.on);
                    this.mods_do(cx, move |cli| mods::switch(cli, &it, on));
                }),
            )))
            // A mod only the build holds (its file is gone) has no menu: the next Build takes it out.
            .child(if item.what == What::Built { div().w(px(30.)).into_any_element() } else { div().on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(more).into_any_element() })
    }

    fn item_menu(&mut self, item: Item, cx: &mut Context<Self>) -> gpui::AnyElement {
        if item.what == What::Core {
            let on = item.on;
            let title = item.title.clone();
            let sw = item.clone();
            let dir = item.path.clone();
            let build_name =
                dir.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            return menu(300.)
                .occlude()
                .child(
                    div()
                        .px(px(10.))
                        .py(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(text(14., INK).font_weight(FontWeight::MEDIUM).child(if on {
                            t("Built for this game")
                        } else {
                            t("Switched off")
                        }))
                        .child(text(12., DIM).child(t(
                            "Comes compiled into Mors on every platform, so switching it on or off needs no rebuild.",
                        ))),
                )
                .child(
                    menu_item("core-toggle")
                        .child(icon(if on { "x" } else { "check" }, 15., DIM))
                        .child(two_lines(
                            if on {
                                trf("Switch {name} off", &[("name", &title)])
                            } else {
                                trf("Switch {name} on", &[("name", &title)])
                            },
                            Some(t("Takes effect live or at the next start")),
                        ))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.mods.menu = None;
                            let it = sw.clone();
                            this.mods_do(cx, move |cli| mods::switch(cli, &it, !on));
                        })),
                )
                .when_some(dir, |d, dir| {
                    d.child(
                        menu_item("core-folder")
                            .child(icon("folder-open", 15., DIM))
                            .child(two_lines(t("Open the build's folder"), Some(build_name.into())))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.mods.menu = None;
                                cx.open_with_system(&dir);
                            })),
                    )
                })
                .child(
                    menu_item("core-source")
                        .child(icon("external-link", 15., DIM))
                        .child(two_lines(t("Source code"), None))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.mods.menu = None;
                            cx.open_url("https://github.com/fosoaq/baritone-mors");
                        })),
                )
                .into_any_element();
        }
        let folder = item.path.as_ref().and_then(|p| p.parent().map(|p| p.to_path_buf())).or_else(|| {
            self.instance
                .as_ref()
                .map(|i| i.home.join(if item.what == What::Mod { "horizon-mods" } else { "resourcepacks" }))
        });
        let file = item.path.clone();
        let doomed = item.clone();
        let page = item.project.clone();
        menu(270.)
            .occlude()
            .when_some(folder, |d, f| {
                d.child(
                    menu_item("mi-folder")
                        .child(icon("folder-open", 15., DIM))
                        .child(two_lines(t("Open folder"), Some(t("Where the file is"))))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.mods.menu = None;
                            cx.open_with_system(&f);
                        })),
                )
            })
            .when_some(file, |d, f| {
                let name: SharedString =
                    f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().into();
                d.child(
                    menu_item("mi-file")
                        .child(icon("file", 15., DIM))
                        .child(two_lines(t("Show file"), Some(name)))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.mods.menu = None;
                            cx.reveal_path(&f);
                        })),
                )
            })
            .when_some(page, |d, p| {
                d.child(
                    menu_item("mi-page")
                        .child(icon("external-link", 15., DIM))
                        .child(two_lines(t("Open on Modrinth"), None))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.mods.menu = None;
                            cx.open_url(&format!("https://modrinth.com/project/{p}"));
                        })),
                )
            })
            .child(
                menu_item("mi-remove")
                    .text_color(rgb(BAD))
                    .child(icon("trash-2", 15., BAD))
                    .child(two_lines(t("Remove"), Some(t("Takes it out of the game"))))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.mods.menu = None;
                        this.ask_remove(doomed.clone());
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    // ---------- the catalogue ----------

    fn find_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.mods.tab.kind().unwrap_or(CKind::Mod);
        let horizon = self.mods.horizon;
        let source = Some(
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .p(px(3.))
                .rounded(px(11.))
                .bg(rgb(S1()))
                .child(tab("m-src-h", "Horizon", horizon).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.mods.horizon = true;
                    this.mods.page = 0;
                    this.mods_search(cx);
                })))
                .child(tab("m-src-m", "Modrinth", !horizon).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.mods.horizon = false;
                    this.mods.page = 0;
                    this.mods_search(cx);
                }))),
        );
        let search = div().w(px(250.)).child(
            self.mods_query
                .view("mods-query", window, Some("search"))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    window.focus(&this.mods_query.focus, cx);
                    cx.notify();
                }))
                .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                    match this.mods_query.key(ev, cx) {
                        Key::Enter => {
                            this.mods.page = 0;
                            this.mods_search(cx);
                            cx.stop_propagation();
                        }
                        Key::Changed => cx.stop_propagation(),
                        Key::Ignored => {}
                    }
                    cx.notify();
                })),
        );
        let sort = self.mods.sort;
        let sort_menu = (self.mods.drop == Some("sort")).then(|| {
            let items = Sort::ALL
                .iter()
                .map(|&s| {
                    menu_item(format!("sort-{s:?}"))
                        .child(t(s.label()))
                        .child(div().flex_1())
                        .when(s == sort, |d| d.child(icon("check", 14., ACCENT)))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.mods.sort = s;
                            this.mods.drop = None;
                            this.mods.page = 0;
                            this.mods_search(cx);
                        }))
                })
                .collect::<Vec<_>>();
            gpui::deferred(div().absolute().top(px(38.)).left_0().child(menu(210.).occlude().children(items)))
                .with_priority(1)
        });
        let cats = self.mods.categories.get(kind_key(kind)).cloned().unwrap_or_default();
        let category = self.mods.category.clone();
        let cat_menu = (self.mods.drop == Some("cat")).then(|| {
            let mut items = vec![
                menu_item("cat-all")
                    .child(t("All categories"))
                    .child(div().flex_1())
                    .when(category.is_none(), |d| d.child(icon("check", 14., ACCENT)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.mods.category = None;
                        this.mods.drop = None;
                        this.mods.page = 0;
                        this.mods_search(cx);
                    })),
            ];
            for c in cats.iter() {
                let c2 = c.clone();
                let on = category.as_deref() == Some(c.as_str());
                items.push(
                    menu_item(format!("cat-{c}"))
                        .child(category_words(c))
                        .child(div().flex_1())
                        .when(on, |d| d.child(icon("check", 14., ACCENT)))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.mods.category = Some(c2.clone());
                            this.mods.drop = None;
                            this.mods.page = 0;
                            this.mods_search(cx);
                        })),
                );
            }
            gpui::deferred(
                div().absolute().top(px(38.)).left_0().child(
                    menu(220.).occlude().child(
                        div()
                            .id("cat-scroll")
                            .max_h(px(340.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .children(items),
                    ),
                ),
            )
            .with_priority(1)
        });
        let drop_toggle = |name: &'static str| {
            cx.listener(move |this: &mut Launcher, _: &ClickEvent, _, cx: &mut Context<Launcher>| {
                this.mods.drop = if this.mods.drop == Some(name) { None } else { Some(name) };
                cx.notify();
            })
        };
        let no_world = kind == CKind::Datapack && self.mods.worlds.is_empty();
        let world_pick = (kind == CKind::Datapack && !no_world).then(|| {
            let target = self.target_world();
            let label = target
                .as_ref()
                .and_then(|f| self.mods.worlds.iter().find(|w| &w.folder == f).map(|w| w.name.clone()))
                .unwrap_or_default();
            let worlds = self.mods.worlds.clone();
            let menu_ = (self.mods.drop == Some("world")).then(|| {
                let items = worlds
                    .iter()
                    .map(|w| {
                        let f = w.folder.clone();
                        let on = target.as_deref() == Some(w.folder.as_str());
                        menu_item(format!("w-{}", w.folder))
                            .child(icon("earth", 15., DIM))
                            .child(w.name.clone())
                            .child(div().flex_1())
                            .when(on, |d| d.child(icon("check", 14., ACCENT)))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.mods.target_world = Some(f.clone());
                                this.mods.drop = None;
                                cx.notify();
                            }))
                    })
                    .collect::<Vec<_>>();
                gpui::deferred(div().absolute().top(px(38.)).left_0().child(menu(240.).children(items)))
                    .with_priority(1)
            });
            div().flex().items_center().gap(px(8.)).child(text(12.5, DIM).child(t("Into the world"))).child(
                div()
                    .relative()
                    .child(
                        dropdown("world-pick", label, self.mods.drop == Some("world")).on_click(drop_toggle("world")),
                    )
                    .children(menu_),
            )
        });
        let toolbar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .children(source)
            .child(search)
            .when(!horizon, |d| {
                d.child(
                    div()
                        .relative()
                        .child(
                            dropdown("sort-pick", t(sort.label()), self.mods.drop == Some("sort"))
                                .on_click(drop_toggle("sort")),
                        )
                        .children(sort_menu),
                )
                .child(
                    div()
                        .relative()
                        .child(
                            dropdown(
                                "cat-pick",
                                category.as_deref().map(category_words).unwrap_or_else(|| t("All categories")),
                                self.mods.drop == Some("cat"),
                            )
                            .on_click(drop_toggle("cat")),
                        )
                        .children(cat_menu),
                )
                .when(kind != CKind::Shader, |d| {
                    d.child(tip(
                        div()
                            .id("everything")
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .px(px(6.))
                            .cursor_pointer()
                            .child(switch("everything-sw", self.mods.everything))
                            .child(text(12.5, DIM).child(t("Other versions too")))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.mods.everything = !this.mods.everything;
                                this.mods.page = 0;
                                this.mods_search(cx);
                            })),
                        t("Also what was made for other Minecraft versions: it may not run in Horizon."),
                    ))
                })
            })
            .children(world_pick)
            .when(horizon || !self.mods.everything, |d| {
                d.child(
                    div()
                        .h(px(30.))
                        .px(px(10.))
                        .rounded(px(8.))
                        .bg(rgb(S1()))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon("gamepad-2", 12., FAINT))
                        .child(text(12., DIM).child(format!("Minecraft {}", self.active_game()))),
                )
            });
        let notice = no_world.then(|| {
            div()
                .p(px(14.))
                .rounded(px(12.))
                .bg(rgb(S1()))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(icon("earth", 18., WARN))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(text(13., INK).child(t("A data pack goes into a world")))
                        .child(text(12., DIM).child(t("You have no worlds yet: make one in the game (Singleplayer), then install data packs into it."))),
                )
        });
        let java_note = (!horizon && kind == CKind::Mod).then(|| {
            div()
                .p(px(14.))
                .rounded(px(12.))
                .bg(rgb(S1()))
                .flex()
                .items_start()
                .gap(px(12.))
                .child(icon("info", 17., DIM))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(text(13., INK).font_weight(FontWeight::MEDIUM).child(t("These are Java mods")))
                        .child(div().w_full().child(text(12., DIM).line_height(px(17.)).child(t(
                            "Horizon carries over what is data in them: blocks, items, recipes, world generation, textures. A mod that is only Java code doesn't run, and the install says so. Horizon's own mods are on the Horizon tab.",
                        )))),
                )
        });
        let mut hits = self.mods.results.clone();
        let installed_ids: HashSet<String> = self.mods.installed.iter().map(|i| i.id.clone()).collect();
        // Mors' own optional mods (EMI, Horizonmatica, …), pinned at the top of Discover → Mods on
        // both Horizon and Modrinth when on page 1 and matching the search / category filter.
        let pinned_entries: Vec<mors_launcher::first_party::Entry> = if kind == CKind::Mod && self.mods.page == 0 {
            let cat = if horizon { None } else { self.mods.category.as_deref() };
            self.mods
                .first_party
                .mods
                .iter()
                .filter(|e| mors_launcher::first_party::offered(&self.mods.ready, e))
                .filter(|e| e.matches(&self.mods_query.text, cat))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        if kind == CKind::Mod {
            let fp_ids: HashSet<String> = self.mods.first_party.mods.iter().map(|e| e.id.clone()).collect();
            hits.retain(|h| !fp_ids.contains(&h.id) && !fp_ids.contains(&h.slug));
        }
        let mut rows = div().flex().flex_col().gap(px(2.));
        // A heading says whose they are, once, in place of a badge on each.
        if !pinned_entries.is_empty() {
            rows = rows.child(text(12., FAINT).px(px(12.)).pb(px(2.)).child(t("From Mors")));
        }
        for fp in &pinned_entries {
            let ph = self.first_party_hit(fp);
            let inst = installed_ids.contains(&fp.id);
            rows = rows.child(self.hit_row(ph, inst, horizon, no_world, cx));
        }
        if self.mods.searching {
            let words = if horizon { t("Reading Horizon's registry…") } else { t("Searching…") };
            rows = rows.child(text(12.5, DIM).px(px(12.)).py(px(8.)).child(words));
        } else if let Some(e) = self.mods.error.clone() {
            rows = rows.child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(text(12.5, BAD).child(trf("The catalogue didn't answer: {error}", &[("error", &e)])))
                    .when(horizon, |d| {
                        d.child(div().flex().child(button("try-modrinth", t("Search Modrinth")).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.mods.horizon = false;
                                this.mods_search(cx);
                            },
                        ))))
                    }),
            );
        } else if hits.is_empty() && pinned_entries.is_empty() {
            rows = rows.child(empty_state("search", t("Nothing found"), t("Try other words, or the other catalogue.")));
        }
        // A registry pack is installed when its file is among the packs.
        let active_game = self.active_game();
        let reg_files: HashMap<String, String> = self
            .mods
            .registry
            .iter()
            .flatten()
            .filter_map(|e| Some((e.id.clone(), e.latest_for(&active_game)?.file.clone())))
            .collect();
        if self.mods.total > 0 && !self.mods.searching {
            let found = trf("{count} found", &[("count", &stats::thousands(self.mods.total))]);
            rows = rows.child(
                text(12., FAINT)
                    .px(px(12.))
                    .pb(px(2.))
                    .when(!pinned_entries.is_empty(), |d| d.pt(px(14.)))
                    .child(found),
            );
        }
        for h in hits {
            let installed = installed_ids.contains(&h.slug)
                || (horizon && reg_files.get(&h.id).is_some_and(|f| installed_ids.contains(f)));
            rows = rows.child(self.hit_row(h, installed, horizon, no_world, cx));
        }
        let pages = (self.mods.total + self.mods.per_page - 1) / self.mods.per_page.max(1);
        let pager = (pages > 1 && !self.mods.searching).then(|| self.pager(pages, cx));
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(toolbar)
            .children(notice)
            .children(java_note)
            .child(rows)
            .children(pager)
    }

    fn pager(&mut self, pages: u64, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.mods.page;
        let per = self.mods.per_page;
        let go = |n: u64| {
            cx.listener(move |this: &mut Launcher, _: &ClickEvent, _, cx: &mut Context<Launcher>| {
                this.mods.page = n;
                this.mods_search(cx);
            })
        };
        let mut nums: Vec<u64> = vec![0, page.saturating_sub(1), page, page + 1, pages - 1];
        nums.retain(|n| *n < pages);
        nums.sort();
        nums.dedup();
        let mut row = div().flex().items_center().gap(px(4.)).pt(px(6.));
        row = row.child(
            icon_button("pg-prev", "chevron-left", 32.)
                .when(page == 0, |d| d.opacity(0.3))
                .on_click(go(page.saturating_sub(1))),
        );
        let mut last = None;
        for n in nums {
            if last.is_some_and(|l: u64| n > l + 1) {
                row = row.child(text(12.5, FAINT).px(px(4.)).child("…"));
            }
            row = row.child(tab(format!("pg-{n}"), (n + 1).to_string(), n == page).on_click(go(n)));
            last = Some(n);
        }
        row = row.child(
            icon_button("pg-next", "chevron-right", 32.)
                .when(page + 1 >= pages, |d| d.opacity(0.3))
                .on_click(go((page + 1).min(pages - 1))),
        );
        let per_menu = (self.mods.drop == Some("per")).then(|| {
            let items = [20u64, 50, 100]
                .into_iter()
                .map(|n| {
                    menu_item(format!("per-{n}"))
                        .child(n.to_string())
                        .child(div().flex_1())
                        .when(n == per, |d| d.child(icon("check", 14., ACCENT)))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.mods.per_page = n;
                            this.mods.page = 0;
                            this.mods.drop = None;
                            this.mods_search(cx);
                        }))
                })
                .collect::<Vec<_>>();
            gpui::deferred(div().absolute().bottom(px(40.)).right_0().child(menu(140.).occlude().children(items)))
                .with_priority(1)
        });
        row.child(div().flex_1()).child(text(12.5, DIM).child(t("Per page"))).child(
            div()
                .relative()
                .child(dropdown("per-pick", per.to_string(), self.mods.drop == Some("per")).min_w(px(80.)).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.mods.drop = if this.mods.drop == Some("per") { None } else { Some("per") };
                        cx.notify();
                    }),
                ))
                .children(per_menu),
        )
    }

    fn hit_row(
        &mut self,
        h: Hit,
        installed: bool,
        horizon: bool,
        no_world: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let fallback = self.mods.tab.icon();
        let tile = self.tile(h.icon.as_deref(), 52., fallback, cx);
        let h1 = h.clone();
        let mut meta = div().flex().items_center().gap(px(14.)).text_size(px(12.)).text_color(rgb(FAINT));
        if h.downloads > 0 {
            meta = meta.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(icon("download", 12., FAINT))
                    .child(stats::thousands(h.downloads)),
            );
        }
        if h.follows > 0 {
            meta = meta.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(icon("heart", 12., FAINT))
                    .child(stats::thousands(h.follows)),
            );
        }
        if let Some(when) = iso_time(&h.updated) {
            meta = meta.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(icon("refresh-cw", 12., FAINT))
                    .child(super::play::ago(when)),
            );
        }
        // Categories are plain words: a pill is a tag.
        if !h.categories.is_empty() {
            meta = meta.child(category_line(h.categories.iter().take(3)));
        }
        let first_party = h.id.strip_prefix("mors:").and_then(|id| self.first_party_entry(id));
        let support = if first_party.is_some() { None } else { self.mods.support.get(&h.slug).cloned() };
        let entry = if first_party.is_some() {
            None
        } else {
            horizon
                .then(|| self.mods.registry.as_ref().and_then(|r| r.iter().find(|e| e.id == h.id).cloned()))
                .flatten()
        };
        let native = first_party.is_some() || entry.as_ref().is_some_and(|e| e.native());
        let fp_version = first_party.as_ref().map(|e| e.version.clone());
        let is_pinned = first_party.is_some();
        let control = self.install_control(&h, horizon, installed, no_world, false, cx);
        row_box(gpui::ElementId::Name(format!("hit-{}", h.id).into()), false)
            .items_start()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.open_detail(h1.clone(), None, horizon || is_pinned, cx)
            }))
            .child(tile)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(text(14., INK).font_weight(FontWeight::SEMIBOLD).child(h.title.clone()))
                            .when_some(fp_version, |d, v| d.child(text(12., DIM).child(v)))
                            .when(!h.author.is_empty(), |d| {
                                d.child(text(12., FAINT).child(trf("by {author}", &[("author", &h.author)])))
                            })
                            .when(native, |d| d.child(tag_pill(&h.id, Tag::Native)))
                            .when_some(support, |d, s| {
                                d.child(text(12., if s == "Works" { GOOD } else { WARN }).child(t(&s)))
                            }),
                    )
                    .child(text(12.5, DIM).line_clamp(2).child(h.summary.clone()))
                    .child(meta),
            )
            .child(div().on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(control))
    }

    /// A thing's page over the window: picture, words, counts, its description, links.
    pub fn detail_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(d) = self.mods.detail.clone() else { return div().into_any_element() };
        // A registry entry: its page made from the entry itself.
        let entry = d
            .horizon
            .then(|| self.mods.registry.as_ref().and_then(|r| r.iter().find(|e| e.id == d.hit.id).cloned()))
            .flatten();
        let p = d.project.clone().or_else(|| {
            entry.as_ref().map(|e| content::Project {
                id: e.id.clone(),
                slug: e.id.clone(),
                title: e.name.clone(),
                summary: e.summary.clone(),
                body: {
                    let mut b = e.description.clone();
                    for v in e.versions.iter().rev().take(5) {
                        b.push_str(&format!("\n\n## {} {}\n{}", v.version, v.published, v.changelog));
                    }
                    b
                },
                icon: e.icon_url(),
                updated: e
                    .versions
                    .iter()
                    .map(|v| v.published.clone())
                    .max()
                    .map(|d| format!("{d}T12:00:00Z"))
                    .unwrap_or_default(),
                license: e.license.clone(),
                categories: e.categories.iter().chain(e.tags.iter()).cloned().collect(),
                versions: e
                    .versions
                    .iter()
                    .map(|v| v.game.clone())
                    .filter(|g| !g.is_empty())
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect(),
                page: if e.source.starts_with("https://") { e.source.clone() } else { String::new() },
                ..Default::default()
            })
        });
        let icon_url = p.as_ref().and_then(|p| p.icon.clone()).or(d.hit.icon.clone());
        let tile = if d.hit.title == "Mors" && d.installed.is_some() {
            mors_tile(64.).into_any_element()
        } else {
            self.tile(icon_url.as_deref(), 64., self.mods.tab.icon(), cx)
        };
        let title = p.as_ref().map(|p| p.title.clone()).unwrap_or(d.hit.title.clone());
        let summary = p.as_ref().map(|p| p.summary.clone()).unwrap_or(d.hit.summary.clone());
        let page_url = p.as_ref().map(|p| p.page.clone()).or(Some(d.hit.page.clone()).filter(|u| !u.is_empty()));
        let installed_ids: HashSet<String> = self.mods.installed.iter().map(|i| i.id.clone()).collect();
        let is_installed = d.installed.is_some()
            || installed_ids.contains(&d.hit.slug)
            || p.as_ref().is_some_and(|p| installed_ids.contains(&p.slug));
        // The same tag as in the lists.
        let tag = match &d.installed {
            Some(it) => Tag::of(it),
            None if d.hit.id.starts_with("mors:") || entry.as_ref().is_some_and(|e| e.native()) => Some(Tag::Native),
            None if !d.horizon && self.mods.tab == Tab::Mods => Some(Tag::Ported),
            None => None,
        };
        let is_fp_detail = d.hit.id.starts_with("mors:") || self.first_party_entry(&d.hit.slug).is_some();
        let hit = d.hit.clone();
        let mut actions = div().flex().items_center().gap(px(8.));
        if let Some(it) = d.installed.clone().filter(|i| i.id != "mors" && i.what != What::Core) {
            let (a, b, c) = (it.clone(), it.clone(), it.clone());
            actions = actions
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(switch("d-switch", it.on).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let (it, on) = (a.clone(), !a.on);
                            if let Some(d) = this.mods.detail.as_mut().and_then(|d| d.installed.as_mut()) {
                                d.on = on;
                            }
                            this.mods_do(cx, move |cli| mods::switch(cli, &it, on));
                        })))
                        .child(text(13., DIM).child(if it.on { t("On") } else { t("Off") })),
                )
                .when_some(b.path.clone(), |d, f| {
                    d.child(
                        icon_text_button("d-file", "file", t("Show file"))
                            .on_click(move |_: &ClickEvent, _, cx| cx.reveal_path(&f)),
                    )
                })
                .child(icon_text_button("d-remove", "trash-2", t("Remove")).text_color(rgb(BAD)).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.ask_remove(c.clone());
                        cx.notify();
                    }),
                ));
        } else if let Some(it) = d.installed.clone().filter(|i| i.what == What::Core) {
            let a = it.clone();
            actions = actions.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(switch("d-core-switch", it.on).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let (it, on) = (a.clone(), !a.on);
                        if let Some(d) = this.mods.detail.as_mut().and_then(|d| d.installed.as_mut()) {
                            d.on = on;
                        }
                        this.mods_do(cx, move |cli| mods::switch(cli, &it, on));
                    })))
                    .child(text(13., DIM).child(if it.on { t("On") } else { t("Off") })),
            );
        } else if d.installed.is_some() {
            actions = actions.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(switch("d-mors", self.settings.mors_on).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.settings.mors_on = !this.settings.mors_on;
                            this.save_settings();
                            cx.notify();
                        },
                    )))
                    .child(text(13., DIM).child(if self.settings.mors_on {
                        t("On")
                    } else {
                        t("Off: the game starts as plain Horizon")
                    })),
            );
        } else if is_installed {
            actions = actions.child(text(13., GOOD).child(t("Installed|item")));
        } else {
            let no_world = self.mods.tab == Tab::Datapacks && self.target_world().is_none();
            let horizon = d.horizon;
            actions = actions.child(self.install_control(&hit, horizon, false, no_world, true, cx));
            if let Some(why) = self.cannot_install(&hit, horizon, no_world) {
                actions = actions.child(text(12.5, WARN).max_w(px(380.)).child(why));
            }
        }
        if let Some(u) = page_url.clone() {
            if !u.is_empty() {
                actions = actions.child(
                    icon_text_button(
                        "d-page",
                        "external-link",
                        if d.horizon { t("Source code") } else { t("Open on Modrinth") },
                    )
                    .on_click(move |_: &ClickEvent, _, cx| cx.open_url(&u)),
                );
            }
        }
        // A native or first-party mod's links sit beside its buttons, not in the text.
        let native_page =
            is_fp_detail || d.installed.as_ref().is_some_and(|i| matches!(i.what, What::Native | What::Core));
        if native_page {
            for (name, url) in p.iter().flat_map(|p| p.links.clone()) {
                let u = url.clone();
                actions = actions.child(
                    icon_text_button(
                        format!("d-link-{name}"),
                        "external-link",
                        if name == "Issues" { t("Report a problem") } else { t(name) },
                    )
                    .on_click(move |_: &ClickEvent, _, cx| cx.open_url(&u)),
                );
            }
        }
        let mut facts = div().flex().flex_wrap().gap_x(px(32.)).gap_y(px(10.));
        if let Some(p) = &p {
            if p.downloads > 0 || p.follows > 0 {
                facts = facts
                    .child(fact(t("Downloads"), stats::thousands(p.downloads)))
                    .child(fact(t("Followers"), stats::thousands(p.follows)));
            }
            if let Some(it) =
                d.installed.as_ref().filter(|i| matches!(i.what, What::Native | What::Core) && !i.version.is_empty())
            {
                facts = facts.child(fact(t("Version"), it.version.clone()));
            } else if let Some(fp) = self.first_party_entry(&d.hit.slug) {
                facts = facts.child(fact(t("Version"), fp.version));
            }
            if let Some(w) = iso_time(&p.updated) {
                facts = facts.child(fact(t("Updated"), super::play::ago(w)));
            }
            if !p.license.is_empty() {
                facts = facts.child(fact(t("Licence"), p.license.clone()));
            }
        } else if let Some(it) = &d.installed {
            if !it.version.is_empty() {
                facts = facts.child(fact(t("Version"), it.version.clone()));
            }
        }
        let mut body = div().flex().flex_col().gap(px(10.));
        if let Some(e) = &d.error {
            body = body.child(text(12.5, BAD).child(e.clone()));
        } else if p.is_none() && !d.horizon {
            body = body.child(text(12.5, DIM).child(t("Loading the page…")));
        }
        if let Some(p) = &p {
            if let Some(g) = p.gallery.first() {
                if let Some(pic) = self.picture(g, cx) {
                    body = body.child(
                        div()
                            .h(px(230.))
                            .rounded(px(12.))
                            .overflow_hidden()
                            .bg(rgb(S2()))
                            .child(img(pic).size_full().object_fit(ObjectFit::Cover)),
                    );
                }
            }
            for b in content::blocks(&p.body) {
                body = body.child(match b {
                    Block::Heading(h) => text(15., INK).font_weight(FontWeight::SEMIBOLD).pt(px(6.)).child(h),
                    Block::Para(s) => text(13., DIM).line_height(px(20.)).child(s),
                    Block::Item(s) => div()
                        .flex()
                        .gap(px(8.))
                        .child(text(13., FAINT).child("·"))
                        .child(text(13., DIM).flex_1().min_w(px(0.)).line_height(px(20.)).child(s)),
                });
            }
            if !p.categories.is_empty() || !p.versions.is_empty() {
                body = body.child(
                    div()
                        .pt(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .text_size(px(12.))
                        .text_color(rgb(FAINT))
                        .when(!p.categories.is_empty(), |d| d.child(category_line(p.categories.iter())))
                        .when(!p.versions.is_empty(), |d| d.child(format!("Minecraft {}", p.versions.join(", ")))),
                );
            }
            if !p.links.is_empty() && !native_page {
                body = body.child(div().flex().flex_wrap().gap(px(4.)).children(p.links.iter().map(|(name, url)| {
                    let u = url.clone();
                    link(format!("lnk-{name}"), t(name))
                        .child(icon("arrow-up-right", 13., DIM))
                        .on_click(move |_: &ClickEvent, _, cx| cx.open_url(&u))
                })));
            }
        }
        if let Some(tag) = tag {
            body = body.child(text(13., DIM).line_height(px(20.)).child(t(tag.hint())));
        }
        let height = (f32::from(window.viewport_size().height) - 90.).min(640.);
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("detail")
                    .relative()
                    .w(px(760.))
                    .h(px(height))
                    .rounded(px(18.))
                    .bg(rgb(S1()))
                    .shadow_lg()
                    .occlude()
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .flex()
                    .flex_col()
                    .child(
                        tip(icon_button("d-close", "x", 32.), t("Close · Esc"))
                            .absolute()
                            .top(px(14.))
                            .right(px(14.))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.mods.detail = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .px(px(28.))
                            .pt(px(26.))
                            .pb(px(18.))
                            .flex()
                            .flex_col()
                            .gap(px(16.))
                            .child(
                                div().flex().gap(px(16.)).pr(px(40.)).child(tile).child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap(px(8.))
                                                .child(text(21., INK).font_weight(FontWeight::SEMIBOLD).child(title))
                                                .children(tag.map(|tag| tag_pill("detail", tag))),
                                        )
                                        .when(!d.hit.author.is_empty(), |x| {
                                            x.child(
                                                text(12.5, FAINT)
                                                    .child(trf("by {author}", &[("author", &d.hit.author)])),
                                            )
                                        })
                                        .child(text(13., DIM).child(summary)),
                                ),
                            )
                            .child(actions)
                            .child(facts),
                    )
                    .child(
                        div()
                            .id("detail-body")
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .px(px(28.))
                            .pb(px(26.))
                            .child(body),
                    ),
            )
            .into_any_element()
    }

    // ---------- worlds ----------

    fn worlds_view(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.mods.worlds_loaded {
            self.worlds_reload(cx);
        }
        let saves = self.instance.as_ref().map(|i| i.home.join("saves"));
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(text(12.5, FAINT).child(t("Mors' single-player worlds. Backups go into the game folder's backups.")))
            .child(div().flex_1())
            .child(icon_text_button("w-folder", "folder-open", t("Worlds folder")).on_click(
                move |_: &ClickEvent, _, cx| {
                    if let Some(s) = &saves {
                        let _ = std::fs::create_dir_all(s);
                        cx.open_with_system(s);
                    }
                },
            ))
            .child(
                tip(icon_button("w-refresh", "refresh-cw", 34.), t("Refresh"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.worlds_reload(cx))),
            );
        let mut list = div().flex().flex_col().gap(px(2.));
        if self.mods.worlds.is_empty() {
            list = list.child(empty_state(
                "earth",
                t("No worlds yet"),
                t("Make one in the game (Singleplayer): it shows here with its backups and data packs."),
            ));
        }
        for w in self.mods.worlds.clone() {
            list = list.child(self.world_row(w, cx));
        }
        div().flex().flex_col().gap(px(12.)).child(head).child(list)
    }

    fn world_row(&mut self, w: World, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.mods.world_open.as_deref() == Some(w.folder.as_str());
        let tile = match &w.icon {
            Some(p) => img(p.clone())
                .size(px(44.))
                .rounded(px(10.))
                .flex_none()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => div()
                .size(px(44.))
                .rounded(px(10.))
                .bg(rgb(S2()))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon("earth", 18., FAINT))
                .into_any_element(),
        };
        let when = (w.last_played_ms > 0)
            .then(|| super::play::ago(SystemTime::UNIX_EPOCH + Duration::from_millis(w.last_played_ms)));
        let note = [Some(t(&w.mode).to_string()), w.version.clone(), when, Some(size_words(w.size))]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        let (f1, f2, f3, f4) = (w.folder.clone(), w.folder.clone(), w.folder.clone(), w.folder.clone());
        let path = w.path.clone();
        let world_name = w.name.clone();
        let tool = |id: String, name: &'static str, words: SharedString| tip(icon_button(id, name, 32.), words);
        let mut row = div().flex().flex_col().rounded(px(12.)).when(open, |d| d.bg(rgb(S1())));
        row = row.child(
            row_box(gpui::ElementId::Name(format!("world-{}", w.folder).into()), false)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.mods.world_open = if this.mods.world_open.as_deref() == Some(f1.as_str()) { None } else { Some(f1.clone()) };
                    this.mods.datapacks.clear();
                    this.worlds_reload(cx);
                }))
                .child(tile)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child(w.name.clone()))
                        .child(text(12., DIM).child(note)),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(2.))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(tool(format!("wf-{}", w.folder), "folder-open", t("Open folder")).on_click(move |_: &ClickEvent, _, cx| cx.open_with_system(&path)))
                        .child(tool(format!("wb-{}", w.folder), "download", t("Make a backup")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let f = f2.clone();
                            this.toast(tr("Making a backup…").into_owned());
                            this.mods_do(cx, move |cli| content::world_do(cli, "backup", &f).map(drop));
                        })))
                        .child(tool(format!("wc-{}", w.folder), "copy", t("Copy the world")).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let f = f3.clone();
                            this.mods_do(cx, move |cli| content::world_do(cli, "copy", &f).map(drop));
                        })))
                        .child(
                            tool(format!("wd-{}", w.folder), "trash-2", t("Delete the world"))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    let f = f4.clone();
                                    this.ask = Some(Ask::new(
                                        "Delete the world “{name}”?",
                                        &world_name,
                                        "It goes to the trash, with its backups left where they are. You can bring it back from the trash.",
                                        "Delete",
                                        move |this, cx| {
                                            let f = f.clone();
                                            this.mods_do(cx, move |cli| content::world_do(cli, "delete", &f).map(drop));
                                        },
                                    ));
                                    cx.notify();
                                })),
                        )
                        .child(icon(if open { "chevron-down" } else { "chevron-right" }, 14., FAINT).ml(px(6.)).mt(px(9.))),
                ),
        );
        if open {
            let world = w.folder.clone();
            let mut packs = div()
                .px(px(18.))
                .pb(px(14.))
                .pl(px(70.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(text(12., FAINT).child(t("Data packs")));
            if self.mods.datapacks.is_empty() {
                packs = packs.child(text(12.5, DIM).child(t("None in this world.")));
            }
            for p in self.mods.datapacks.clone() {
                let (wf, file, pname) = (world.clone(), p.file.clone(), p.name.clone());
                packs = packs.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(icon("database", 14., FAINT))
                        .child(text(13., INK).child(p.name.clone()))
                        .child(text(12., if p.enabled { GOOD } else { FAINT }).child(if p.enabled {
                            t("On")
                        } else {
                            t("Off")
                        }))
                        .child(div().flex_1())
                        .child(
                            tip(icon_button(format!("dpr-{}", p.file), "trash-2", 28.), t("Remove from the world"))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    let (w, f) = (wf.clone(), file.clone());
                                    this.ask = Some(Ask::new(
                                        "Remove the data pack “{name}”?",
                                        &pname,
                                        "It leaves this world; what it already made in the world stays.",
                                        "Remove",
                                        move |this, cx| {
                                            let (w, f) = (w.clone(), f.clone());
                                            this.mods_do(cx, move |cli| content::datapack_remove(cli, &w, &f));
                                        },
                                    ));
                                    cx.notify();
                                })),
                        ),
                );
            }
            packs = packs.child(div().flex().pt(px(4.)).child(
                icon_text_button("dp-find", "search", t("Find data packs")).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.mods.target_world = Some(world.clone());
                        this.set_tab(Tab::Datapacks, cx);
                    },
                )),
            ));
            row = row.child(packs);
        }
        row
    }

    // ---------- servers ----------

    fn servers_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.mods.servers_loaded {
            self.servers_reload(cx);
        }
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(text(12.5, FAINT).child(t("The same list as the game's Multiplayer screen.")))
            .child(div().flex_1())
            .child(icon_text_button("s-add", "plus", t("Add a server")).on_click(cx.listener(
                |this, _: &ClickEvent, window, cx| {
                    this.mods.adding_server = !this.mods.adding_server;
                    if this.mods.adding_server {
                        window.focus(&this.server_address.focus, cx);
                    }
                    cx.notify();
                },
            )))
            .child(tip(icon_button("s-refresh", "refresh-cw", 34.), t("Ping again")).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.mods.statuses.clear();
                    this.servers_reload(cx);
                },
            )));
        let form = self.mods.adding_server.then(|| {
            div()
                .p(px(14.))
                .rounded(px(12.))
                .bg(rgb(S1()))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div().w(px(200.)).child(
                        self.server_name
                            .view("srv-name", window, None)
                            .bg(rgb(BG()))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                window.focus(&this.server_name.focus, cx);
                                cx.notify();
                            }))
                            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                                match this.server_name.key(ev, cx) {
                                    Key::Enter => this.add_server(cx),
                                    Key::Changed => {}
                                    Key::Ignored => return,
                                }
                                cx.stop_propagation();
                                cx.notify();
                            })),
                    ),
                )
                .child(
                    div().flex_1().child(
                        self.server_address
                            .view("srv-address", window, None)
                            .bg(rgb(BG()))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                window.focus(&this.server_address.focus, cx);
                                cx.notify();
                            }))
                            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                                match this.server_address.key(ev, cx) {
                                    Key::Enter => this.add_server(cx),
                                    Key::Changed => {}
                                    Key::Ignored => return,
                                }
                                cx.stop_propagation();
                                cx.notify();
                            })),
                    ),
                )
                .child(
                    button("srv-add", t("Add"))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.add_server(cx))),
                )
                .child(link("srv-cancel", t("Cancel")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.mods.adding_server = false;
                    cx.notify();
                })))
        });
        let mut list = div().flex().flex_col().gap(px(2.));
        if self.mods.servers.is_empty() {
            list = list.child(empty_state(
                "server",
                t("No servers yet"),
                t("Add one with its address: the game's Multiplayer list shows it too."),
            ));
        }
        for (n, s) in self.mods.servers.clone().into_iter().enumerate() {
            list = list.child(self.server_row(n, s, cx));
        }
        div().flex().flex_col().gap(px(12.)).child(head).children(form).child(list)
    }

    fn add_server(&mut self, cx: &mut Context<Self>) {
        let address = self.server_address.text.trim().to_owned();
        if address.is_empty() {
            return;
        }
        let name = self.server_name.text.trim().to_owned();
        self.server_address.text.clear();
        self.server_name.text.clear();
        self.mods.adding_server = false;
        let Some(cli) = self.mods_cli() else { return };
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { content::server_add(&cli, &name, &address) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(e) = r {
                    this.toast(e);
                }
                this.servers_reload(cx);
            });
        })
        .detach();
    }

    fn server_row(&mut self, n: usize, s: Server, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.mods.statuses.get(&s.address).cloned();
        let picture = self.mods.pictures.get(&format!("server:{}", s.address)).cloned();
        let tile = match picture {
            Some(p) => img(p).size(px(44.)).rounded(px(10.)).flex_none().into_any_element(),
            None => div()
                .size(px(44.))
                .rounded(px(10.))
                .bg(rgb(S2()))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon("server", 18., FAINT))
                .into_any_element(),
        };
        let server_name = if s.name.is_empty() { s.address.clone() } else { s.name.clone() };
        let right = match &status {
            None => text(12., FAINT).child(t("Asking…")).into_any_element(),
            Some(None) => text(12., BAD).child(t("Not answering")).into_any_element(),
            Some(Some(st)) => div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(2.))
                .child(text(13., INK).font_weight(FontWeight::MEDIUM).child(format!(
                    "{} / {}",
                    stats::thousands(st.online),
                    stats::thousands(st.max)
                )))
                .child(
                    text(
                        11.5,
                        if st.ping_ms < 150 {
                            GOOD
                        } else if st.ping_ms < 300 {
                            WARN
                        } else {
                            BAD
                        },
                    )
                    .child(trf("{ms} ms", &[("ms", &st.ping_ms.to_string())])),
                )
                .into_any_element(),
        };
        let motd = status.clone().flatten().map(|s| s.motd).unwrap_or_default();
        let version = status.flatten().map(|s| s.version).filter(|v| !v.is_empty());
        row_box(gpui::ElementId::Name(format!("srv-{n}").into()), false)
            .child(tile)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(text(13.5, INK).font_weight(FontWeight::MEDIUM).child(s.name.clone()))
                            .child(text(12., FAINT).child(s.address.clone()))
                            .children(version.map(pill)),
                    )
                    .when(!motd.is_empty(), |d| d.child(text(12., DIM).line_clamp(2).child(motd))),
            )
            .child(right)
            .child(tip(icon_button(format!("srv-rm-{n}"), "trash-2", 32.), t("Remove from the list")).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.ask = Some(Ask::new(
                        "Remove “{name}” from your servers?",
                        &server_name,
                        "Only the list's entry goes; you can add the server again by its address.",
                        "Remove",
                        move |this, cx| {
                            let Some(cli) = this.mods_cli() else { return };
                            cx.spawn(async move |this, cx| {
                                let r = cx
                                    .background_executor()
                                    .spawn(async move { content::server_remove(&cli, n + 1) })
                                    .await;
                                let _ = this.update(cx, |this, cx| {
                                    if let Err(e) = r {
                                        this.toast(e);
                                    }
                                    this.servers_reload(cx);
                                });
                            })
                            .detach();
                        },
                    ));
                    cx.notify();
                }),
            ))
    }
}

/// A big quiet note in the middle of an empty list.
pub fn empty_state(name: &'static str, title: SharedString, note: SharedString) -> gpui::Div {
    div()
        .w_full()
        .py(px(56.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .size(px(64.))
                .rounded(px(18.))
                .bg(rgb(S1()))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(name, 28., FAINT)),
        )
        .child(text(15., INK).font_weight(FontWeight::MEDIUM).child(title))
        .child(text(12.5, DIM).max_w(px(360.)).text_center().child(note))
}

/// A mod's tag, its meaning on hover.
fn tag_pill(key: &str, tag: Tag) -> impl IntoElement {
    tip(div().id(gpui::ElementId::Name(format!("tag-{key}").into())).child(pill(t(tag.label()))), t(tag.hint()))
}

/// Categories as one quiet line of words.
fn category_line<'a>(of: impl Iterator<Item = &'a String>) -> String {
    let mut words: Vec<String> = Vec::new();
    for w in of.map(|c| category_words(c).to_string()) {
        if !words.contains(&w) {
            words.push(w);
        }
    }
    words.join(" · ")
}

/// A Modrinth category as words (`game-mechanics` → "Game mechanics").
fn category_words(c: &str) -> SharedString {
    let words = c.replace('-', " ");
    let mut chars = words.chars();
    let shown = match chars.next() {
        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    };
    t(&shown)
}

/// `2026-11-30T00:13:28.123Z` as a time.
pub fn iso_time(iso: &str) -> Option<SystemTime> {
    let (date, rest) = iso.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut h = rest.get(..8)?.split(':').map(|p| p.parse::<i64>().ok());
    let (hh, mm, ss) = (h.next()??, h.next()??, h.next()??);
    // Days from the civil date (Howard Hinnant's algorithm).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + hh * 3600 + mm * 60 + ss;
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs.max(0) as u64))
}

fn size_words(bytes: u64) -> String {
    let ru = i18n::is_ru();
    if bytes >= 1 << 30 {
        format!("{:.1} {}", bytes as f64 / (1u64 << 30) as f64, if ru { "ГБ" } else { "GB" })
    } else {
        format!("{:.1} {}", bytes as f64 / (1u64 << 20) as f64, if ru { "МБ" } else { "MB" })
    }
}

fn row_box(id: impl Into<gpui::ElementId>, on: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(14.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(12.))
        .when(on, |d| d.bg(rgb(S1())))
        .hover(|s| s.bg(rgb(S1())))
}

fn status((label, color): (SharedString, u32)) -> impl IntoElement {
    div()
        .w(px(90.))
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(12.))
        .text_color(rgb(color))
        .child(div().size(px(6.)).rounded_full().bg(rgb(color)))
        .child(label)
}
