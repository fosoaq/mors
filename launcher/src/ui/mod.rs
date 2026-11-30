//! The Mors launcher's window: five pages on top (Play, Mods, Profiles, Wardrobe, Versions), the
//! account and Settings on the right, Settings over everything. Long steps run on worker threads
//! (`flow`) and report `Event`s; quiet checks (counts, new releases) run on timers while the window
//! is open, so a new Mors shows without a restart.

mod field;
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
    ImageFormat, KeyDownEvent, MouseButton, MouseDownEvent, SharedString, Window,
};
use mors_launcher::{
    cli::{Account, Instance},
    flow::{self, Event},
    game, github,
    home::Home,
    i18n::{self, tr},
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

pub const TOKEN_LINK: &str = "https://github.com/settings/personal-access-tokens/new";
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
    /// No GitHub token yet: the window asks for one first.
    pub needs_token: bool,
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

    pub busy: bool,
    pub playing: bool,
    pub starting: bool,
    pub pid: Option<u32>,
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
    pub version_confirm: Option<String>,
    pub instance: Option<Instance>,
    pub playing_now: Option<u64>,
    pub on_smp: Option<u64>,
    pub checked: Option<Instant>,

    pub play_tab: PlayTab,
    pub shots: Vec<game::Shot>,
    /// Screenshot → its small copy for the grid.
    pub thumbs: HashMap<std::path::PathBuf, std::path::PathBuf>,
    pub shots_shown: usize,
    pub viewer: Option<usize>,
    pub viewer_zoom: f32,
    pub viewer_pan: (f32, f32),
    pub viewer_drag: Option<gpui::Point<gpui::Pixels>>,
    pub viewer_confirm: bool,
    /// The black hole on the Play page (NASA SVS 14576).
    pub hole: Arc<Image>,
    /// The sign-in program while it waits for the browser, so Cancel can stop it.
    pub signing: Option<u32>,
    pub log: Vec<String>,
    pub log_level: LogLevel,
    pub log_search: Field,
    pub log_follow: bool,
    pub toast: Option<(String, Instant)>,
    /// A newer launcher, downloaded and waiting for a restart.
    pub launcher_ready: Option<(String, std::path::PathBuf)>,
    pub confirm_sign_out: Option<String>,
    /// An open dropdown in Settings (its row's key).
    pub settings_menu: Option<&'static str>,
    pub mods: mods::ModsState,
    pub mods_query: Field,
    pub server_name: Field,
    pub server_address: Field,
    pub wardrobe: wardrobe::WardrobeState,
    pub profiles: profiles::ProfilesState,
}

impl Launcher {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = Home::locate();
        let settings = Settings::load(&home);
        i18n::set_language(match std::env::var("MORS_LAUNCHER_LANG").as_deref() {
            Ok("ru") => mors_launcher::settings::Language::Ru,
            Ok("en") => mors_launcher::settings::Language::En,
            _ => settings.language,
        });
        let needs_token = keychain::get(&home).is_none();
        let focus = cx.focus_handle();
        let mut this = Launcher {
            home,
            settings,
            window: window.window_handle(),
            focus: focus.clone(),
            needs_token,
            token: Field::new(cx, "github_pat_…", true),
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
            busy: false,
            playing: false,
            starting: false,
            pid: None,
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
            version_confirm: None,
            instance: None,
            playing_now: None,
            on_smp: None,
            checked: None,
            play_tab: PlayTab::Shots,
            shots: Vec::new(),
            thumbs: HashMap::new(),
            shots_shown: 12,
            viewer: None,
            viewer_zoom: 1.,
            viewer_pan: (0., 0.),
            viewer_drag: None,
            viewer_confirm: false,
            hole: Arc::new(Image::from_bytes(ImageFormat::Jpeg, include_bytes!("../../assets/art/black-hole.jpg").to_vec())),
            signing: None,
            log: Vec::new(),
            log_level: LogLevel::All,
            log_search: Field::new(cx, "Search the log", false),
            log_follow: true,
            toast: None,
            launcher_ready: None,
            confirm_sign_out: None,
            settings_menu: None,
            mods: Default::default(),
            mods_query: Field::new(cx, "Search", false),
            server_name: Field::new(cx, "Name", false),
            server_address: Field::new(cx, "Address, as in the game", false),
            wardrobe: Default::default(),
            profiles: Default::default(),
        };
        mors_launcher::selfupdate::clean_up(&this.home);
        this.kept = this.home.load().kept.into_iter().map(|k| k.version).collect();
        this.open_from_env();
        if this.mods.find {
            this.mods_search(cx);
        }
        if this.needs_token {
            window.focus(&this.token.focus, cx);
        } else {
            window.focus(&focus, cx);
            this.start(cx, flow::look);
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
            "discover-datapacks" => {
                self.page = Page::Discover;
                self.mods.tab = mods::Tab::Datapacks;
            }
            "library-packs" => {
                self.page = Page::Library;
                self.mods.tab = mods::Tab::Resource;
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

    /// Asks GitHub for a new Mors now (the window's quiet check, and "Check for updates").
    pub fn check_now(&mut self, cx: &mut Context<Self>) {
        if self.needs_token || self.busy {
            return;
        }
        self.quiet(cx, flow::check);
        self.profiles_sync(cx);
    }

    pub fn refresh_shots(&mut self) {
        if let Some(i) = &self.instance {
            self.shots = game::screenshots(&i.home);
        }
    }

    /// Small copies of the screenshots the grid shows, made in the background.
    pub fn make_thumbs(&mut self, cx: &mut Context<Self>) {
        let todo: Vec<game::Shot> =
            self.shots.iter().take(self.shots_shown).filter(|s| !self.thumbs.contains_key(&s.path)).cloned().collect();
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

    /// Runs `step` on a worker thread and shows what it reports; one at a time.
    pub fn start(&mut self, cx: &mut Context<Self>, step: impl FnOnce(&Home, &flow::Tx) + Send + 'static) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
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
                                    if !e.contains("No GitHub token") {
                                        this.toast(e);
                                    }
                                }
                                this.checked = Some(Instant::now());
                                this.after_check(cx);
                            }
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

    /// A new release seen by the quiet check installs by itself when the setting says so.
    fn after_check(&mut self, cx: &mut Context<Self>) {
        let outdated = matches!(&self.newest, Some((_, false))) && self.installed.is_some();
        if outdated && self.settings.auto_install && !self.playing && !self.busy {
            self.start(cx, flow::install);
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
            Event::Code(link, code) => self.code = Some((link, code)),
            Event::SignInPid(pid) => self.signing = pid,
            Event::Account(a) => {
                self.account = a;
                self.code = None;
            }
            Event::Accounts(list) => {
                self.load_heads(&list, cx);
                self.accounts = list;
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
            Event::LauncherReady(v, path) => self.launcher_ready = Some((v, path)),
            Event::Installed(v) => {
                self.installed = v;
                self.kept = self.home.load().kept.into_iter().map(|k| k.version).collect();
            }
            Event::Pid(pid) => self.pid = pid,
            Event::Playing(p) => {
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
                self.version_job = None;
                self.kept = self.home.load().kept.into_iter().map(|k| k.version).collect();
                match result {
                    Ok(()) => {
                        if self.needs_token {
                            self.needs_token = false;
                            self.token.text.clear();
                        }
                    }
                    Err(_) if self.stopping => {}
                    Err(e) => self.error = Some(e),
                }
                self.stopping = false;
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
        self.page = page;
        self.menu = Menu::None;
        self.viewer = None;
    }

    pub fn close_top(&mut self) -> bool {
        if self.viewer.is_some() {
            self.viewer = None;
        } else if self.code.is_some() {
            self.cancel_sign_in();
        } else if self.mods.detail.is_some() {
            self.mods.detail = None;
        } else if self.profiles.menu.is_some() {
            self.profiles.menu = None;
            self.profiles.confirm_delete = None;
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

    pub fn current_account(&self) -> Option<&Account> {
        self.accounts.iter().find(|a| a.selected).or(self.accounts.first())
    }

    pub fn head(&self, uuid: &str, size: f32) -> gpui::AnyElement {
        match self.heads.get(uuid) {
            Some(image) => img(image.clone()).size(px(size)).rounded(px(size * 0.22)).flex_none().into_any_element(),
            None => div().size(px(size)).rounded(px(size * 0.22)).bg(rgb(S3)).flex_none().into_any_element(),
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let cmd = k.modifiers.platform || k.modifiers.control;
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
            .when(self.menu == Menu::Account, |d| d.bg(rgb(S2)))
            .hover(|s| s.bg(rgb(S2)))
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
            None => chip.child(icon("user", 15., DIM)).child(text(12.5, DIM).font_weight(FontWeight::MEDIUM).child(t("Sign in"))),
        };
        let full = window.is_fullscreen();
        div()
            .id("title-bar")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TITLE_H))
            .bg(rgb(CHROME))
            .flex()
            .items_center()
            .pl(px(if cfg!(target_os = "macos") && !full { 88. } else { 16. }))
            .pr(px(14.))
            .on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, window, _| {
                if ev.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
            .child(div().flex_1())
            .children(self.launcher_ready.clone().map(|(v, path)| {
                link("restart", i18n::trf("Launcher {v} is ready: restart", &[("v", &v)]))
                    .text_color(rgb(ACCENT))
                    .mr(px(8.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if this.playing {
                            this.toast(tr("Close the game first: the launcher keeps an eye on it.").into_owned());
                            return;
                        }
                        match mors_launcher::selfupdate::restart_into(&path) {
                            Ok(()) => cx.quit(),
                            Err(e) => this.toast(e),
                        }
                    }))
            }))
            .child(chip)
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
                        .when(self.settings_open, |d| d.bg(rgb(S2)))
                        .hover(|s| s.bg(rgb(S2)))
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
                        .when(on, |d| d.bg(rgb(S2)))
                        .hover(|s| s.bg(rgb(S2)))
                        .child(icon(p.icon(), 17., if on { ACCENT } else { DIM }).group_hover(group.clone(), |s| s.text_color(rgb(if on { ACCENT } else { INK }))))
                        .child(
                            text(13.5, if on { INK } else { DIM })
                                .font_weight(FontWeight::MEDIUM)
                                .group_hover(group, |s| s.text_color(rgb(INK)))
                                .child(t(p.label())),
                        )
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
            .bg(rgb(CHROME))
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
                .hover(|s| s.bg(rgb(S1)))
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
            let (uuid, out) = (a.uuid.clone(), a.uuid.clone());
            let expired = a.expired();
            let confirming = self.confirm_sign_out.as_deref() == Some(a.uuid.as_str());
            menu_item(format!("acc-{}", a.uuid))
                .when(a.selected, |d| d.bg(rgb(S2)))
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
                            .when(confirming, |d| d.bg(dim_rgba(BAD, 0x30)))
                            .hover(|s| s.bg(rgb(S3)))
                            .child(icon("log-out", 14., if confirming { BAD } else { FAINT }))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                cx.stop_propagation();
                                if this.confirm_sign_out.as_deref() == Some(out.as_str()) {
                                    this.confirm_sign_out = None;
                                    let u = out.clone();
                                    this.quiet(cx, move |h, tx| flow::account_do(h, tx, "sign-out", &u));
                                } else {
                                    this.confirm_sign_out = Some(out.clone());
                                }
                                cx.notify();
                            })),
                        if confirming { t("Press again to remove the account") } else { t("Remove the account") },
                    ),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let uuid = uuid.clone();
                    this.menu = Menu::None;
                    this.confirm_sign_out = None;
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
                    .child(div().size(px(30.)).rounded(px(7.)).bg(rgb(S2)).flex().items_center().justify_center().child(icon("plus", 15., INK)))
                    .child(t("Add an account"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.menu = Menu::None;
                        this.start(cx, flow::sign_in);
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
                    .bg(rgb(BG))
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
                                if let Key::Enter | Key::Changed = this.token.key(ev, cx) {
                                    cx.stop_propagation();
                                }
                                if this.token.text.trim().len() >= 40 && ev.keystroke.key != "backspace" {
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
                    .child(t("While Mors is in a private repository, it needs a GitHub token that can read fosoaq/mors.")),
            )
            .child(link("make-token", t("How to make one")).text_color(rgb(ACCENT)).on_click(
                |_: &ClickEvent, _, cx: &mut App| cx.open_url(TOKEN_LINK),
            ))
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
                    this.start(cx, flow::look);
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
                        .bg(rgb(S2))
                        .shadow_lg()
                        .text_size(px(13.))
                        .text_color(rgb(INK))
                        .child(text_.clone()),
                ),
        )
    }
}

/// A sheet in the middle of the window.
pub fn sheet(width: f32) -> gpui::Div {
    div()
        .w(px(width))
        .p(px(26.))
        .rounded(px(16.))
        .bg(rgb(S1))
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(12.))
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
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .font_family(UI)
            .text_size(px(13.));
        if self.needs_token {
            return root.child(self.token_screen(window, cx));
        }
        let page = div()
            .absolute()
            .top(px(TITLE_H))
            .left(px(SIDE_W))
            .right_0()
            .bottom_0()
            .bg(rgb(BG))
            .rounded_tl(px(14.))
            .overflow_hidden()
            .child(match self.page {
                Page::Play => self.play_page(window, cx).into_any_element(),
                Page::Versions => self.versions_page(cx).into_any_element(),
                Page::Library | Page::Discover => self.mods_page(window, cx).into_any_element(),
                Page::Profiles => self.profiles_page(window, cx).into_any_element(),
                Page::Wardrobe => self.wardrobe_page(window, cx).into_any_element(),
            });
        let mut root = root.bg(rgb(CHROME)).child(self.side_bar(cx)).child(page).child(self.title_bar(window, cx));
        if self.menu != Menu::None {
            root = root.child(scrim("menu-scrim", false, cx));
        }
        if self.menu == Menu::Account {
            root = root
                .child(div().absolute().top(px(TITLE_H - 2.)).right(px(44.)).child(self.account_menu(cx)));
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
        root.children(self.toast_view())
    }
}

