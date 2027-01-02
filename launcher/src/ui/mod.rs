//! The Mors launcher's window: five pages on top (Play, Mods, Profiles, Wardrobe, Versions), the
//! account and Settings on the right, Settings over everything. Long steps run on worker threads
//! (`flow`) and report `Event`s; quiet checks (counts, new releases) run on timers while the window
//! is open, so a new Mors shows without a restart.

mod accounts;
mod build;
mod field;
mod launcher_update;
mod log;
mod mods;
mod pages;
mod play;
mod profiles;
mod proxies;
mod settings;
pub mod shot;
mod theme;
mod updates;
mod versions;
mod wardrobe;

use field::Field;
use gpui::{
    AnyWindowHandle, App, ClickEvent, Context, FocusHandle, FontWeight, Image, ImageFormat, KeyDownEvent, MouseButton,
    MouseDownEvent, ResizeEdge, SharedString, Window, WindowControlArea, div, img, prelude::*, px, rgb,
};
use mors_launcher::{
    cli::{Account, Instance},
    disk,
    flow::{self, Event},
    game, github,
    home::Home,
    i18n::{self, tr, trf},
    settings::{Settings, WhilePlaying},
    stats, update,
};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use theme::*;

pub const REPO_LINK: &str = "https://github.com/fosoaq/mors";
pub const STATS_LINK: &str = "https://playhorizon.dev/stats";

/// The window's bar and the pages' column.
pub const TITLE_H: f32 = 52.;
pub const SIDE_W: f32 = 196.;

/// How often the window asks GitHub for a new Mors while it is open: one small file outside
/// GitHub's API, so often costs nothing. Less often beside a running game.
const CHECK_EVERY: Duration = Duration::from_secs(60);
const CHECK_PLAYING: Duration = Duration::from_secs(5 * 60);
/// Coming back to the window asks at once, unless it has just been asked.
const CHECK_AGAIN: Duration = Duration::from_secs(15);
/// How often the slower rest is read (the release list, Mors' own mods), and a failed download tried again.
const REFRESH_EVERY: Duration = Duration::from_secs(5 * 60);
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
    Accounts,
    Proxies,
    Wardrobe,
    Versions,
}

/// What an account's head is kept under: its UUID, or without one its name as written (the default
/// skin an offline name gets depends on its capitals).
fn head_key(uuid: Option<&str>, name: &str) -> String {
    uuid.map(mors_launcher::accounts::plain).filter(|u| u.len() == 32).unwrap_or_else(|| name.to_owned())
}

impl Page {
    pub const ALL: [Page; 8] = [
        Page::Play,
        Page::Library,
        Page::Discover,
        Page::Profiles,
        Page::Accounts,
        Page::Proxies,
        Page::Wardrobe,
        Page::Versions,
    ];

    fn label(self) -> &'static str {
        match self {
            Page::Play => "Play",
            Page::Library => "Library",
            Page::Discover => "Discover",
            Page::Profiles => "Profiles",
            Page::Accounts => "Accounts",
            Page::Proxies => "Proxies",
            Page::Wardrobe => "Wardrobe",
            Page::Versions => "Versions",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Page::Play => "play",
            Page::Library => "package",
            Page::Discover => "compass",
            Page::Profiles => "sliders-horizontal",
            Page::Accounts => "user",
            Page::Proxies => "network",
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
    /// The update's panel, under its chip.
    Update,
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

#[derive(Clone, Debug)]
pub struct LiveSession {
    pub pid: u32,
    pub account_id: String,
    pub account_name: String,
    #[allow(dead_code)]
    pub version: String,
    pub started_ms: u64,
    pub stopping: bool,
}

impl LiveSession {
    pub fn from_entry(e: flow::RunningEntry) -> Self {
        Self {
            pid: e.pid,
            account_id: e.account_id,
            account_name: e.account_name,
            version: e.version,
            started_ms: e.started_ms,
            stopping: false,
        }
    }

    pub fn elapsed_secs(&self) -> u64 {
        let now =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        now.saturating_sub(self.started_ms) / 1000
    }
}

pub struct Launcher {
    pub home: Home,
    pub settings: Settings,
    pub window: AnyWindowHandle,
    pub focus: FocusHandle,

    pub page: Page,
    pub menu: Menu,
    pub settings_open: bool,
    pub settings_section: usize,
    pub settings_search: Field,
    pub game_args: Field,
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
    /// Account id currently being prepared/launched (allows starting multiple windows sequentially without locking Play).
    pub starting_account: Option<String>,
    pub pid: Option<u32>,
    /// All currently running game windows (including ones started before a launcher restart).
    pub sessions: Vec<LiveSession>,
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
    /// Heads already asked for (once each; the cache answers the rest).
    pub heads_asked: std::collections::HashSet<String>,
    pub installed: Option<String>,
    pub newest: Option<(String, bool)>,
    /// The newest release's package, in bytes.
    pub newest_size: u64,
    /// GitHub has answered in this run: until then the newest is what the last run knew, good
    /// enough to show but not to start a download by.
    pub answered: bool,
    /// The window's own check failed (no connection): said quietly where the check is.
    pub offline: bool,
    /// When the window last asked, and when it last read the slower rest.
    pub asked_at: Option<Instant>,
    pub refreshed: Option<Instant>,
    /// An update came out while the window was open: it gets a sound once it is ready.
    pub update_fresh: bool,
    /// The start's look at this computer is under way.
    pub looking: bool,
    /// Play was pressed while that look or an update going in had the launcher: it starts right after.
    pub play_wanted: bool,
    pub releases: Vec<github::Release>,
    pub release_selected: Option<String>,
    /// Active Minecraft version filter on the Versions page (`None` = All).
    pub game_filter: Option<String>,
    /// The Versions page shows the launcher's own changes, and those of this version (None: this one).
    pub launcher_notes: bool,
    pub launcher_selected: Option<String>,
    /// Other installed versions of Mors (besides the one in use).
    pub kept: Vec<String>,
    /// Installed/kept Mors version -> Minecraft version (`"0.37.0"` -> `"26.4.1"`).
    pub version_games: HashMap<String, String>,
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
    /// Screenshots' small copies for the grid.
    pub thumbs: play::Thumbs,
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
    pub log: log::LogPane,
    /// The game's log file as it is followed; None while a starting game has not written its own yet.
    pub log_tail: Option<game::LogTail>,
    /// When the game that has not written its log yet was started.
    pub log_since: Option<std::time::SystemTime>,
    /// The file is being read (its follower is away on that).
    pub log_reading: bool,
    pub log_level: LogLevel,
    pub log_search: Field,
    /// The native mods' build: its progress, log and result.
    pub nb: build::NativeBuild,
    /// The Play page's own scroll.
    pub page_scroll: gpui::ScrollHandle,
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
    /// The shared folder as it was last read, and the stamp it had (the window reads it again on a change).
    pub sh: SharedCache,
    pub acc: accounts::AccountsState,
    pub prox: proxies::ProxiesState,
    /// A question over everything (deleting a world, removing a mod…): Cancel or the action.
    pub ask: Option<Ask>,
}

/// What the shared folder held when it was last read.
#[derive(Default)]
pub struct SharedCache {
    pub accounts: mors_core::share::Accounts,
    pub proxies: mors_core::share::Proxies,
    pub stamp: u64,
}

/// How often the shared folder is looked at for a change made by the game or another window.
const WATCH_EVERY: Duration = Duration::from_millis(500);

/// The download of a newer release: how far it is.
pub struct Updating {
    #[allow(dead_code)]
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
    New {
        mors: Option<String>,
        launcher: Option<String>,
    },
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
    pub fn new(
        title: &str,
        name: &str,
        note: &str,
        yes: &str,
        act: impl Fn(&mut Launcher, &mut Context<Launcher>) + 'static,
    ) -> Ask {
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
            if build::may_close() {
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
            if let Some(l) = parts.next().and_then(|l| serde_json::from_value(serde_json::Value::String(l.into())).ok())
            {
                settings.hole_place = l;
            }
            if let Some(a) = parts.next() {
                settings.hole_picture = a.into();
            }
            if let Some(p) = parts.next() {
                settings.colours = p.into();
            }
            if let Some(t) = parts.next().and_then(|t| serde_json::from_value(serde_json::Value::String(t.into())).ok())
            {
                settings.title_size = t;
            }
        }
        theme::set_palette(&settings.colours);
        i18n::set_language(match std::env::var("MORS_LAUNCHER_LANG").as_deref() {
            Ok("ru") => mors_launcher::settings::Language::Ru,
            Ok("en") => mors_launcher::settings::Language::En,
            _ => settings.language,
        });
        let mut settings = settings;
        if !settings.old_token_removed {
            mors_launcher::old_token::forget(&home);
            settings.old_token_removed = true;
            // From the file, not the shot mode's look above.
            let mut kept = Settings::load(&home);
            kept.old_token_removed = true;
            let _ = kept.save(&home);
        }
        let focus = cx.focus_handle();
        let mut this = Launcher {
            home,
            settings,
            window: window.window_handle(),
            focus: focus.clone(),
            page: Page::Play,
            menu: Menu::None,
            settings_open: false,
            settings_section: 0,
            settings_search: Field::new(cx, "Find a setting", false),
            game_args: Field::new(cx, "For example --server-thread", false),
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
            starting_account: None,
            pid: None,
            sessions: Vec::new(),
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
            heads_asked: Default::default(),
            installed: None,
            newest: None,
            newest_size: 0,
            answered: false,
            offline: false,
            asked_at: None,
            refreshed: None,
            update_fresh: false,
            looking: false,
            play_wanted: false,
            releases: Vec::new(),
            release_selected: None,
            game_filter: None,
            launcher_notes: false,
            launcher_selected: None,
            kept: Vec::new(),
            version_games: HashMap::new(),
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
            thumbs: Default::default(),
            viewer: None,
            viewer_zoom: 1.,
            viewer_pan: (0., 0.),
            viewer_drag: None,
            holes: play::HOLE_ARTS
                .iter()
                .map(|a| Arc::new(Image::from_bytes(ImageFormat::Jpeg, a.2.to_vec())))
                .collect(),
            shot_aspect: 16. / 9.,
            signing: None,
            signing_in: false,
            log: log::LogPane::new(game::level),
            log_tail: None,
            log_since: None,
            log_reading: false,
            log_level: LogLevel::All,
            log_search: Field::new(cx, "Search the log", false),
            nb: Default::default(),
            page_scroll: Default::default(),
            toast: None,
            own: Default::default(),
            settings_menu: None,
            mods: Default::default(),
            mods_query: Field::new(cx, "Search", false),
            server_name: Field::new(cx, "Name", false),
            server_address: Field::new(cx, "Address, as in the game", false),
            wardrobe: Default::default(),
            profiles: profiles::ProfilesState::new(cx),
            sh: Default::default(),
            acc: accounts::AccountsState::new(cx),
            prox: proxies::ProxiesState::new(cx),
            ask: None,
        };
        mors_launcher::selfupdate::clean_up(&this.home);
        this.launcher_update_start(used_before);
        let thumbs = this.home.root.join("thumbs");
        cx.background_executor().spawn(async move { game::clean_thumbs(&thumbs) }).detach();
        // What this computer knows, before the first frame: the installed versions, what the last
        // check found, the releases and their notes.
        this.reread_installed();
        this.releases = github::kept_releases(&this.home);
        for event in flow::known(&this.home).into_iter().flatten() {
            this.apply(event, cx);
        }
        this.reload_shared(cx);
        this.sessions = flow::running_entries(&this.home).into_iter().map(LiveSession::from_entry).collect();
        this.playing = !this.sessions.is_empty();
        this.pid = this.sessions.first().map(|s| s.pid);
        this.since = this.playing.then(Instant::now);
        this.mods.first_party = mors_launcher::first_party::cached(&this.home);
        this.mods.ready = flow::ready_noted(&this.home);
        this.open_from_env();
        if this.mods.find {
            this.mods_search(cx);
        }
        window.focus(&focus, cx);
        this.first_look(cx);
        // Discover's catalogue gets ready meanwhile.
        this.registry_load(cx);
        this.timers(cx);
        this.watch_play_page(cx);
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() && this.asked_at.is_none_or(|at| at.elapsed() > CHECK_AGAIN) {
                this.check_now(cx);
            }
        })
        .detach();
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
            "accounts" => self.page = Page::Accounts,
            "accounts-add" => {
                self.page = Page::Accounts;
                self.acc.add = Some(accounts::AddKind::Token);
            }
            "proxies" => self.page = Page::Proxies,
            "wardrobe" => self.page = Page::Wardrobe,
            "shop" => {
                self.page = Page::Wardrobe;
                self.wardrobe.tab = wardrobe::WardrobeTab::Shop;
            }
            "versions" => self.page = Page::Versions,
            "launcher-versions" => self.open_launcher_notes(None),
            "update" => self.menu = Menu::Update,
            "log" => self.play_tab = PlayTab::Log,
            "account-menu" => self.menu = Menu::Account,
            "more" => self.menu = Menu::More,
            "version-menu" => self.menu = Menu::Version,
            s if s.starts_with("settings") => {
                self.settings_open = true;
                self.settings_section = s.strip_prefix("settings-").and_then(|n| n.parse().ok()).unwrap_or(0);
            }
            _ => {}
        }
    }

    /// Reads accounts, proxies and profiles again from the shared folder (a change by the game, the
    /// broker or another window, or one made here).
    pub fn reload_shared(&mut self, cx: &mut Context<Self>) {
        let shared = mors_launcher::net::shared();
        self.sh.stamp = shared.stamp();
        if let Ok(all) = shared.accounts() {
            let who = all.list.iter().map(|a| head_key(a.uuid.as_deref(), &a.name)).collect();
            let playable = mors_launcher::accounts::playable_name(&self.accounts, &all);
            if playable.is_some()
                || !self.accounts.is_empty()
                || !all.list.iter().any(|a| a.kind == mors_core::share::AccountKind::Microsoft)
            {
                self.account = playable;
            }
            self.sh.accounts = all;
            self.load_heads(who, cx);
        }
        if let Ok(all) = shared.proxies() {
            self.sh.proxies = all;
        }
        self.profiles_reload();
        cx.notify();
    }

    /// The quiet checks while the window is open: counts every minute, a new Mors as often.
    fn timers(&mut self, cx: &mut Context<Self>) {
        // The shared folder, twice a second, off this thread: only a change brings the window to read it.
        cx.spawn(async move |this, cx| {
            let mut seen = None;
            loop {
                let now = cx.background_executor().spawn(async { mors_launcher::net::shared().stamp() }).await;
                if seen != Some(now) {
                    seen = Some(now);
                    if this.update(cx, |this, cx| this.reload_shared(cx)).is_err() {
                        break;
                    }
                }
                cx.background_executor().timer(WATCH_EVERY).await;
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                let (now, smp) =
                    cx.background_executor().spawn(async { (stats::playing_now(), stats::official_smp()) }).await;
                if this
                    .update(cx, |this, cx| {
                        this.playing_now = now.or(this.playing_now);
                        this.on_smp = smp.or(this.on_smp);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(COUNT_EVERY).await;
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CHECK_EVERY).await;
                let due = |this: &mut Self, cx: &mut Context<Self>| {
                    let every = if this.playing { CHECK_PLAYING } else { CHECK_EVERY };
                    if this.asked_at.is_none_or(|at| at.elapsed() + Duration::from_secs(1) >= every) {
                        this.check_now(cx);
                    }
                };
                if this.update(cx, due).is_err() {
                    break;
                }
            }
        })
        .detach();
        // While the game runs: the log as it grows, the session clock, and pruning externally closed windows.
        let home_watch = self.home.clone();
        cx.spawn(async move |this, cx| {
            let mut ticks = 0u32;
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                ticks = ticks.wrapping_add(1);
                let live = if ticks % 3 == 0 {
                    let h = home_watch.clone();
                    Some(cx.background_executor().spawn(async move { flow::running_entries(&h) }).await)
                } else {
                    None
                };
                if this
                    .update(cx, |this, cx| {
                        let mut changed = false;
                        if let Some(live) = live {
                            let live_pids: std::collections::HashSet<u32> = live.iter().map(|e| e.pid).collect();
                            let before = this.sessions.len();
                            this.sessions.retain(|s| live_pids.contains(&s.pid));
                            for e in live {
                                if !this.sessions.iter().any(|s| s.pid == e.pid) {
                                    this.sessions.push(LiveSession::from_entry(e));
                                }
                            }
                            if this.sessions.len() != before {
                                this.sync_playing(cx);
                                changed = true;
                            }
                        }
                        // "Nothing new" has been read: the line goes back to when it was checked.
                        if matches!(&this.found, Some((Found::Latest, at)) if at.elapsed() > Duration::from_secs(6)) {
                            this.found = None;
                            changed = true;
                        }
                        if this.playing || this.toast.is_some() {
                            if this.toast.as_ref().is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(4)) {
                                this.toast = None;
                            }
                            changed = true;
                        }
                        if changed {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    /// "Check for updates": the same question, with the wait and the answer shown where the
    /// button is (`check_view`).
    pub fn check_by_hand(&mut self, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        self.asked_at = Some(Instant::now());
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
                        this.heard();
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
                    this.refresh_lists(cx);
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
        self.asked_at = Some(Instant::now());
        // What failed gets another try with the slower rest, not at every look.
        if self.refreshed.is_none_or(|at| at.elapsed() > REFRESH_EVERY) {
            self.update_failed = None;
            self.launcher_retry_download();
            self.profiles_sync(cx);
        }
        let (tx, rx) = async_channel::unbounded();
        let home = self.home.clone();
        std::thread::spawn(move || flow::check(&home, &tx));
        cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let done = matches!(event, Event::Done(_));
                let alive = this.update(cx, |this, cx| {
                    match event {
                        Event::Done(Ok(())) => {
                            this.heard();
                            this.after_check(cx);
                            this.refresh_lists(cx);
                        }
                        // No connection is nothing to interrupt the player with: the check's line says it.
                        Event::Done(Err(_)) => {
                            this.offline = true;
                            this.after_check(cx);
                        }
                        Event::Status(_) => {}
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
    }

    /// GitHub answered a check.
    fn heard(&mut self) {
        self.checked = Some(Instant::now());
        (self.answered, self.offline) = (true, false);
    }

    /// Reads the release list and Mors' own mods again: now and then, and once a release is out
    /// that the list doesn't hold yet.
    fn refresh_lists(&mut self, cx: &mut Context<Self>) {
        let missing = self.newest.as_ref().is_some_and(|(v, _)| !self.releases.iter().any(|r| r.version() == Some(v)));
        if !missing && self.refreshed.is_some_and(|at| at.elapsed() < REFRESH_EVERY) {
            return;
        }
        self.refreshed = Some(Instant::now());
        let (tx, rx) = async_channel::unbounded();
        let home = self.home.clone();
        std::thread::spawn(move || flow::refresh(&home, &tx));
        cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                if matches!(event, Event::Done(_)) {
                    break;
                }
                let alive = this.update(cx, |this, cx| {
                    this.apply(event, cx);
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// What this computer knows, then GitHub's answer beside it: Play never waits for the
    /// network.
    fn first_look(&mut self, cx: &mut Context<Self>) {
        self.looking = true;
        self.start(cx, flow::look);
        self.check_now(cx);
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
                                if let Err(e) = result {
                                    this.toast(e);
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

    pub fn situation(&self) -> update::Situation<'_> {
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
        self.next_update_step(cx);
        self.update_sound();
    }

    fn next_update_step(&mut self, cx: &mut Context<Self>) {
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
                let by_hand =
                    self.busy && self.version_job.as_ref().is_some_and(|(v, _)| Some(v.as_str()) == self.pending());
                // One at a time, the small one first: the launcher's takes seconds, and calls this
                // again when it is over.
                let in_turn = !self.launcher_downloading() && (self.answered || self.update_asked.is_some());
                if !by_hand && in_turn {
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
                let event = rx
                    .recv()
                    .await
                    .unwrap_or_else(|_| Event::Done(Err("The download stopped without an answer.".into())));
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

    /// The Minecraft version for a given Mors version (`"26.4.1"`, `"26.3"`…).
    pub fn game_of(&self, mors_version: &str) -> String {
        if let Some(g) = self.version_games.get(mors_version) {
            return g.clone();
        }
        if let Some(r) = self.releases.iter().find(|r| r.version() == Some(mors_version)) {
            return r.game_version();
        }
        mors_launcher::manifest::infer_game(mors_version).to_owned()
    }

    /// The Minecraft version of the currently selected Mors client (or the default when none is installed).
    pub fn active_game(&self) -> String {
        self.installed
            .as_deref()
            .map(|v| self.game_of(v))
            .unwrap_or_else(|| mors_launcher::content::DEFAULT_GAME.to_owned())
    }

    /// Syncs `version_games` from `state` so offline views know each installed build's Minecraft version.
    fn sync_version_games(&mut self, state: &mors_launcher::home::State) {
        self.version_games.clear();
        for c in state.installed() {
            self.version_games.insert(c.version.clone(), c.game_version().to_owned());
        }
    }

    /// What is installed, as the disk bears it out now (files may have left it by another way).
    /// Not while a step runs: it writes the same state.
    pub fn reread_installed(&mut self) {
        let state = self.home.reconcile();
        self.sync_version_games(&state);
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
            // A sign-in may have been asked for far from the line under Play: its failure also
            // comes up over the page.
            if !on_play || self.signing_in {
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
            // While the game writes its own log, the tab follows that file.
            Event::Log(_) if self.playing && (self.log_tail.is_some() || self.log_reading) => {}
            Event::Log(line) => self.log.push(vec![line]),
            Event::Status(s) => self.status = s,
            Event::Progress(what, done, total) => self.progress = Some((what, done, total)),
            Event::Code(link, code) => {
                // What came down for the sign-in is down: no bar left standing.
                self.progress = None;
                // The browser opens at once, with the code in the page where the page takes one.
                cx.open_url(&mors_launcher::broker::with_code(&link, &code));
                self.code = Some((link, code));
            }
            Event::SignInPid(pid) => self.signing = pid,
            Event::Account(a) => {
                self.account = a;
                self.code = None;
            }
            Event::Accounts(list) => {
                self.load_heads(list.iter().map(|a| head_key(Some(&a.uuid), &a.name)).collect(), cx);
                self.accounts = list;
                // The Wardrobe gets ready in the background, so its page opens at once.
                let uuid = self.wardrobe_account().map(|a| a.uuid.clone());
                if uuid.is_some() && self.wardrobe.for_uuid != uuid && !self.wardrobe.loading {
                    self.wardrobe_load(cx);
                }
            }
            Event::Instance(i) => {
                let first = self.instance.is_none();
                self.instance = Some(i);
                if first {
                    self.profiles_reload();
                    self.profiles_sync(cx);
                    if self.log_since.is_none() {
                        self.log_tail = self.instance.as_ref().map(|i| game::LogTail::new(&i.home));
                    }
                }
            }
            Event::Release { version, installed, size } => {
                let new = self.newest.as_ref().is_none_or(|(v, _)| *v != version) && !installed;
                self.update_fresh |= new && self.answered;
                (self.newest, self.newest_size) = (Some((version, installed)), size);
            }
            Event::Releases(list) => self.releases = list,
            Event::Launcher(offer) => {
                let new = offer.as_ref().is_some_and(|o| self.newer_launcher().as_deref() != Some(&o.launcher.version));
                self.update_fresh |= new && self.answered;
                self.launcher_offer(offer, cx);
            }
            Event::FirstPartyMods { index, updated, ready } => {
                self.mods.first_party = index;
                self.mods.ready = ready;
                if !updated.is_empty() {
                    self.toast(trf("Updated {mods}.", &[("mods", &updated.join(", "))]));
                }
                self.mods_reload(cx);
            }
            Event::Installed(v) => {
                let prev_game = self.active_game();
                let state = self.home.load();
                self.sync_version_games(&state);
                self.installed = v;
                self.kept = state.kept.into_iter().map(|k| k.version).collect();
                self.mods_reload(cx);
                if self.active_game() != prev_game && self.mods.find {
                    self.mods_search(cx);
                }
            }
            Event::Pid(pid) => self.pid = pid.or_else(|| self.sessions.first().map(|s| s.pid)),
            Event::Second(pid, on) => {
                self.seconds.retain(|p| *p != pid);
                if on {
                    self.seconds.push(pid);
                }
            }
            Event::SessionStarted(entry) => {
                let first = self.sessions.is_empty();
                self.sessions.retain(|s| s.pid != entry.pid);
                self.sessions.push(LiveSession::from_entry(entry));
                self.starting = false;
                self.starting_account = None;
                self.played = true;
                if first {
                    self.log_restarts();
                    self.since = Some(Instant::now());
                    self.window_while_playing(true, cx);
                }
                self.sync_playing(cx);
            }
            Event::SessionEnded(pid) => {
                self.sessions.retain(|s| s.pid != pid);
                self.sync_playing(cx);
            }
            Event::Playing(p) => {
                self.played |= p;
                if p && self.sessions.is_empty() {
                    self.playing = true;
                    self.starting = false;
                    self.since = Some(Instant::now());
                    self.log_restarts();
                    self.window_while_playing(true, cx);
                } else if !p && self.sessions.is_empty() {
                    self.playing = false;
                    self.since = None;
                    self.window_while_playing(false, cx);
                }
            }
            Event::Done(result) => {
                self.busy = false;
                self.looking = false;
                self.starting = false;
                self.progress = None;
                self.code = None;
                self.signing = None;
                self.status.clear();
                self.reread_installed();
                self.finish(result);
                self.signing_in = false;
                self.stopping = false;
                // At once, not at the next five minutes: a download that waited for the game
                // goes in, and one the first look found starts.
                self.after_check(cx);
                if std::mem::take(&mut self.played) {
                    self.check_now(cx);
                }
                // Play was pressed meanwhile: now, with the update in place if one was going in.
                if self.play_wanted && !self.busy {
                    self.play_wanted = false;
                    self.press_primary(cx);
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

    fn load_heads(&mut self, who: Vec<String>, cx: &mut Context<Self>) {
        for key in who {
            if key.is_empty() || self.heads.contains_key(&key) || !self.heads_asked.insert(key.clone()) {
                continue;
            }
            let home = self.home.clone();
            cx.spawn(async move |this, cx| {
                let bytes = cx
                    .background_executor()
                    .spawn({
                        let key = key.clone();
                        async move { mors_launcher::skins::head(&home, &key) }
                    })
                    .await;
                if let Some(bytes) = bytes {
                    let _ = this.update(cx, |this, cx| {
                        this.heads.insert(key, Arc::new(Image::from_bytes(ImageFormat::Png, bytes)));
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
        if page == Page::Versions && !self.launcher_notes {
            let shown = self.release_selected.clone().or_else(|| self.releases.first().map(|r| r.tag_name.clone()));
            if let Some(tag) = shown {
                self.read_notes(&tag);
            }
        }
    }

    pub fn close_top(&mut self) -> bool {
        if self.ask.is_some() {
            self.ask = None;
        } else if self.viewer.is_some() {
            self.viewer = None;
        } else if self.code.is_some() {
            self.cancel_sign_in();
        } else if self.mods.detail.is_some() {
            self.mods.detail = None;
        } else if self.acc.add.is_some() {
            self.acc.add = None;
            self.acc.token.text.clear();
        } else if self.profiles.versions.is_some() {
            self.profiles.versions = None;
        } else if self.profiles.menu || self.acc.menu || self.acc.proxy_menu || self.prox.menu.is_some() {
            self.profiles.menu = false;
            self.acc.menu = false;
            self.acc.proxy_menu = false;
            self.prox.menu = None;
        } else if self.profiles.renaming {
            self.profiles.renaming = false;
        } else if self.settings_menu.is_some() {
            self.settings_menu = None;
        } else if self.mods.menu.is_some() || self.mods.drop.is_some() || self.mods.mors_menu {
            self.mods.menu = None;
            self.mods.drop = None;
            self.mods.mors_menu = false;
        } else if self.menu == Menu::Update {
            self.close_update_panel();
        } else if self.menu != Menu::None {
            self.menu = Menu::None;
        } else if self.settings_open {
            self.settings_open = false;
        } else if self.open_pane().is_some_and(|p| p.deselect()) {
            // The log's selection goes first.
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
                let id = uuid.clone();
                this.quiet(cx, move |h, tx| flow::remove_account(h, tx, &id));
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
                            .child(button("ask-no", t("Cancel")).on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.ask = None;
                                    cx.notify();
                                },
                            )))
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

    pub fn head(&self, uuid: Option<&str>, name: &str, size: f32) -> gpui::AnyElement {
        match self.heads.get(&head_key(uuid, name)) {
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
                self.show_whole_log();
                cx.notify();
            }
            // The system's own keys on the log (and the same keys of a Russian layout); a field
            // with the caret in it keeps them.
            "c" | "с" if cmd && self.focus.is_focused(window) => {
                if let Some(text) = self.open_pane().and_then(|p| p.selected()) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                }
            }
            "a" | "ф" if cmd && self.focus.is_focused(window) => {
                if let Some(pane) = self.open_pane() {
                    pane.select_all();
                    cx.notify();
                }
            }
            n if cmd && n.len() == 1 && ("1"..="8").contains(&n) => {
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

    /// The window's own bar. The account and Settings stand across from the window's buttons: on the
    /// right on macOS, on the left elsewhere; the update's chip between. Dragging it moves the window.
    fn title_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let account = self.shared_current().cloned();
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
                if this.sh.accounts.list.is_empty() {
                    this.settings_open = false;
                    this.set_page(Page::Accounts);
                } else {
                    this.menu = if this.menu == Menu::Account { Menu::None } else { Menu::Account };
                }
                cx.notify();
            }));
        let chip = match &account {
            Some(a) => chip
                .child(self.head(a.uuid.as_deref(), &a.name, 24.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            text(12.5, INK).font_weight(FontWeight::MEDIUM).line_height(px(15.)).child(a.name.clone()),
                        )
                        .child(text(10.5, if a.ended { ACCENT } else { DIM }).line_height(px(13.)).child(if a.ended {
                            t("Sign in again")
                        } else {
                            accounts::kind_name(&a.kind)
                        })),
                )
                .child(icon("chevron-down", 11., FAINT)),
            None => chip.child(icon("user", 15., DIM)).child(
                text(12.5, DIM).font_weight(FontWeight::MEDIUM).child(if self.signing_in {
                    t("Signing in…")
                } else {
                    t("Sign in")
                }),
            ),
        };
        let full = window.is_fullscreen();
        let gear = tip(
            div()
                .id("settings-gear")
                .size(px(30.))
                .flex_none()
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
            t(if cfg!(target_os = "macos") { "Settings · ⌘," } else { "Settings · Ctrl+," }),
        );
        let update = self.update_chip_view(cx);
        // Windows moves the window itself, by the parts marked for it (`start_window_move` does
        // nothing there); what is pressed beside them covers them.
        let drag = || div().flex_1().h_full().window_control_area(WindowControlArea::Drag);
        let left = account_on_left();
        let bar = div()
            .id("title-bar")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TITLE_H))
            .bg(rgb(CHROME()))
            .flex()
            .items_center()
            // On the left the account's head stands over the pages' icons.
            .pl(px(if left {
                14.
            } else if !full {
                88.
            } else {
                16.
            }))
            .pr(px(14. + window_buttons_width(window)))
            .on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, window, _| {
                if ev.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            });
        let chip = chip.flex_none().occlude();
        if left {
            bar.child(chip).child(gear.ml(px(4.))).child(drag()).children(update)
        } else {
            bar.child(drag()).children(update.map(|u| div().mr(px(8.)).child(u))).child(chip).child(gear.ml(px(4.)))
        }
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
                        .child(
                            icon(p.icon(), 17., if on { ACCENT } else { DIM })
                                .group_hover(group.clone(), |s| s.text_color(rgb(if on { ACCENT } else { INK }))),
                        )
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
                    format!("{}{}", if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" }, n + 1),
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
                        .child(
                            text(12.5, INK)
                                .font_weight(FontWeight::MEDIUM)
                                .child(i18n::trf("{n} in Horizon", &[("n", &stats::thousands(now))])),
                        ),
                )
                .when_some(smp, |d, n| {
                    d.child(
                        text(11.5, DIM)
                            .pl(px(15.))
                            .child(i18n::trf("{n} on Horizon SMP", &[("n", &stats::thousands(n))])),
                    )
                })
                .on_click(|_: &ClickEvent, _, cx| cx.open_url(STATS_LINK)),
            t("Playing right now, by Horizon's own count. Opens its statistics."),
        ))
    }

    fn account_menu(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.sh.accounts.current.clone();
        let rows = self
            .sh
            .accounts
            .list
            .clone()
            .into_iter()
            .filter(|a| !a.ended)
            .map(|a| {
                let id = a.id.clone();
                let on = current.as_deref() == Some(a.id.as_str());
                let running = self.sessions.iter().any(|s| s.account_id == a.id);
                let subtitle = match self.proxy_label_for(&a) {
                    Some((label, _)) => SharedString::from(format!("{} · {label}", accounts::kind_name(&a.kind))),
                    None => accounts::kind_name(&a.kind),
                };
                menu_item(format!("acc-{}", a.id))
                    .when(on, |d| d.bg(rgb(S2())))
                    .child(self.head(a.uuid.as_deref(), &a.name, 30.))
                    .child(two_lines(a.name.clone(), Some(subtitle)))
                    .child(div().flex_1())
                    .when(running, |d| d.child(div().size(px(7.)).flex_none().rounded_full().bg(rgb(GOOD))))
                    .when(on, |d| d.child(icon("check", 15., ACCENT)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let id = id.clone();
                        this.menu = Menu::None;
                        this.quiet(cx, move |h, tx| flow::use_account(h, tx, &id));
                    }))
            })
            .collect::<Vec<_>>();
        menu(310.).children(rows).when(!self.sh.accounts.list.is_empty(), |d| d.child(div().h(px(4.)))).child(
            menu_item("acc-manage")
                .text_color(rgb(DIM))
                .child(div().size(px(30.)).flex().items_center().justify_center().child(icon("user", 15., DIM)))
                .child(t("All accounts"))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.menu = Menu::None;
                    this.settings_open = false;
                    this.set_page(Page::Accounts);
                    cx.notify();
                })),
        )
    }

    /// Whether a Microsoft or token account is ready to start the game.
    pub fn has_playable_account(&self) -> bool {
        self.account.is_some() || mors_launcher::accounts::token_for_start(&self.sh.accounts).is_some()
    }

    /// Keeps `self.playing`, `self.pid`, and `self.since` synchronized with `self.sessions`.
    pub fn sync_playing(&mut self, cx: &mut Context<Self>) {
        let now = !self.sessions.is_empty();
        let was = self.playing;
        self.playing = now;
        self.pid = self.sessions.first().map(|s| s.pid);
        if now && self.since.is_none() {
            self.since = Some(Instant::now());
        } else if !now {
            self.since = None;
            if was {
                self.window_while_playing(false, cx);
                self.after_check(cx);
                if std::mem::take(&mut self.played) {
                    self.check_now(cx);
                }
            }
        }
    }

    /// Launches a game window for `account_id` (or the current account when `None`).
    /// Does not lock the launcher once the game has spawned, so multiple accounts can launch side by side.
    pub fn launch_account(&mut self, account_id: Option<String>, cx: &mut Context<Self>) {
        if self.busy || self.nb.running || self.starting_account.is_some() {
            return;
        }
        if self.settings.updated_to.take().is_some() {
            self.save_settings();
        }
        self.read_launcher_news();
        self.error = None;
        self.starting = true;
        self.starting_account =
            account_id.clone().or_else(|| self.shared_current().map(|a| a.id.clone())).or_else(|| Some(String::new()));
        let extra = self.game_window_args(cx);
        let (tx, rx) = async_channel::unbounded();
        let home = self.home.clone();
        std::thread::spawn(move || flow::play_account(&home, &tx, account_id, &extra));
        cx.spawn(async move |this, cx| {
            let mut my_pid: Option<u32> = None;
            let mut my_name: Option<String> = None;
            while let Ok(event) = rx.recv().await {
                let done = matches!(event, Event::Done(_));
                let alive = this
                    .update(cx, |this, cx| {
                        match event {
                            Event::Status(s) => {
                                if this.starting_account.is_some() {
                                    this.status = s;
                                }
                            }
                            Event::SessionStarted(entry) => {
                                my_pid = Some(entry.pid);
                                my_name = Some(entry.account_name.clone());
                                this.status.clear();
                                this.apply(Event::SessionStarted(entry), cx);
                            }
                            Event::Log(line) => {
                                let formatted = match &my_name {
                                    Some(name) if this.sessions.len() > 1 => format!("[{name}] {line}"),
                                    _ => line,
                                };
                                this.apply(Event::Log(formatted), cx);
                            }
                            Event::SessionEnded(pid) => {
                                this.apply(Event::SessionEnded(pid), cx);
                            }
                            Event::Pid(_) | Event::Playing(_) => {}
                            Event::Done(result) => {
                                if my_pid.is_none() {
                                    this.starting = false;
                                    this.starting_account = None;
                                    this.status.clear();
                                }
                                let was_stopping =
                                    my_pid.is_some_and(|p| this.sessions.iter().any(|s| s.pid == p && s.stopping));
                                if let Some(pid) = my_pid.take() {
                                    this.sessions.retain(|s| s.pid != pid);
                                    this.sync_playing(cx);
                                }
                                if !was_stopping {
                                    if let Err(e) = result {
                                        let msg = tr(&e).into_owned();
                                        if this.page == Page::Play && !this.settings_open {
                                            this.error = Some(msg.clone());
                                        } else {
                                            this.toast(msg);
                                        }
                                    }
                                }
                            }
                            other => this.apply(other, cx),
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

    /// Stops one running game window by PID.
    pub fn stop_session(&mut self, pid: u32, cx: &mut Context<Self>) {
        if let Some(s) = self.sessions.iter_mut().find(|s| s.pid == pid) {
            s.stopping = true;
        }
        mors_launcher::cli::stop(pid);
        mors_launcher::flow::clear_running(&self.home, pid);
        cx.notify();
    }

    /// Stops every running game window.
    pub fn stop_all_sessions(&mut self, cx: &mut Context<Self>) {
        let pids: Vec<u32> = self.sessions.iter().map(|s| s.pid).collect();
        for pid in pids {
            self.stop_session(pid, cx);
        }
    }

    /// Short proxy label for an account: `None` = direct, `Some((label, true))` = bound proxy,
    /// `Some((label, false))` = bound proxy was deleted (missing).
    pub fn proxy_label_for(&self, account: &mors_core::share::Account) -> Option<(String, bool)> {
        let pid = account.proxy.as_deref()?;
        match self.sh.proxies.list.iter().find(|p| p.id == pid) {
            Some(entry) => {
                let label = entry.country.clone().unwrap_or_else(|| entry.proxy.address());
                Some((label, true))
            }
            None => Some((tr("Missing proxy").into_owned(), false)),
        }
    }

    /// The account the game and the launcher use, from the shared list.
    pub fn shared_current(&self) -> Option<&mors_core::share::Account> {
        let all = &self.sh.accounts;
        all.current.as_ref().and_then(|id| all.list.iter().find(|a| a.id == *id)).or(all.list.first())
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

    /// The Microsoft sign-in while it waits: the browser is open already; the code is the fallback.
    fn sign_in_sheet(&mut self, link: String, code: String, cx: &mut Context<Self>) -> impl IntoElement {
        let open = mors_launcher::broker::with_code(&link, &code);
        let copy = code.clone();
        sheet(460.)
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
            .child(text(13., DIM).child(t("Finish in the browser. This window closes by itself.")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(text(13., DIM).child(t("If the page asks for a code:")))
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(INK))
                            .child(code),
                    )
                    .child(div().flex_1())
                    .child(tip(icon_button("sign-copy", "copy", 28.), t("Copy the code")).on_click(
                        move |_: &ClickEvent, _, cx: &mut App| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()));
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        primary("open-link", t("Open the page again"))
                            .h(px(38.))
                            .min_w(px(0.))
                            .text_size(px(13.))
                            .on_click(move |_: &ClickEvent, _, cx: &mut App| {
                                cx.open_url(&open);
                            }),
                    )
                    .child(button("sign-cancel", t("Cancel")).h(px(38.)).py(px(0.)).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.cancel_sign_in();
                            cx.notify();
                        },
                    ))),
            )
    }

    fn toast_view(&self) -> Option<impl IntoElement> {
        let (text_, _) = self.toast.as_ref()?;
        Some(
            div().absolute().bottom(px(20.)).left_0().right_0().flex().justify_center().child(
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
    div()
        .size_full()
        .flex()
        .justify_center()
        .child(div().h_full().w_full().max_w(px(PAGE_MAX_W)).child(page))
        .into_any_element()
}

/// A sheet in the middle of the window.
pub fn sheet(width: f32) -> gpui::Div {
    div().w(px(width)).p(px(26.)).rounded(px(16.)).bg(rgb(S1())).shadow_lg().flex().flex_col().gap(px(12.))
}

/// The account and Settings at the bar's left, away from the window's buttons on the right:
/// everywhere but on macOS, whose buttons are on the left. (Pictures made on a Mac can show the
/// other systems' bar: MORS_LAUNCHER_WINDOW_BUTTONS.)
fn account_on_left() -> bool {
    !cfg!(target_os = "macos") || other_system_shot()
}

fn other_system_shot() -> bool {
    cfg!(feature = "shot") && std::env::var_os("MORS_LAUNCHER_WINDOW_BUTTONS").is_some()
}

/// Windows draws no buttons on a window with our own bar, and a Linux desktop that leaves the frame
/// to its windows (GNOME on Wayland) draws none at all: there the launcher does.
fn own_window_buttons(window: &Window) -> bool {
    let wanted = cfg!(windows) || other_system_shot() || own_frame(window);
    wanted && !window.is_fullscreen()
}

/// Whether the window has to be its own frame (Linux): its buttons, and edges to size it by.
fn own_frame(window: &Window) -> bool {
    cfg!(target_os = "linux") && matches!(window.window_decorations(), gpui::Decorations::Client { .. })
}

const WINDOW_BUTTON_W: f32 = 46.;

/// The room the window buttons take at the top right.
pub(crate) fn window_buttons_width(window: &Window) -> f32 {
    if own_window_buttons(window) { 3. * WINDOW_BUTTON_W } else { 0. }
}

/// Minimize, maximize and close. Windows itself does what they say: each is only marked as that part
/// of the window. On Linux the press does it.
fn window_buttons(window: &Window, cx: &mut Context<Launcher>) -> Option<gpui::Div> {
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
            .when(cfg!(target_os = "linux"), |d| {
                d.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| match area {
                    WindowControlArea::Min => window.minimize_window(),
                    WindowControlArea::Max => window.zoom_window(),
                    // As the system's own close: a build under way asks first.
                    _ => {
                        if build::may_close() {
                            window.remove_window();
                        } else {
                            this.ask_close_during_build();
                            cx.notify();
                        }
                    }
                }))
            })
            .child(icon(name, size, INK))
    };
    Some(
        div()
            .absolute()
            .top_0()
            .right_0()
            .flex()
            .child(button("window-min", "minus", 15., WindowControlArea::Min, S2()))
            .child(button(
                "window-max",
                if window.is_maximized() { "copy" } else { "square" },
                12.,
                WindowControlArea::Max,
                S2(),
            ))
            // Windows' own red for close.
            .child(button("window-close", "x", 15., WindowControlArea::Close, 0xc42b1c)),
    )
}

/// A window that is its own frame is sized by its edges: thin strips along them, corners over them.
fn resize_edges(window: &Window) -> Vec<gpui::Stateful<gpui::Div>> {
    if !own_frame(window) || window.is_fullscreen() || window.is_maximized() {
        return Vec::new();
    }
    const EDGE: f32 = 5.;
    const CORNER: f32 = 12.;
    let strip = |id: &'static str, edge: ResizeEdge| {
        div().id(id).absolute().occlude().on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            window.start_window_resize(edge);
        })
    };
    vec![
        strip("edge-t", ResizeEdge::Top).top_0().left_0().w_full().h(px(EDGE)).cursor_ns_resize(),
        strip("edge-b", ResizeEdge::Bottom).bottom_0().left_0().w_full().h(px(EDGE)).cursor_ns_resize(),
        strip("edge-l", ResizeEdge::Left).top_0().left_0().h_full().w(px(EDGE)).cursor_ew_resize(),
        strip("edge-r", ResizeEdge::Right).top_0().right_0().h_full().w(px(EDGE)).cursor_ew_resize(),
        strip("edge-tl", ResizeEdge::TopLeft).top_0().left_0().size(px(CORNER)).cursor_nwse_resize(),
        strip("edge-tr", ResizeEdge::TopRight).top_0().right_0().size(px(EDGE)).cursor_nesw_resize(),
        strip("edge-bl", ResizeEdge::BottomLeft).bottom_0().left_0().size(px(CORNER)).cursor_nesw_resize(),
        strip("edge-br", ResizeEdge::BottomRight).bottom_0().right_0().size(px(CORNER)).cursor_nwse_resize(),
    ]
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
                Page::Accounts => column(self.accounts_page(window, cx).into_any_element()),
                Page::Proxies => column(self.proxies_page(window, cx).into_any_element()),
                Page::Wardrobe => column(self.wardrobe_page(window, cx).into_any_element()),
            });
        let mut root = root.bg(rgb(CHROME())).child(self.side_bar(cx)).child(page).child(self.title_bar(window, cx));
        if self.menu != Menu::None {
            root = root.child(scrim("menu-scrim", false, cx));
        }
        if self.menu == Menu::Account {
            root = root.child({
                let place = div().absolute().top(px(TITLE_H - 2.));
                if account_on_left() { place.left(px(10.)) } else { place.right(px(44.)) }.child(self.account_menu(cx))
            });
        }
        if self.settings_open {
            root = root.child(scrim("settings-scrim", true, cx)).child(self.settings_panel(window, cx));
        }
        if let Some((link_, code)) = self.code.clone() {
            root = root.child(scrim("code-scrim", true, cx)).child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.sign_in_sheet(link_, code, cx)),
            );
        }
        if self.mods.detail.is_some() {
            root = root.child(scrim("detail-scrim", true, cx)).child(self.detail_sheet(window, cx));
        }
        if self.acc.add.is_some() {
            root = root.child(scrim("add-scrim", true, cx)).child(self.add_account_sheet(window, cx));
        }
        if self.profiles.versions.is_some() {
            root = root.child(scrim("versions-scrim", true, cx)).child(self.profile_versions_sheet(cx));
        }
        // Menus inside a page (they draw above everything): a click beside one closes it.
        if self.mods.menu.is_some()
            || self.mods.drop.is_some()
            || self.mods.mors_menu
            || self.settings_menu.is_some()
            || self.profiles.menu
            || self.acc.menu
            || self.prox.menu.is_some()
        {
            root = root.child(scrim("popup-scrim", false, cx));
        }
        if self.viewer.is_some() {
            root = root.child(self.viewer_view(window, cx));
        }
        if self.ask.is_some() {
            root = root.child(scrim("ask-scrim", true, cx)).children(self.ask_sheet(cx));
        }
        // Last: no sheet or screenshot may cover them.
        root.children(self.toast_view()).children(window_buttons(window, cx)).children(resize_edges(window))
    }
}
