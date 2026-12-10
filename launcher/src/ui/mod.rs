//! The Mors launcher's window: five pages on top (Play, Mods, Profiles, Wardrobe, Versions), the
//! account and Settings on the right, Settings over everything. Long steps run on worker threads
//! (`flow`) and report `Event`s; quiet checks (counts, new releases) run on timers while the window
//! is open, so a new Mors shows without a restart.

mod build;
mod field;
mod launcher_update;
mod mods;
mod play;
mod profiles;
mod settings;
pub mod shot;
mod theme;
mod versions;
mod wardrobe;

use field::{Field, Key};
use gpui::{
    div, img, prelude::*, px, rgb, AnyWindowHandle, App, ClickEvent, Context, FocusHandle, FontWeight, Image,
    ImageFormat, KeyDownEvent, MouseButton, MouseDownEvent, SharedString, Window, WindowControlArea,
};
use mors_launcher::{
    cli::{Account, Instance},
    flow::{self, Event},
    disk, game, github, update,
    home::Home,
    i18n::{self, tr, trf},
    keychain,
    settings::{Settings, WhilePlaying},
    stats,
};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use theme::*;

/// A GitLab personal access token with the one scope the launcher needs, named for it.
pub const TOKEN_LINK: &str = "https://gitlab.com/-/user_settings/personal_access_tokens?name=Mors%20launcher&scopes=read_api";
pub const REPO_LINK: &str = "https://github.com/fosoaq/mors";
pub const STATS_LINK: &str = "https://playhorizon.dev/stats";

/// The window's bar and the pages' column.
pub const TITLE_H: f32 = 52.;
pub const SIDE_W: f32 = 196.;

/// How often the window asks GitHub for a new Mors while it is open.
const CHECK_EVERY: Duration = Duration::from_secs(5 * 60);
/// How often the player counts are asked.
const COUNT_EVERY: Duration = Duration::from_secs(60);

pub fn t(text: &str) -> SharedString {
    tr(text).into_owned().into()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Play,
    Library,
    Discover,
    Profiles,
    Wardrobe,
    Versions,
}

impl Page {
    pub const ALL: [Page; 6] = [Page::Play, Page::Library, Page::Discover, Page::Profiles, Page::Wardrobe, Page::Versions];

    fn label(self) -> &'static str {
        match self {
            Page::Play => "Play",
            Page::Library => "Library",
            Page::Discover => "Discover",
            Page::Profiles => "Profiles",
            Page::Wardrobe => "Wardrobe",
            Page::Versions => "Versions",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Page::Play => "play",
            Page::Library => "package",
            Page::Discover => "compass",
            Page::Profiles => "layers",
            Page::Wardrobe => "shirt",
            Page::Versions => "history",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Menu {
    None,
    Account,
    Version,
    More,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlayTab {
    Shots,
    Log,
    Build,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LogLevel {
    All,
    Warnings,
    Errors,
}

pub struct Launcher {
    pub home: Home,
    pub settings: Settings,
    pub window: AnyWindowHandle,
    pub focus: FocusHandle,
    /// No token yet, or only a GitHub one since Mors moved to GitLab: the window asks first.
    pub needs_token: bool,
    /// The kept token is GitHub's: the token screen says Mors moved and lets it wait.
    pub token_moved: bool,
    pub token: Field,

    pub page: Page,
    pub menu: Menu,
    pub settings_open: bool,
    pub settings_section: usize,
    pub settings_search: Field,
    pub game_args: Field,
    pub proxy: Field,
    pub wrapper: Field,
    pub env_vars: Field,
    pub pre_launch: Field,
    pub post_exit: Field,
    pub cli_settings: settings::CliSettings,
    pub game_w: Field,
    pub game_h: Field,
    /// "My own…" picked for the game window's size: its fields show.
    pub game_size_custom: bool,

    pub busy: bool,
    pub playing: bool,
    pub starting: bool,
    pub pid: Option<u32>,
    /// Games started beside the first (their process groups).
    pub seconds: Vec<u32>,
    pub stopping: bool,
    pub since: Option<Instant>,
    pub status: String,
    pub error: Option<String>,
    pub progress: Option<(String, u64, u64)>,
    pub code: Option<(String, String)>,
    pub account: Option<String>,
    pub accounts: Vec<Account>,
    pub heads: HashMap<String, Arc<Image>>,
    pub installed: Option<String>,
    pub newest: Option<(String, bool)>,
    pub releases: Vec<github::Release>,
    pub release_selected: Option<String>,
    /// Other installed versions of Mors (besides the one in use).
    pub kept: Vec<String>,
    /// The version a step works on now and what it does (Versions shows its progress there).
    pub version_job: Option<(String, &'static str)>,
    /// Why that version's last step failed: Versions shows it where the progress was.
    pub version_error: Option<(String, String)>,
    /// What Mors keeps on disk (Settings → Disk space), when it was measured, and a measuring
    /// under way.
    pub disk: Option<(Instant, disk::Report)>,
    pub disk_reading: bool,
    /// What a step is deleting, and why the last such step failed: shown in the same section.
    pub disk_job: Option<disk::Kind>,
    pub disk_error: Option<String>,
    pub instance: Option<Instance>,
    pub playing_now: Option<u64>,
    pub on_smp: Option<u64>,
    pub checked: Option<Instant>,
    /// A newer release on its way in, beside whatever else runs.
    pub updating: Option<Updating>,
    /// The version whose download is whole and waits for the game to close.
    pub waiting: Option<String>,
    /// The version the player pressed Update for.
    pub update_asked: Option<String>,
    /// The version that did not come in, and why; the next check tries again.
    pub update_failed: Option<(String, String)>,
    /// The version the step that runs now puts into place.
    pub applying: Option<String>,
    /// Versions removed by hand: they don't come back by themselves.
    pub removed: Vec<String>,
    /// The game ran in the step that is ending.
    pub played: bool,
    /// A check the player asked for: under way, then what it found.
    pub checking: bool,
    pub found: Option<(Found, Instant)>,

    pub play_tab: PlayTab,
    pub shots: Vec<game::Shot>,
    /// Screenshot → its small copy for the grid.
    pub thumbs: HashMap<std::path::PathBuf, std::path::PathBuf>,
    pub shots_shown: usize,
    pub viewer: Option<usize>,
    pub viewer_zoom: f32,
    pub viewer_pan: (f32, f32),
    pub viewer_drag: Option<gpui::Point<gpui::Pixels>>,
    /// The black hole's pictures for the Play page (NASA SVS 14576), as `play::HOLE_ARTS`.
    pub holes: Vec<Arc<Image>>,
    /// The newest screenshot's width over height: the grid's cells take it, so none is cut.
    pub shot_aspect: f32,
    /// The sign-in program while it waits for the browser, so Cancel can stop it.
    pub signing: Option<u32>,
    /// A sign-in the player asked for is under way.
    pub signing_in: bool,
    pub log: Vec<String>,
    pub log_level: LogLevel,
    pub log_search: Field,
    pub log_follow: bool,
    pub log_scroll: gpui::ScrollHandle,
    /// The native mods' build: its progress, log and result.
    pub nb: build::NativeBuild,
    /// The Play page's own scroll, and where it stood when the wheel turned over the log: the
    /// page's own handler runs after the log's and would move too, so the place is put back.
    pub page_scroll: gpui::ScrollHandle,
    pub page_pin: Option<gpui::Point<gpui::Pixels>>,
    pub page_rest: gpui::Point<gpui::Pixels>,
    pub toast: Option<(String, Instant)>,
    /// A newer launcher: out, coming down, waiting, or just come in.
    pub own: launcher_update::SelfUpdate,
    /// An open dropdown in Settings (its row's key).
    pub settings_menu: Option<&'static str>,
    pub mods: mods::ModsState,
    pub mods_query: Field,
    pub server_name: Field,
    pub server_address: Field,
    pub wardrobe: wardrobe::WardrobeState,
    pub profiles: profiles::ProfilesState,
    /// A question over everything (deleting a world, removing a mod…): Cancel or the action.
    pub ask: Option<Ask>,
}

/// The download of a newer release: how far it is.
pub struct Updating {
    pub version: String,
    pub done: u64,
    pub total: u64,
    pub unpacking: bool,
}

/// What a check the player asked for found.
pub enum Found {
    /// Nothing that isn't on the computer already.
    Latest,
    /// What is out and not here: a Mors version, a newer launcher, or both.
    New { mors: Option<String>, launcher: Option<String> },
    Failed(String),
}

/// The least a check shows itself for: one whole pass of the Morse line, so an answer that comes
/// at once still reads as a check that happened.
const CHECK_SHOWN: Duration = Duration::from_millis(2400);

/// A question that waits for a yes: what, why it matters, the action's word, and what it does.
pub struct Ask {
    pub title: String,
    pub note: String,
    pub yes: String,
    pub act: std::rc::Rc<dyn Fn(&mut Launcher, &mut Context<Launcher>)>,
    /// An ordinary yes (the accent), not the warning colour a deletion has.
    pub calm: bool,
}

impl Ask {
    /// `title` and `note` are translated; `name` fills `{name}` in the title.
    pub fn new(title: &str, name: &str, note: &str, yes: &str, act: impl Fn(&mut Launcher, &mut Context<Launcher>) + 'static) -> Ask {
        Ask {
            title: i18n::trf(title, &[("name", name)]),
            note: tr(note).into_owned(),
            yes: tr(yes).into_owned(),
            act: std::rc::Rc::new(act),
            calm: false,
        }
    }
}

impl Launcher {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Closing the window while mods build would stop the build half way: ask first.
        let me = cx.entity();
        window.on_window_should_close(cx, move |_, cx| {
            if !build::BUILDING.load(std::sync::atomic::Ordering::SeqCst) || build::CLOSE_OK.load(std::sync::atomic::Ordering::SeqCst) {
                return true;
            }
            me.update(cx, |this, cx| {
                this.ask_close_during_build();
                cx.notify();
            });
            false
        });
        let home = Home::locate();
        let used_before = ["settings.json", "state.json"].iter().any(|f| home.root.join(f).is_file());
        let mut settings = Settings::load(&home);
        // MORS_LAUNCHER_LOOK="place,picture,colours" for pictures of other looks (never saved).
        if let Ok(look) = std::env::var("MORS_LAUNCHER_LOOK") {
            let mut parts = look.split(',');
            if let Some(l) = parts.next().and_then(|l| serde_json::from_value(serde_json::Value::String(l.into())).ok()) {
                settings.hole_place = l;
            }
            if let Some(a) = parts.next() {
                settings.hole_picture = a.into();
            }
            if let Some(p) = parts.next() {
                settings.colours = p.into();
            }
            if let Some(t) = parts.next().and_then(|t| serde_json::from_value(serde_json::Value::String(t.into())).ok()) {
                settings.title_size = t;
            }
        }
        theme::set_palette(&settings.colours);
        i18n::set_language(match std::env::var("MORS_LAUNCHER_LANG").as_deref() {
            Ok("ru") => mors_launcher::settings::Language::Ru,
            Ok("en") => mors_launcher::settings::Language::En,
            _ => settings.language,
        });
        let kept_token = keychain::get(&home);
        let token_moved = !settings.gitlab_prompted
            && kept_token.as_deref().is_some_and(|t| !mors_launcher::gitlab::is_token(t));
        let needs_token = kept_token.is_none() || token_moved;
        let focus = cx.focus_handle();
        let mut this = Launcher {
            home,
            settings,
            window: window.window_handle(),
            focus: focus.clone(),
            needs_token,
            token_moved,
            token: Field::new(cx, "glpat-… / gldt-…", true),
            page: Page::Play,
            menu: Menu::None,
            settings_open: false,
            settings_section: 0,
            settings_search: Field::new(cx, "Find a setting", false),
            game_args: Field::new(cx, "For example --server-thread", false),
            proxy: Field::new(cx, "None", false),
            wrapper: Field::new(cx, "None", false),
            env_vars: Field::new(cx, "None", false),
            pre_launch: Field::new(cx, "None", false),
            post_exit: Field::new(cx, "None", false),
            cli_settings: Default::default(),
            game_w: Field::new(cx, "Width", false),
            game_h: Field::new(cx, "Height", false),
            game_size_custom: false,
            busy: false,
            playing: false,
            starting: false,
            pid: None,
            seconds: Vec::new(),
            stopping: false,
            since: None,
            status: String::new(),
            error: None,
            progress: None,
            code: None,
            account: None,
            accounts: Vec::new(),
            heads: HashMap::new(),
            installed: None,
            newest: None,
            releases: Vec::new(),
            release_selected: None,
            kept: Vec::new(),
            version_job: None,
            version_error: None,
            disk: None,
            disk_reading: false,
            disk_job: None,
            disk_error: None,
            instance: None,
            playing_now: None,
            on_smp: None,
            checked: None,
            updating: None,
            waiting: None,
            update_asked: None,
            update_failed: None,
            applying: None,
            removed: Vec::new(),
            played: false,
            checking: false,
            found: None,
            play_tab: PlayTab::Shots,
            shots: Vec::new(),
            thumbs: HashMap::new(),
            shots_shown: 12,
            viewer: None,
            viewer_zoom: 1.,
            viewer_pan: (0., 0.),
            viewer_drag: None,
            holes: play::HOLE_ARTS.iter().map(|a| Arc::new(Image::from_bytes(ImageFormat::Jpeg, a.2.to_vec()))).collect(),
            shot_aspect: 16. / 9.,
            signing: None,
            signing_in: false,
            log: Vec::new(),
            log_level: LogLevel::All,
            log_search: Field::new(cx, "Search the log", false),
            log_follow: true,
            log_scroll: Default::default(),
            nb: Default::default(),
            page_scroll: Default::default(),
            page_pin: None,
            page_rest: Default::default(),
            toast: None,
            own: Default::default(),
            settings_menu: None,
            mods: Default::default(),
            mods_query: Field::new(cx, "Search", false),
            server_name: Field::new(cx, "Name", false),
            server_address: Field::new(cx, "Address, as in the game", false),
            wardrobe: Default::default(),
            profiles: Default::default(),
            ask: None,
        };
        mors_launcher::selfupdate::clean_up(&this.home);
        this.launcher_update_start(used_before);
        let thumbs = this.home.root.join("thumbs");
        cx.background_executor().spawn(async move { game::clean_thumbs(&thumbs) }).detach();
        this.kept = this.home.load().kept.into_iter().map(|k| k.version).collect();
        this.mods.first_party = mors_launcher::first_party::cached(&this.home);
        this.open_from_env();
        if this.mods.find {
            this.mods_search(cx);
        }
        if this.needs_token {
            window.focus(&this.token.focus, cx);
        } else {
            window.focus(&focus, cx);
            this.first_look(cx);
            // Discover's catalogue gets ready meanwhile.
            this.registry_load(cx);
        }
        this.timers(cx);
        this
    }

    /// `MORS_LAUNCHER_PAGE` opens the window on a page or menu, for pictures of it.
    fn open_from_env(&mut self) {
        let Ok(page) = std::env::var("MORS_LAUNCHER_PAGE") else { return };
        match page.as_str() {
            "library" => self.page = Page::Library,
            "discover" => self.page = Page::Discover,
            "discover-modrinth" => {
                self.page = Page::Discover;
                self.mods.horizon = false;
            }
            "discover-shaders" => {
                self.page = Page::Discover;
                self.mods.tab = mods::Tab::Shaders;
            }
            "discover-resource" => {
                self.page = Page::Discover;
                self.mods.tab = mods::Tab::Resource;
            }
            "discover-datapacks" => {
                self.page = Page::Discover;
                self.mods.tab = mods::Tab::Datapacks;
            }
            "library-packs" => {
                self.page = Page::Library;
                self.mods.tab = mods::Tab::Resource;
            }
            "library-shaders" => {
                self.page = Page::Library;
                self.mods.tab = mods::Tab::Shaders;
            }
            "library-worlds" => {
                self.page = Page::Library;
                self.mods.tab = mods::Tab::Worlds;
            }
            "library-servers" => {
                self.page = Page::Library;
                self.mods.tab = mods::Tab::Servers;
            }
            "discover-detail" => {
                self.page = Page::Discover;
                self.mods.open_first = true;
            }
            "viewer" => self.viewer = Some(0),
            "profiles" => self.page = Page::Profiles,
            "wardrobe" => self.page = Page::Wardrobe,
            "shop" => {
                self.page = Page::Wardrobe;
                self.wardrobe.tab = wardrobe::WardrobeTab::Shop;
            }
            "versions" => self.page = Page::Versions,
            "log" => self.play_tab = PlayTab::Log,
            "account" => self.menu = Menu::Account,
            "more" => self.menu = Menu::More,
            "version-menu" => self.menu = Menu::Version,
            "token" => self.needs_token = true,
            s if s.starts_with("settings") => {
                self.settings_open = true;
                self.settings_section = s.strip_prefix("settings-").and_then(|n| n.parse().ok()).unwrap_or(0);
            }
            _ => {}
        }
    }

    /// The quiet checks while the window is open: counts every minute, a new Mors every five.
    fn timers(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            let (now, smp) = cx
                .background_executor()
                .spawn(async { (stats::playing_now(), stats::official_smp()) })
                .await;
            if this
                .update(cx, |this, cx| {
                    this.playing_now = now.or(this.playing_now);
                    this.on_smp = smp.or(this.on_smp);
                    this.refresh_shots();
                    this.make_thumbs(cx);
                    cx.notify();
                })
                .is_err()
            {
                break;
            }
            cx.background_executor().timer(COUNT_EVERY).await;
        })
        .detach();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(CHECK_EVERY).await;
            if this.update(cx, |this, cx| this.check_now(cx)).is_err() {
                break;
            }
        })
        .detach();
        // While the game runs: the log as it grows, and the session clock.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if this
                .update(cx, |this, cx| {
                    // "Nothing new" has been read: the line goes back to when it was checked.
                    if matches!(&this.found, Some((Found::Latest, at)) if at.elapsed() > Duration::from_secs(6)) {
                        this.found = None;
                        cx.notify();
                    }
                    if this.playing || this.toast.is_some() {
                        if this.toast.as_ref().is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(4)) {
                            this.toast = None;
                        }
                        cx.notify();
                    }
                })
                .is_err()
            {
                break;
            }
        })
        .detach();
    }

    /// "Check for updates": the same question, with the wait and the answer shown where the
    /// button is (`check_view`).
    pub fn check_by_hand(&mut self, cx: &mut Context<Self>) {
        if self.needs_token || self.checking {
            return;
        }
        self.checking = true;
        self.found = None;
        self.update_failed = None;
        self.launcher_retry_download();
        let (tx, rx) = async_channel::unbounded();
        let home = self.home.clone();
        std::thread::spawn(move || flow::check(&home, &tx));
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let mut events = Vec::new();
            let result = loop {
                match rx.recv().await {
                    Ok(Event::Done(result)) => break result,
                    Ok(event) => events.push(event),
                    Err(_) => break Err("The check stopped without an answer.".to_owned()),
                }
            };
            cx.background_executor().timer(CHECK_SHOWN.saturating_sub(started.elapsed())).await;
            let _ = this.update(cx, |this, cx| {
                for event in events {
                    this.apply(event, cx);
                }
                this.checking = false;
                let found = match result {
                    Err(e) => Found::Failed(tr(&e).into_owned()),
                    Ok(()) => {
                        this.checked = Some(Instant::now());
                        let mors = match &this.newest {
                            Some((v, false)) => Some(v.clone()),
                            _ => None,
                        };
                        match (mors, this.newer_launcher()) {
                            (None, None) => Found::Latest,
                            (mors, launcher) => Found::New { mors, launcher },
                        }
                    }
                };
                if let Found::New { mors: Some(v), .. } = &found {
                    // The new one opens, its notes and Install at hand.
                    this.release_selected = Some(format!("mors-v{v}"));
                }
                let answered = !matches!(found, Found::Failed(_));
                this.found = Some((found, Instant::now()));
                if answered {
                    this.after_check(cx);
                }
                cx.notify();
            });
        })
        .detach();
        self.profiles_sync(cx);
        cx.notify();
    }

    /// Asks GitHub for a new Mors now, without a word (the window's own check).
    pub fn check_now(&mut self, cx: &mut Context<Self>) {
        // While the game runs too: a new release can come down beside it.
        if self.needs_token || (self.busy && !self.playing) {
            return;
        }
        self.update_failed = None;
        self.launcher_retry_download();
        self.quiet(cx, flow::check);
        self.profiles_sync(cx);
    }

    pub fn refresh_shots(&mut self) {
        if let Some(i) = &self.instance {
            self.shots = game::screenshots(&i.home);
            if let Some(a) = self.shots.first().and_then(|s| game::aspect(&s.path)) {
                self.shot_aspect = a.clamp(1., 3.5);
            }
        }
    }

    /// Small copies of the screenshots the grid shows, made in the background.
    pub fn make_thumbs(&mut self, cx: &mut Context<Self>) {
        let todo: Vec<game::Shot> =
            self.shots.iter().take(self.shots_shown + 6).filter(|s| !self.thumbs.contains_key(&s.path)).cloned().collect();
        if todo.is_empty() {
            return;
        }
        let cache = self.home.root.join("thumbs");
        cx.spawn(async move |this, cx| {
            for shot in todo {
                let cache = cache.clone();
                let path = shot.path.clone();
                let made = cx.background_executor().spawn(async move { game::thumb(&cache, &shot) }).await;
                if let Some(t) = made {
                    if this
                        .update(cx, |this, cx| {
                            this.thumbs.insert(path, t);
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }
        })
        .detach();
    }

    /// What this computer knows, then GitHub's answer beside it: Play never waits for the
    /// network.
    fn first_look(&mut self, cx: &mut Context<Self>) {
        self.start(cx, flow::look);
        self.quiet(cx, flow::check);
    }

    /// Runs `step` on a worker thread and shows what it reports; one at a time.
    pub fn start(&mut self, cx: &mut Context<Self>, step: impl FnOnce(&Home, &flow::Tx) + Send + 'static) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        self.version_error = None;
        self.disk_error = None;
        self.progress = None;
        self.run(cx, step, true);
    }

    /// Runs `step` beside whatever runs: its failures become a toast, not the error line.
    pub fn quiet(&mut self, cx: &mut Context<Self>, step: impl FnOnce(&Home, &flow::Tx) + Send + 'static) {
        self.run(cx, step, false);
    }

    fn run(&mut self, cx: &mut Context<Self>, step: impl FnOnce(&Home, &flow::Tx) + Send + 'static, main: bool) {
        let (tx, rx) = async_channel::unbounded();
        let home = self.home.clone();
        std::thread::spawn(move || step(&home, &tx));
        cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let done = matches!(event, Event::Done(_));
                let alive = this
                    .update(cx, |this, cx| {
                        match event {
                            Event::Done(result) if !main => {
                                if result.is_ok() {
                                    this.checked = Some(Instant::now());
                                }
                                if let Err(e) = result {
                                    if !e.contains("No access token") {
                                        this.toast(e);
                                    }
                                }
                                this.after_check(cx);
                            }
                            // The status line is the main step's.
                            Event::Status(_) if !main => {}
                            event => this.apply(event, cx),
                        }
                        cx.notify();
                    })
                    .is_ok();
                if !alive || done {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// The newest release, when it is not on the computer while some version is.
    pub fn pending(&self) -> Option<&str> {
        match &self.newest {
            Some((v, false)) if self.installed.is_some() => Some(v),
            _ => None,
        }
    }

    fn situation(&self) -> update::Situation<'_> {
        let pending = self.pending();
        update::Situation {
            pending,
            auto: self.settings.auto_install,
            removed: pending.is_some_and(|v| self.removed.iter().any(|r| r == v)),
            asked: pending.is_some() && self.update_asked.as_deref() == pending,
            waiting: self.waiting.as_deref(),
            downloading: self.updating.is_some(),
            failed: self.update_failed.is_some(),
            idle: !self.busy && !self.playing,
        }
    }

    /// Whether the Play button offers the update instead of doing it: installing by itself is
    /// off and the player hasn't asked yet.
    pub fn offers_update(&self) -> bool {
        let s = self.situation();
        s.pending.is_some() && !s.auto && !s.asked && !s.removed && !s.downloading
    }

    /// Something about versions the player hasn't seen: the dot on the Versions page's name.
    fn version_news(&self) -> bool {
        let s = self.situation();
        (s.pending.is_some() && !s.removed) || self.settings.updated_to.is_some()
    }

    /// The Update button, and "Try again" after a failure.
    pub fn ask_update(&mut self, cx: &mut Context<Self>) {
        self.update_asked = self.pending().map(str::to_owned);
        self.update_failed = None;
        self.after_check(cx);
        cx.notify();
    }

    /// Opens a version's notes.
    pub fn open_notes(&mut self, version: &str) {
        self.release_selected = Some(format!("mors-v{version}"));
        self.set_page(Page::Versions);
    }

    /// The notes of the version an update brought are on the screen: the news is read.
    pub fn read_notes(&mut self, tag: &str) {
        if self.settings.updated_to.as_ref().is_some_and(|v| tag == format!("mors-v{v}")) {
            self.settings.updated_to = None;
            self.save_settings();
        }
    }

    /// After anything that may change what is out or what is installed: takes the newer
    /// release's next step, if it is time for one.
    pub fn after_check(&mut self, cx: &mut Context<Self>) {
        if !self.busy {
            self.reread_installed();
        }
        // Nothing is known before the first answer: a download that waits stays.
        if self.newest.is_none() {
            return;
        }
        let area = update::Area::background(&self.home);
        if self.updating.is_none() {
            self.waiting = update::staged(&area).map(|s| s.manifest.version);
        }
        if self.situation().stale() {
            self.waiting = None;
            let home = self.home.clone();
            // It is moved aside at once, so a new download may start beside the erasing.
            std::thread::spawn(move || disk::delete(&home, &update::Area::background(&home).dir));
        }
        match self.situation().next() {
            update::Next::Nothing => {}
            // Not while the player's own install of it runs.
            update::Next::Download => {
                let by_hand = self.busy && self.version_job.as_ref().is_some_and(|(v, _)| Some(v.as_str()) == self.pending());
                if !by_hand {
                    self.start_update(cx);
                }
            }
            update::Next::Apply => {
                // A game started from outside this window waits too.
                if !disk::game_running(&self.home) {
                    self.applying = self.waiting.clone();
                    // Not `start`: what the last step said (the game's error) stays on screen.
                    self.busy = true;
                    self.run(cx, flow::apply_update, true);
                }
            }
        }
    }

    /// Downloads the pending release on its own thread; Play stays as it is.
    fn start_update(&mut self, cx: &mut Context<Self>) {
        let Some(version) = self.pending().map(str::to_owned) else { return };
        self.updating = Some(Updating { version: version.clone(), done: 0, total: 0, unpacking: false });
        let (tx, rx) = async_channel::unbounded();
        let home = self.home.clone();
        std::thread::spawn(move || flow::download_update(&home, &tx));
        cx.spawn(async move |this, cx| {
            loop {
                let event = rx.recv().await.unwrap_or_else(|_| Event::Done(Err("The download stopped without an answer.".into())));
                let done = matches!(event, Event::Done(_));
                let alive = this.update(cx, |this, cx| {
                    match event {
                        Event::Progress(_, so_far, total) => {
                            if let Some(u) = &mut this.updating {
                                (u.done, u.total) = (so_far, total);
                            }
                        }
                        // The status line is the main step's.
                        Event::Status(s) => {
                            if let Some(u) = &mut this.updating {
                                u.unpacking = s.starts_with("Unpacking");
                            }
                        }
                        Event::Done(result) => {
                            this.updating = None;
                            match result {
                                Ok(()) => this.after_check(cx),
                                Err(e) => this.update_failed = Some((version.clone(), tr(&e).into_owned())),
                            }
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

    /// What is installed, as the disk bears it out now (files may have left it by another way).
    /// Not while a step runs: it writes the same state.
    pub fn reread_installed(&mut self) {
        let state = self.home.reconcile();
        self.installed = state.client.map(|c| c.version);
        self.kept = state.kept.into_iter().map(|k| k.version).collect();
        self.removed = state.removed;
        if let Some((newest, installed)) = &mut self.newest {
            if self.installed.as_ref() != Some(newest) && !self.kept.contains(newest) {
                *installed = false;
            }
        }
    }

    /// A step ended: its error goes where the player started it, not only to the Play page.
    fn finish(&mut self, result: Result<(), String>) {
        if let Some(version) = self.applying.take() {
            match result {
                Ok(()) => {
                    self.update_asked = None;
                    self.settings.updated_to = Some(version);
                    self.save_settings();
                }
                Err(e) => self.update_failed = Some((version, tr(&e).into_owned())),
            }
            return;
        }
        let version = self.version_job.take();
        let clearing = self.disk_job.take();
        if clearing.is_some() {
            self.disk = None;
        }
        let error = match result {
            Ok(()) => {
                if clearing.is_some() {
                    self.toast(tr("Cleared.").into_owned());
                } else if let Some((v, "Removing…")) = version {
                    self.toast(trf("Mors {version} is removed.", &[("version", &v)]));
                }
                return;
            }
            Err(_) if self.stopping => return,
            Err(e) => tr(&e).into_owned(),
        };
        let on_play = self.page == Page::Play && !self.settings_open;
        if clearing.is_some() {
            if !self.settings_open {
                self.toast(error.clone());
            }
            self.disk_error = Some(error);
        } else if let Some((v, _)) = version {
            if on_play {
                self.error = Some(error.clone());
            } else if self.page != Page::Versions || self.settings_open {
                self.toast(error.clone());
            }
            self.version_error = Some((v, error));
        } else {
            // The token screen shows it itself. A sign-in may have been asked for far from the
            // line under Play: its failure also comes up over the page.
            if (!on_play || self.signing_in) && !self.needs_token {
                self.toast(error.clone());
            }
            self.error = Some(error);
        }
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Log(line) => {
                self.log.push(line);
                let extra = self.log.len().saturating_sub(5000);
                self.log.drain(..extra);
            }
            Event::Status(s) => self.status = s,
            Event::Progress(what, done, total) => self.progress = Some((what, done, total)),
            Event::Code(link, code) => {
                // What came down for the sign-in is down: no bar left standing.
                self.progress = None;
                self.code = Some((link, code));
            }
            Event::SignInPid(pid) => self.signing = pid,
            Event::Account(a) => {
                self.account = a;
                self.code = None;
            }
            Event::Accounts(list) => {
                self.load_heads(&list, cx);
                self.accounts = list;
                // The Wardrobe gets ready in the background, so its page opens at once.
                let uuid = self.current_account().map(|a| a.uuid.clone());
                if uuid.is_some() && self.wardrobe.for_uuid != uuid && !self.wardrobe.loading {
                    self.wardrobe_load(cx);
                }
            }
            Event::Instance(i) => {
                let first = self.instance.is_none();
                self.instance = Some(i);
                self.refresh_shots();
                self.make_thumbs(cx);
                if first {
                    self.profiles_reload();
                    self.profiles_sync(cx);
                }
                if first && self.log.is_empty() {
                    if let Some(i) = &self.instance {
                        self.log = game::read_log(&i.home, 5000);
                    }
                }
            }
            Event::Release { version, installed } => self.newest = Some((version, installed)),
            Event::Releases(list) => self.releases = list,
            Event::Launcher(offer) => self.launcher_offer(offer, cx),
            Event::FirstPartyMods { index, updated } => {
                self.mods.first_party = index;
                if !updated.is_empty() {
                    self.toast(trf(
                        "Updated {mods}. Press Build and play to add the update to the game.",
                        &[("mods", &updated.join(", "))],
                    ));
                }
                self.mods_reload(cx);
            }
            Event::Installed(v) => {
                self.installed = v;
                self.kept = self.home.load().kept.into_iter().map(|k| k.version).collect();
                self.mods_reload(cx);
            }
            Event::Pid(pid) => self.pid = pid,
            Event::Second(pid, on) => {
                self.seconds.retain(|p| *p != pid);
                if on {
                    self.seconds.push(pid);
                }
            }
            Event::Playing(p) => {
                self.played |= p;
                self.playing = p;
                self.starting = false;
                self.since = p.then(Instant::now);
                if p {
                    self.log.clear();
                }
                self.window_while_playing(p, cx);
            }
            Event::Done(result) => {
                self.busy = false;
                self.starting = false;
                self.progress = None;
                self.code = None;
                self.signing = None;
                self.status.clear();
                self.reread_installed();
                if result.is_ok() && self.needs_token {
                    self.needs_token = false;
                    self.token_moved = false;
                    self.token.text.clear();
                }
                self.finish(result);
                self.signing_in = false;
                self.stopping = false;
                // At once, not at the next five minutes: a download that waited for the game
                // goes in, and one the first look found starts.
                self.after_check(cx);
                if std::mem::take(&mut self.played) {
                    self.check_now(cx);
                }
            }
        }
    }

    /// What the window does when the game starts and ends (Settings → Game).
    fn window_while_playing(&mut self, playing: bool, cx: &mut Context<Self>) {
        let handle = self.window;
        let mode = self.settings.while_playing;
        cx.defer(move |cx| {
            if playing {
                match mode {
                    WhilePlaying::Minimize => {
                        let _ = handle.update(cx, |_, window, _| window.minimize_window());
                    }
                    WhilePlaying::Hide => cx.hide(),
                    WhilePlaying::Stay => {}
                }
            } else if mode != WhilePlaying::Stay {
                cx.activate(true);
                let _ = handle.update(cx, |_, window, _| window.activate_window());
            }
        });
    }

    fn load_heads(&mut self, list: &[Account], cx: &mut Context<Self>) {
        let cache = self.home.root.join("heads");
        for a in list {
            if self.heads.contains_key(&a.uuid) {
                continue;
            }
            let (uuid, cache) = (a.uuid.clone(), cache.clone());
            cx.spawn(async move |this, cx| {
                let bytes = cx.background_executor().spawn({
                    let uuid = uuid.clone();
                    async move { game::head(&cache, &uuid) }
                }).await;
                if let Some(bytes) = bytes {
                    let _ = this.update(cx, |this, cx| {
                        this.heads.insert(uuid, Arc::new(Image::from_bytes(ImageFormat::Png, bytes)));
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    pub fn save_settings(&mut self) {
        if let Err(e) = self.settings.save(&self.home) {
            self.toast(e);
        }
    }

    pub fn set_page(&mut self, page: Page) {
        if !self.busy {
            self.reread_installed();
        }
        self.page = page;
        self.menu = Menu::None;
        self.viewer = None;
        if page == Page::Versions {
            let shown = self.release_selected.clone().or_else(|| self.releases.first().map(|r| r.tag_name.clone()));
            if let Some(tag) = shown {
                self.read_notes(&tag);
            }
        }
    }

    pub fn close_top(&mut self) -> bool {
        if self.ask.is_some() {
            self.ask = None;
        } else if self.own.sheet.is_some() {
            self.own.sheet = None;
        } else if self.viewer.is_some() {
            self.viewer = None;
        } else if self.code.is_some() {
            self.cancel_sign_in();
        } else if self.mods.detail.is_some() {
            self.mods.detail = None;
        } else if self.profiles.menu.is_some() {
            self.profiles.menu = None;
        } else if self.profiles.viewing.is_some() {
            self.profiles.viewing = None;
        } else if self.settings_menu.is_some() {
            self.settings_menu = None;
        } else if self.mods.menu.is_some() || self.mods.drop.is_some() || self.mods.mors_menu {
            self.mods.menu = None;
            self.mods.drop = None;
            self.mods.mors_menu = false;
        } else if self.menu != Menu::None {
            self.menu = Menu::None;
        } else if self.settings_open {
            self.settings_open = false;
        } else if self.page != Page::Play {
            self.page = Page::Play;
        } else {
            return false;
        }
        true
    }

    pub fn ask_sign_out(&mut self, uuid: String, name: &str) {
        self.ask = Some(Ask::new(
            "Remove the account {name}?",
            name,
            "The launcher signs it out and forgets it. Your cosmetics and the game's worlds stay; sign in again any time.",
            "Remove",
            move |this, cx| {
                let u = uuid.clone();
                this.quiet(cx, move |h, tx| flow::account_do(h, tx, "sign-out", &u));
            },
        ));
    }

    pub fn answer_yes(&mut self, cx: &mut Context<Self>) {
        if let Some(a) = self.ask.take() {
            (a.act)(self, cx);
            cx.notify();
        }
    }

    /// The question's sheet: Cancel (or Esc, or a click beside it) and the action (or Enter).
    fn ask_sheet(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let a = self.ask.as_ref()?;
        Some(
            div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(
                sheet(440.)
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| cx.stop_propagation())
                    .child(text(17., INK).font_weight(FontWeight::SEMIBOLD).child(a.title.clone()))
                    .when(!a.note.is_empty(), |d| d.child(text(13., DIM).line_height(px(19.)).child(a.note.clone())))
                    .child(
                        div()
                            .pt(px(10.))
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(button("ask-no", t("Cancel")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.ask = None;
                                cx.notify();
                            })))
                            .child(
                                button("ask-yes", a.yes.clone())
                                    .bg(rgb(if a.calm { ACCENT } else { BAD }))
                                    .text_color(rgb(if a.calm { ON_ACCENT } else { 0x1a0605 }))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .hover(|s| s.opacity(0.88))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.answer_yes(cx))),
                            ),
                    ),
            ),
        )
    }

    pub fn current_account(&self) -> Option<&Account> {
        self.accounts.iter().find(|a| a.selected).or(self.accounts.first())
    }

    pub fn head(&self, uuid: &str, size: f32) -> gpui::AnyElement {
        match self.heads.get(uuid) {
            Some(image) => img(image.clone()).size(px(size)).rounded(px(size * 0.22)).flex_none().into_any_element(),
            None => div().size(px(size)).rounded(px(size * 0.22)).bg(rgb(S3())).flex_none().into_any_element(),
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let cmd = k.modifiers.platform || k.modifiers.control;
        if self.ask.is_some() && k.key == "enter" {
            self.answer_yes(cx);
            return;
        }
        match k.key.as_str() {
            "escape" => {
                if self.close_top() {
                    window.focus(&self.focus, cx);
                    cx.notify();
                }
            }
            "," if cmd => {
                self.settings_open = !self.settings_open;
                cx.notify();
            }
            "l" if cmd => {
                self.set_page(Page::Play);
                self.play_tab = PlayTab::Log;
                cx.notify();
            }
            n if cmd && n.len() == 1 && ("1"..="6").contains(&n) => {
                let i = n.parse::<usize>().unwrap() - 1;
                self.set_page(Page::ALL[i]);
                cx.notify();
            }
            "left" if self.viewer.is_some() => {
                self.viewer_zoom = 1.;
                self.viewer_pan = (0., 0.);
                self.viewer = self.viewer.map(|i| i.saturating_sub(1));
                cx.notify();
            }
            "right" if self.viewer.is_some() => {
                self.viewer_zoom = 1.;
                self.viewer_pan = (0., 0.);
                self.viewer = self.viewer.map(|i| (i + 1).min(self.shots.len().saturating_sub(1)));
                cx.notify();
            }
            "space" if self.viewer.is_some() => {
                self.viewer_zoom = if self.viewer_zoom > 1.01 { 1. } else { 2. };
                self.viewer_pan = (0., 0.);
                cx.notify();
            }
            "f" if self.viewer.is_some() && !cmd => window.toggle_fullscreen(),
            "enter" if !self.settings_open && self.menu == Menu::None && self.page == Page::Play => {
                self.press_primary(cx);
            }
            _ => {}
        }
    }

    // ---------- the frame ----------

    /// The window's own bar: the window buttons, then the account and Settings on the right. Dragging
    /// it moves the window.
    fn title_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let account = self.current_account().cloned();
        let chip = div()
            .id("account-chip")
            .flex()
            .items_center()
            .gap(px(9.))
            .pl(px(4.))
            .pr(px(9.))
            .py(px(3.))
            .rounded(px(9.))
            .cursor_pointer()
            .when(self.menu == Menu::Account, |d| d.bg(rgb(S2())))
            .hover(|s| s.bg(rgb(S2())))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.menu = if this.menu == Menu::Account { Menu::None } else { Menu::Account };
                cx.notify();
            }));
        let chip = match &account {
            Some(a) => chip
                .child(self.head(&a.uuid, 24.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(text(12.5, INK).font_weight(FontWeight::MEDIUM).line_height(px(15.)).child(a.name.clone()))
                        .child(text(10.5, if a.expired() { ACCENT } else { DIM }).line_height(px(13.)).child(if a.expired() {
                            t("Sign in again")
                        } else {
                            "Microsoft".into()
                        })),
                )
                .child(icon("chevron-down", 11., FAINT)),
            None => chip.child(icon("user", 15., DIM)).child(text(12.5, DIM).font_weight(FontWeight::MEDIUM).child(if self.signing_in {
                t("Signing in…")
            } else {
                t("Sign in")
            })),
        };
        let full = window.is_fullscreen();
        div()
            .id("title-bar")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TITLE_H))
            .bg(rgb(CHROME()))
            .flex()
            .items_center()
            .pl(px(if cfg!(target_os = "macos") && !full { 88. } else { 16. }))
            .pr(px(14. + window_buttons_width(window)))
            .on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, window, _| {
                if ev.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
            // Windows moves the window itself, by the parts marked for it (`start_window_move` does
            // nothing there); what is pressed beside them covers them.
            .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
            .child(chip.occlude())
            .child(
                tip(
                    div()
                        .id("settings-gear")
                        .ml(px(4.))
                        .size(px(30.))
                        .rounded(px(8.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .occlude()
                        .when(self.settings_open, |d| d.bg(rgb(S2())))
                        .hover(|s| s.bg(rgb(S2())))
                        .child(icon("gear", 17., if self.settings_open { INK } else { DIM }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.settings_open = !this.settings_open;
                            this.menu = Menu::None;
                            cx.notify();
                        })),
                    t("Settings · ⌘,"),
                ),
            )
    }

    /// The pages, on the left: an icon and a name each.
    fn side_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let news = self.version_news();
        let items = Page::ALL
            .iter()
            .enumerate()
            .map(|(n, &p)| {
                let on = self.page == p && !self.settings_open;
                let group = SharedString::from(format!("side-{p:?}"));
                tip(
                    div()
                        .id(gpui::ElementId::Name(format!("page-{p:?}").into()))
                        .group(group.clone())
                        .h(px(38.))
                        .px(px(12.))
                        .rounded(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .cursor_pointer()
                        .when(on, |d| d.bg(rgb(S2())))
                        .hover(|s| s.bg(rgb(S2())))
                        .child(icon(p.icon(), 17., if on { ACCENT } else { DIM }).group_hover(group.clone(), |s| s.text_color(rgb(if on { ACCENT } else { INK }))))
                        .child(
                            text(13.5, if on { INK } else { DIM })
                                .font_weight(FontWeight::MEDIUM)
                                .group_hover(group, |s| s.text_color(rgb(INK)))
                                .child(t(p.label())),
                        )
                        .when(news && !on && p == Page::Versions, |d| {
                            d.child(div().flex_1()).child(div().size(px(7.)).flex_none().rounded_full().bg(rgb(ACCENT)))
                        })
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.settings_open = false;
                            this.set_page(p);
                            cx.notify();
                        })),
                    format!("⌘{}", n + 1),
                )
            })
            .collect::<Vec<_>>();
        div()
            .absolute()
            .top(px(TITLE_H))
            .left_0()
            .bottom_0()
            .w(px(SIDE_W))
            .bg(rgb(CHROME()))
            .px(px(10.))
            .pt(px(8.))
            .pb(px(14.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(items)
            .child(div().flex_1())
            .children(self.launcher_card(cx))
            .children(self.horizon_live(cx))
    }

    /// Who plays Horizon now, at the bottom of the pages' column.
    fn horizon_live(&mut self, _cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let now = self.playing_now?;
        let smp = self.on_smp;
        Some(tip(
            div()
                .id("horizon-live")
                .px(px(12.))
                .py(px(8.))
                .rounded(px(10.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(S1())))
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().size(px(7.)).rounded_full().bg(rgb(GOOD)))
                        .child(text(12.5, INK).font_weight(FontWeight::MEDIUM).child(i18n::trf("{n} in Horizon", &[("n", &stats::thousands(now))]))),
                )
                .when_some(smp, |d, n| d.child(text(11.5, DIM).pl(px(15.)).child(i18n::trf("{n} on Horizon SMP", &[("n", &stats::thousands(n))]))))
                .on_click(|_: &ClickEvent, _, cx| cx.open_url(STATS_LINK)),
            t("Playing right now, by Horizon's own count. Opens its statistics."),
        ))
    }

    fn account_menu(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.accounts.clone().into_iter().map(|a| {
            let (uuid, out, name) = (a.uuid.clone(), a.uuid.clone(), a.name.clone());
            let expired = a.expired();
            menu_item(format!("acc-{}", a.uuid))
                .when(a.selected, |d| d.bg(rgb(S2())))
                .child(self.head(&a.uuid, 30.))
                .child(two_lines(
                    a.name.clone(),
                    Some(if expired { t("Microsoft · session ended") } else { "Microsoft".into() }),
                ))
                .child(div().flex_1())
                .when(a.selected && !expired, |d| d.child(icon("check", 15., ACCENT)))
                .when(expired, |d| d.child(text(12., ACCENT).child(t("Sign in"))))
                .child(
                    tip(
                        div()
                            .id(gpui::ElementId::Name(format!("acc-out-{}", a.uuid).into()))
                            .size(px(26.))
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(rgb(S3())))
                            .child(icon("log-out", 14., FAINT))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                cx.stop_propagation();
                                this.menu = Menu::None;
                                this.ask_sign_out(out.clone(), &name);
                                cx.notify();
                            })),
                        t("Remove the account"),
                    ),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let uuid = uuid.clone();
                    this.menu = Menu::None;
                    if expired {
                        this.start(cx, move |h, tx| flow::account_do(h, tx, "refresh", &uuid));
                    } else {
                        this.quiet(cx, move |h, tx| flow::account_do(h, tx, "select", &uuid));
                    }
                }))
        }).collect::<Vec<_>>();
        menu(310.)
            .children(rows)
            .when(!self.accounts.is_empty(), |d| d.child(div().h(px(4.))))
            .child(
                menu_item("acc-add")
                    .child(div().size(px(30.)).rounded(px(7.)).bg(rgb(S2())).flex().items_center().justify_center().child(icon("plus", 15., INK)))
                    .child(t("Add an account"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.menu = Menu::None;
                        this.sign_in(cx);
                    })),
            )
            .child(
                menu_item("acc-manage")
                    .text_color(rgb(DIM))
                    .child(div().size(px(30.)).flex().items_center().justify_center().child(icon("gear", 15., DIM)))
                    .child(t("Manage accounts"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.menu = Menu::None;
                        this.settings_open = true;
                        this.settings_section = settings::ACCOUNTS;
                        cx.notify();
                    })),
            )
    }

    /// Signs a Microsoft account in, from whichever button: with nothing installed yet, the program
    /// that does it comes first.
    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            self.toast(tr("Wait until the game and the launcher's work are done.").into_owned());
            return;
        }
        self.signing_in = true;
        self.start(cx, flow::sign_in);
    }

    /// Stops a sign-in that waits for the browser.
    pub fn cancel_sign_in(&mut self) {
        if let Some(pid) = self.signing.take() {
            mors_launcher::cli::stop_one(pid);
        }
        self.code = None;
        self.stopping = true;
    }

    /// The Microsoft code while a sign-in waits.
    fn sign_in_sheet(&mut self, link: String, code: String, cx: &mut Context<Self>) -> impl IntoElement {
        let open = link.clone();
        let copy = code.clone();
        sheet(420.)
            .relative()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                tip(icon_button("sign-close", "x", 30.), t("Cancel · Esc"))
                    .absolute()
                    .top(px(14.))
                    .right(px(14.))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.cancel_sign_in();
                        cx.notify();
                    })),
            )
            .child(text(17., INK).font_weight(FontWeight::SEMIBOLD).child(t("Sign in with Microsoft")))
            .child(text(13., DIM).child(i18n::trf(
                "Open {link} and enter this code. This closes by itself once you're in.",
                &[("link", &link)],
            )))
            .child(
                div()
                    .py(px(16.))
                    .rounded(px(10.))
                    .bg(rgb(BG()))
                    .flex()
                    .justify_center()
                    .font_family(MONO)
                    .text_size(px(30.))
                    .text_color(rgb(INK))
                    .child(code),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        primary("open-link", t("Copy and open"))
                            .h(px(38.))
                            .min_w(px(0.))
                            .text_size(px(13.))
                            .on_click(move |_: &ClickEvent, _, cx: &mut App| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()));
                                cx.open_url(&open);
                            }),
                    )
                    .child(button("sign-cancel", t("Cancel")).h(px(38.)).py(px(0.)).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.cancel_sign_in();
                        cx.notify();
                    }))),
            )
    }

    fn token_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(0.))
            .child(div().mb(px(44.)).child(logo(52.)))
            .child(
                div()
                    .w(px(320.))
                    .child(
                        self.token
                            .view("token-field", window, None)
                            .h(px(44.))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                window.focus(&this.token.focus, cx);
                                cx.notify();
                            }))
                            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                                let key = this.token.key(ev, cx);
                                if let Key::Enter | Key::Changed = key {
                                    cx.stop_propagation();
                                }
                                if matches!(key, Key::Enter) || (whole_token(&this.token.text) && ev.keystroke.key != "backspace") {
                                    this.save_token(cx);
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(
                text(12.5, DIM)
                    .mt(px(14.))
                    .max_w(px(360.))
                    .text_center()
                    .child(if self.token_moved {
                        t("Mors moved to GitLab: new releases come only from there. Enter a GitLab token that can read fosoaq/mors.")
                    } else {
                        t("While Mors is in a private repository, it needs a token that can read fosoaq/mors: GitLab's (glpat-… or gldt-…) or GitHub's.")
                    }),
            )
            .child(link("make-token", t("How to make one")).text_color(rgb(ACCENT)).on_click(
                |_: &ClickEvent, _, cx: &mut App| cx.open_url(TOKEN_LINK),
            ))
            .when(self.token_moved && !self.busy, |d| {
                d.child(link("token-later", t("Not now, keep the GitHub token")).mt(px(6.)).on_click(cx.listener(
                    |this, _: &ClickEvent, window, cx| {
                        this.needs_token = false;
                        this.token_moved = false;
                        this.settings.gitlab_prompted = true;
                        this.save_settings();
                        this.error = None;
                        window.focus(&this.focus, cx);
                        this.first_look(cx);
                        this.registry_load(cx);
                        cx.notify();
                    },
                )))
            })
            .when(!self.token_moved && !self.busy && keychain::get(&self.home).is_some(), |d| {
                d.child(link("token-cancel", t("Cancel")).mt(px(6.)).on_click(cx.listener(
                    |this, _: &ClickEvent, window, cx| {
                        this.needs_token = false;
                        this.token.text.clear();
                        this.error = None;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    },
                )))
            })
            .when(self.busy, |d| d.child(text(12.5, DIM).mt(px(8.)).child(t("Checking…"))))
            .when_some(self.error.clone(), |d, e| d.child(text(12.5, BAD).mt(px(8.)).max_w(px(420.)).text_center().child(e)))
    }

    fn save_token(&mut self, cx: &mut Context<Self>) {
        let token = self.token.text.trim().to_owned();
        if token.is_empty() || self.busy {
            return;
        }
        self.start(cx, move |home, tx| {
            flow::save_token(home, &token, tx);
        });
        // After the token is in, the first look.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(300)).await;
            let Ok(ready) = this.update(cx, |this, cx| {
                if !this.busy && !this.needs_token {
                    this.first_look(cx);
                    this.registry_load(cx);
                    return true;
                }
                !this.busy && this.error.is_some()
            }) else {
                break;
            };
            if ready {
                break;
            }
        })
        .detach();
    }

    fn toast_view(&self) -> Option<impl IntoElement> {
        let (text_, _) = self.toast.as_ref()?;
        Some(
            div()
                .absolute()
                .bottom(px(20.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .max_w(px(560.))
                        .px(px(16.))
                        .py(px(10.))
                        .rounded(px(10.))
                        .bg(rgb(S2()))
                        .shadow_lg()
                        .text_size(px(13.))
                        .text_color(rgb(INK))
                        .child(text_.clone()),
                ),
        )
    }
}

/// A page's lists no wider than the eye follows (a row's name and its button stay near each
/// other full screen); the window's middle holds them. The Play page's screenshots take it all.
const PAGE_MAX_W: f32 = 1640.;

fn column(page: gpui::AnyElement) -> gpui::AnyElement {
    div().size_full().flex().justify_center().child(div().h_full().w_full().max_w(px(PAGE_MAX_W)).child(page)).into_any_element()
}

/// A sheet in the middle of the window.
pub fn sheet(width: f32) -> gpui::Div {
    div()
        .w(px(width))
        .p(px(26.))
        .rounded(px(16.))
        .bg(rgb(S1()))
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(12.))
}

/// Windows draws no buttons on a window with our own bar: the launcher does. (Pictures made on
/// another system can show them: MORS_LAUNCHER_WINDOW_BUTTONS.)
fn own_window_buttons(window: &Window) -> bool {
    let wanted = cfg!(windows) || (cfg!(feature = "shot") && std::env::var_os("MORS_LAUNCHER_WINDOW_BUTTONS").is_some());
    wanted && !window.is_fullscreen()
}

const WINDOW_BUTTON_W: f32 = 46.;

/// The room the window buttons take at the top right.
pub(crate) fn window_buttons_width(window: &Window) -> f32 {
    if own_window_buttons(window) {
        3. * WINDOW_BUTTON_W
    } else {
        0.
    }
}

/// Minimize, maximize and close. Windows itself does what they say: each is only marked as that part
/// of the window.
fn window_buttons(window: &Window) -> Option<gpui::Div> {
    if !own_window_buttons(window) {
        return None;
    }
    let button = |id: &'static str, name: &'static str, size: f32, area: WindowControlArea, hover: u32| {
        div()
            .id(id)
            .w(px(WINDOW_BUTTON_W))
            .h(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .window_control_area(area)
            .hover(move |s| s.bg(rgb(hover)))
            .child(icon(name, size, INK))
    };
    Some(
        div()
            .absolute()
            .top_0()
            .right_0()
            .flex()
            .child(button("window-min", "minus", 15., WindowControlArea::Min, S2()))
            .child(button("window-max", if window.is_maximized() { "copy" } else { "square" }, 12., WindowControlArea::Max, S2()))
            // Windows' own red for close.
            .child(button("window-close", "x", 15., WindowControlArea::Close, 0xc42b1c)),
    )
}

/// Everything under an open menu or sheet: a click on it closes the top one.
fn scrim(id: &'static str, dark: bool, cx: &mut Context<Launcher>) -> impl IntoElement {
    div()
        .id(id)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .when(dark, |d| d.bg(dim_rgba(0x000000, 0xb8)))
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.close_top();
                cx.notify();
            }),
        )
}

impl Render for Launcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .id("root")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            // A click anywhere takes the caret out of a field; a field's own click puts it back.
            .capture_any_mouse_down(cx.listener(|this, _: &MouseDownEvent, window, cx| {
                window.focus(&this.focus, cx);
                cx.notify();
            }))
            .size_full()
            .relative()
            .bg(rgb(BG()))
            .text_color(rgb(INK))
            .font_family(UI)
            .text_size(px(13.));
        if self.needs_token {
            // No bar on this screen: its top still moves the window.
            let top = div()
                .id("token-top")
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(TITLE_H))
                .window_control_area(WindowControlArea::Drag)
                .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move());
            return root.child(self.token_screen(window, cx)).child(top).children(window_buttons(window));
        }
        let page = div()
            .absolute()
            .top(px(TITLE_H))
            .left(px(SIDE_W))
            .right_0()
            .bottom_0()
            .bg(rgb(BG()))
            .rounded_tl(px(14.))
            .overflow_hidden()
            .child(match self.page {
                Page::Play => self.play_page(window, cx).into_any_element(),
                Page::Versions => column(self.versions_page(cx).into_any_element()),
                Page::Library | Page::Discover => column(self.mods_page(window, cx).into_any_element()),
                Page::Profiles => column(self.profiles_page(window, cx).into_any_element()),
                Page::Wardrobe => column(self.wardrobe_page(window, cx).into_any_element()),
            });
        let mut root = root.bg(rgb(CHROME())).child(self.side_bar(cx)).child(page).child(self.title_bar(window, cx));
        if self.menu != Menu::None {
            root = root.child(scrim("menu-scrim", false, cx));
        }
        if self.menu == Menu::Account {
            root = root
                .child(div().absolute().top(px(TITLE_H - 2.)).right(px(44. + window_buttons_width(window))).child(self.account_menu(cx)));
        }
        if self.settings_open {
            root = root.child(scrim("settings-scrim", true, cx)).child(self.settings_panel(window, cx));
        }
        if let Some((link_, code)) = self.code.clone() {
            root = root
                .child(scrim("code-scrim", true, cx))
                .child(div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(self.sign_in_sheet(link_, code, cx)));
        }
        if self.mods.detail.is_some() {
            root = root.child(scrim("detail-scrim", true, cx)).child(self.detail_sheet(window, cx));
        }
        if self.profiles.viewing.is_some() {
            root = root.child(scrim("profile-scrim", true, cx)).child(self.profile_sheet(window, cx));
        }
        // Menus inside a page (they draw above everything): a click beside one closes it.
        if self.mods.menu.is_some() || self.mods.drop.is_some() || self.mods.mors_menu || self.settings_menu.is_some() || self.profiles.menu.is_some() {
            root = root.child(scrim("popup-scrim", false, cx));
        }
        if self.viewer.is_some() {
            root = root.child(self.viewer_view(window, cx));
        }
        if let Some(sheet) = self.launcher_sheet(cx) {
            root = root
                .child(scrim("changes-scrim", true, cx))
                .child(div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(sheet));
        }
        if self.ask.is_some() {
            root = root.child(scrim("ask-scrim", true, cx)).children(self.ask_sheet(cx));
        }
        // Last: no sheet or screenshot may cover them.
        root.children(self.toast_view()).children(window_buttons(window))
    }
}

/// Whether `text` looks like a whole token, so pasting one saves it without Enter.
fn whole_token(text: &str) -> bool {
    let t = text.trim();
    let at_least = |prefix: &str, len: usize| t.starts_with(prefix) && t.len() >= len;
    at_least("glpat-", 26) || at_least("gldt-", 25) || at_least("github_pat_", 80) || at_least("ghp_", 40)
}
