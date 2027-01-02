//! The client's running state, one for the game: the registry with every module, the profile it
//! loads and keeps written, the notices on the HUD. The game side calls it from its hooks.

use crate::{
    command,
    module::Info,
    modules::States,
    profile,
    registry::{Friend, NoticeKind, Registry},
    share::{BUSY, Content, Saved, Shared},
};
use std::sync::Mutex;

pub const VERSION: &str = "0.36.0";

/// Ticks after the last change before the profile is written (a second).
const SAVE_AFTER: u32 = 20;
/// Ticks until a save that failed (a full disk) is tried again.
const RETRY_AFTER: u32 = 600;
/// Ticks between looks at what the launcher changed.
const LOOK_EVERY: u32 = 10;
/// How long a notice stays, and its fade at the end (ms).
const NOTICE_MS: u64 = 3000;
const FADE_MS: u64 = 500;
const NOTICES: usize = 5;

/// Every module Mors has, in menu order.
pub fn modules() -> Vec<Info> {
    crate::modules::all()
}

/// A line for the player.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub kind: NoticeKind,
}

/// What the HUD draws this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hud {
    pub watermark: bool,
    /// RGBA.
    pub accent: u32,
    /// The names of the modules that are on (the HUD itself left out).
    pub modules: Vec<&'static str>,
    /// Text, kind and opacity (0..1).
    pub notices: Vec<(String, NoticeKind, f32)>,
}

pub struct Runtime {
    pub registry: Registry,
    /// What the modules remember between ticks.
    pub modules: States,
    notices: Vec<(String, NoticeKind, u64)>,
    /// None until the profile was read: before that nothing is written.
    on: Option<On>,
    /// Ticks until the changes are written.
    unsaved: Option<u32>,
    /// Ticks until the next look at the shared folder.
    look: u32,
    /// A server was joined: its profile is looked up once.
    joined: Option<String>,
    /// Why the folder could not be read last: said once.
    failed: Option<String>,
    passthrough: bool,
}

/// The profile the registry is on, as last read or written.
struct On {
    name: String,
    /// It is not the current one: a server turned it on.
    by_server: bool,
    chosen: u64,
    /// As it is in the file.
    content: Option<Content>,
    /// The same as the registry says it: only when that changes is there something to write.
    said: Content,
    friends: Vec<Friend>,
    stamp: u64,
}

static RUNTIME: Mutex<Option<Runtime>> = Mutex::new(None);

/// The game's one runtime.
pub fn with<R>(f: impl FnOnce(&mut Runtime) -> R) -> R {
    let mut guard = RUNTIME.lock().unwrap_or_else(|p| p.into_inner());
    f(guard.get_or_insert_with(Runtime::new))
}

/// As `with`, but `None` instead of waiting while the runtime is in use (a hook the game calls
/// from inside Mors' own work must never wait on it).
pub fn try_with<R>(f: impl FnOnce(&mut Runtime) -> R) -> Option<R> {
    let mut guard = match RUNTIME.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return None,
    };
    Some(f(guard.get_or_insert_with(Runtime::new)))
}

impl Default for Runtime {
    fn default() -> Self {
        Runtime::new()
    }
}

impl Runtime {
    pub fn new() -> Runtime {
        Runtime::with_modules(modules())
    }

    pub fn with_modules(infos: Vec<Info>) -> Runtime {
        Runtime {
            registry: Registry::new(infos),
            modules: States::default(),
            notices: Vec::new(),
            on: None,
            unsaved: None,
            look: 0,
            joined: None,
            failed: None,
            passthrough: false,
        }
    }

    /// Once a tick: loads the profile the first time, writes it a second after changes, takes up
    /// what the launcher or another game changed, turns the registry's notices into HUD notices.
    pub fn tick(&mut self, shared: &Shared, now_ms: u64) {
        // Panic turns everything off for this run only: saved, it would last past it. Nor does
        // anything come back on.
        if self.registry.panicked() {
            self.registry.take_dirty();
            self.unsaved = None;
        } else {
            self.look = self.look.saturating_sub(1);
            if self.look == 0 {
                self.look = LOOK_EVERY;
                self.follow(shared, now_ms);
            }
            if self.on.is_some() {
                self.note_changes();
                if let Some(ticks) = self.unsaved.as_mut() {
                    *ticks = ticks.saturating_sub(1);
                    if *ticks == 0 {
                        self.save(shared, now_ms);
                    }
                }
            }
        }
        for notice in self.registry.take_notices() {
            self.notices.push((notice.text, notice.kind, now_ms));
        }
        self.notices.retain(|(_, _, at)| now_ms.saturating_sub(*at) < NOTICE_MS);
        let extra = self.notices.len().saturating_sub(NOTICES);
        self.notices.drain(..extra);
    }

    fn note_changes(&mut self) {
        if self.registry.take_dirty() {
            self.unsaved = Some(SAVE_AFTER);
        }
    }

    /// The name of the profile in use: not the current one while a server has one of its own on.
    /// None before the first tick.
    pub fn profile(&self) -> Option<&str> {
        self.on.as_ref().map(|on| on.name.as_str())
    }

    /// A server was joined: the profile that lists it comes on with the next tick, until `left`.
    pub fn joined(&mut self, address: &str) {
        self.left();
        self.joined = Some(address.to_owned());
    }

    /// The server was left: back to the current profile.
    pub fn left(&mut self) {
        self.joined = None;
        if let Some(on) = self.on.as_mut().filter(|on| on.by_server) {
            on.by_server = false;
            on.stamp = 0;
        }
        self.look = 0;
    }

    /// Writes what is not written yet without the second's wait: before the game closes, and
    /// before the player does something to a profile.
    pub fn flush(&mut self, shared: &Shared, now_ms: u64) {
        if self.on.is_some() && !self.registry.panicked() {
            self.note_changes();
            if self.unsaved.is_some() {
                self.save(shared, now_ms);
            }
        }
    }

    /// Takes up what is in the shared folder: another profile, the same one changed, friends.
    fn follow(&mut self, shared: &Shared, now_ms: u64) {
        // Before the reading: what changes during it is seen the next time.
        let stamp = shared.stamp();
        if self.joined.is_none() && self.on.as_ref().is_some_and(|on| on.stamp == stamp) {
            return;
        }
        let kept = self.on.as_ref().filter(|on| on.by_server).map(|on| (on.name.as_str(), on.chosen));
        let state = match shared.state(kept, self.joined.as_deref()) {
            Ok(state) => state,
            Err(e) if e == BUSY => {
                self.look = 1;
                return;
            }
            Err(e) => {
                self.look = RETRY_AFTER;
                if self.failed.as_ref() != Some(&e) {
                    self.say(crate::lang::trf("The profile was not read: {e}", &[("e", &e)]), NoticeKind::Bad, now_ms);
                    self.failed = Some(e);
                }
                return;
            }
        };
        self.failed = None;
        let first = self.on.is_none();
        let (other, changed) =
            self.on.as_ref().map_or((true, true), |on| (on.name != state.name, on.content != state.content));
        if !first {
            self.note_changes();
            if self.unsaved.is_some() && (other || changed) {
                // First written where they belong. If that profile was changed by the launcher
                // too, its change stands and this one becomes an earlier version.
                if self.save(shared, now_ms) {
                    self.unsaved = None;
                }
                if let Some(on) = self.on.as_mut() {
                    on.stamp = 0;
                }
                self.look = 1;
                return;
            }
        }
        self.joined = None;
        // Friends changed here and not written yet are put together when they are (`save`).
        if self.on.as_ref().is_none_or(|on| on.friends == self.registry.friends()) {
            self.registry.set_friends(state.friends.clone());
        }
        if other || changed {
            self.load(state.content.as_ref(), now_ms);
            if first {
                self.registry.take_changes();
            } else if other {
                self.say(crate::lang::trf("Profile: {name}", &[("name", &state.name)]), NoticeKind::Info, now_ms);
            }
        }
        let said = match self.on.take() {
            Some(on) if !other && !changed => on.said,
            _ => self.content(state.content.as_ref()),
        };
        self.on = Some(On {
            name: state.name,
            by_server: state.by_server,
            chosen: state.chosen,
            content: state.content,
            said,
            friends: state.friends,
            stamp,
        });
    }

    fn load(&mut self, content: Option<&Content>, now_ms: u64) {
        let lines = content.map_or("", |c| c.lines.as_str());
        for warning in profile::load(&mut self.registry, &format!("{}\n{lines}", profile::HEADER)) {
            self.say(crate::lang::trf("Profile: {warning}", &[("warning", &warning)]), NoticeKind::Warn, now_ms);
        }
        if let Some(c) = content {
            profile::load_secrets(&mut self.registry, &c.secrets);
        }
        self.registry.take_dirty();
        self.unsaved = None;
    }

    /// The registry as `over` would be written.
    fn content(&self, over: Option<&Content>) -> Content {
        Content {
            lines: profile::save_over(&self.registry, over.map_or("", |c| c.lines.as_str())),
            secrets: profile::secrets(&self.registry),
        }
    }

    /// Writes the changes. False while the other program is writing: again at once.
    fn save(&mut self, shared: &Shared, now_ms: u64) -> bool {
        let Some(on) = self.on.as_ref() else { return true };
        let now = self.content(on.content.as_ref());
        let written = (|| {
            let friends = (on.friends != self.registry.friends())
                .then(|| shared.merge_friends(&on.friends, self.registry.friends()))
                .transpose()?;
            let saved = (now != on.said).then(|| shared.autosave(&on.name, on.content.as_ref(), &now)).transpose()?;
            Ok::<_, String>((friends, saved))
        })();
        match written {
            Ok((friends, saved)) => {
                self.unsaved = None;
                if let Some(on) = self.on.as_mut() {
                    if let Some(all) = friends {
                        self.registry.set_friends(all.clone());
                        on.friends = all;
                    }
                    match saved {
                        Some(Saved::Done) => {
                            on.content = Some(now.clone());
                            on.said = now;
                        }
                        Some(Saved::Changed) => {
                            on.stamp = 0;
                            self.look = 0;
                        }
                        None => {}
                    }
                }
                true
            }
            Err(e) if e == BUSY => {
                self.unsaved = Some(1);
                false
            }
            Err(e) => {
                self.unsaved = Some(RETRY_AFTER);
                self.say(crate::lang::trf("The profile was not saved: {e}", &[("e", &e)]), NoticeKind::Bad, now_ms);
                true
            }
        }
    }

    fn say(&mut self, text: String, kind: NoticeKind, now_ms: u64) {
        self.notices.push((text, kind, now_ms));
    }

    /// A `.` command; the lines for chat.
    pub fn command(&mut self, shared: &Shared, line: &str) -> Vec<String> {
        let lines = self.on.as_ref().and_then(|on| on.content.as_ref()).map_or(String::new(), |c| c.lines.clone());
        // It may have chosen another profile.
        self.look = 0;
        command::run(&mut self.registry, shared, &lines, line)
    }

    pub fn hud(&self, now_ms: u64) -> Hud {
        let r = &self.registry;
        if r.panicked() || !r.is_on("hud") {
            return Hud::default();
        }
        let modules = r
            .infos()
            // The HUD and the title screen are always on: not worth a line.
            .filter(|(i, m)| {
                m.id != "hud" && m.id != crate::modules::title_screen::ID && r.state(*i).on && !r.state(*i).hidden
            })
            .map(|(_, m)| m.name)
            .collect();
        let notices = if r.bool("hud", "notices") {
            self.notices
                .iter()
                .map(|(text, kind, at)| {
                    let left = NOTICE_MS.saturating_sub(now_ms.saturating_sub(*at));
                    (text.clone(), *kind, (left as f32 / FADE_MS as f32).min(1.0))
                })
                .collect()
        } else {
            Vec::new()
        };
        Hud {
            watermark: r.bool("hud", "watermark"),
            accent: r.color("hud", "accent"),
            modules: if r.bool("hud", "module_list") { modules } else { Vec::new() },
            notices,
        }
    }

    /// While set, chat goes out untouched (the `..` line sent on).
    pub fn passthrough(&self) -> bool {
        self.passthrough
    }

    pub fn set_passthrough(&mut self, on: bool) {
        self.passthrough = on;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shared folder of its own for a test, gone with it.
    struct Folder(Shared);

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("mors-rt-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Folder(Shared::at(dir))
        }

        fn text(&self, name: &str) -> Option<String> {
            std::fs::read_to_string(self.0.profiles_dir().join(format!("{name}.mors"))).ok()
        }

        /// The launcher's way to write a profile, and to make it the current one.
        fn put(&self, name: &str, lines: &str) {
            self.0.write_profile(name, &format!("{}\n{lines}", profile::HEADER)).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0.dir);
        }
    }

    fn set(rt: &mut Runtime, module: &str, setting: &str, value: &str) {
        let i = rt.registry.index(module).unwrap();
        rt.registry.set_text(i, setting, value).unwrap();
    }

    fn ticks(rt: &mut Runtime, shared: &Shared, n: u32) {
        for _ in 0..n {
            rt.tick(shared, 0);
        }
    }

    #[test]
    fn the_profile_loads_once_and_is_written_a_second_after_a_change() {
        let f = Folder::new("once");
        let mut rt = Runtime::new();
        rt.tick(&f.0, 0);
        assert!(f.text("Default").is_none(), "nothing to save yet");
        set(&mut rt, "hud", "watermark", "off");
        ticks(&mut rt, &f.0, SAVE_AFTER - 1);
        assert!(f.text("Default").is_none());
        rt.tick(&f.0, 99);
        assert!(f.text("Default").unwrap().contains("set hud watermark off"));

        let mut again = Runtime::new();
        again.tick(&f.0, 0);
        assert!(!again.registry.bool("hud", "watermark"));
    }

    #[test]
    fn its_own_save_is_not_taken_for_a_change() {
        let f = Folder::new("own");
        f.put("Default", "set stealth_tunnel per_tick 2\n");
        let mut rt = Runtime::new();
        rt.tick(&f.0, 0);
        rt.notices.clear();
        // An empty value's line ends in a space, which the file is read without.
        set(&mut rt, "villager_roller", "enchantments", "");
        for _ in 0..SAVE_AFTER + LOOK_EVERY * 2 {
            rt.tick(&f.0, 0);
        }
        assert_eq!(rt.on.as_ref().unwrap().content, f.0.state(None, None).unwrap().content);
        assert_eq!(rt.notices, [], "read again");
    }

    #[test]
    fn panic_is_never_saved() {
        let f = Folder::new("panic");
        let mut rt = Runtime::new();
        rt.tick(&f.0, 0);
        let sprint = rt.registry.index("sprint").unwrap();
        rt.registry.set_on(sprint, true);
        ticks(&mut rt, &f.0, SAVE_AFTER * 2);
        let saved = f.text("Default").unwrap();
        rt.registry.panic();
        ticks(&mut rt, &f.0, SAVE_AFTER * 3);
        // The next start is as it was before.
        assert_eq!(f.text("Default").unwrap(), saved);
        let mut again = Runtime::new();
        again.tick(&f.0, 0);
        assert!(again.registry.is_on("sprint"));
    }

    #[test]
    fn what_the_launcher_changes_comes_on_at_once() {
        let f = Folder::new("live");
        f.put("Default", "on sprint\n");
        f.put("PvP", "on kill_aura\n");
        let mut rt = Runtime::new();
        rt.tick(&f.0, 0);
        f.put("Default", "on sprint\non zoom\n");
        f.0.edit_friends(|all| all.push(Friend { name: "Notch".into(), uuid: None })).unwrap();
        ticks(&mut rt, &f.0, LOOK_EVERY);
        assert!(rt.registry.is_on("zoom") && rt.registry.is_on("sprint") && rt.registry.is_friend("Notch", None));

        // Another profile: what was changed here a moment before goes to the one it was changed in.
        set(&mut rt, "hud", "watermark", "off");
        rt.registry.add_friend("Jeb", None);
        f.0.use_profile("PvP").unwrap();
        ticks(&mut rt, &f.0, LOOK_EVERY + 2);
        assert_eq!(rt.profile(), Some("PvP"));
        assert!(rt.registry.is_on("kill_aura") && !rt.registry.is_on("zoom") && rt.registry.bool("hud", "watermark"));
        assert!(f.text("Default").unwrap().contains("watermark off"));
        assert!(!f.text("PvP").unwrap().contains("watermark"));
        assert_eq!(f.0.friends().unwrap().len(), 2, "friends are the same in both");
        assert!(rt.registry.is_friend("Jeb", None));
        ticks(&mut rt, &f.0, SAVE_AFTER * 2);
        assert_eq!(f.text("PvP").unwrap(), "# mors profile 1\non kill_aura\n", "loading is no change to save");
    }

    #[test]
    fn the_last_to_write_wins_and_the_other_is_an_earlier_version() {
        let f = Folder::new("versus");
        f.put("Default", "on sprint\n");
        let mut rt = Runtime::new();
        rt.tick(&f.0, 0);
        set(&mut rt, "hud", "watermark", "off");
        rt.tick(&f.0, 0);
        f.put("Default", "on zoom\n");
        ticks(&mut rt, &f.0, SAVE_AFTER * 2);
        assert!(rt.registry.is_on("zoom") && !rt.registry.is_on("sprint") && rt.registry.bool("hud", "watermark"));
        assert_eq!(f.text("Default").unwrap(), "# mors profile 1\non zoom\n");
        let kept = f.0.profile_versions("Default");
        let texts: Vec<String> = kept
            .iter()
            .map(|v| std::fs::read_to_string(f.0.profiles_dir().join(format!(".versions/Default/{v}.mors"))).unwrap())
            .collect();
        assert!(texts.iter().any(|t| t.contains("watermark off")), "{texts:?}");
    }

    #[test]
    fn a_servers_hud_and_server_lines_do_not_disturb_what_is_played() {
        let f = Folder::new("comments");
        f.put("Default", "# about: Mine.\non sprint\non gone_module\n");
        let mut rt = Runtime::new();
        rt.tick(&f.0, 0);
        set(&mut rt, "hud", "watermark", "off");
        f.0.set_profile_servers("Default", &["Play.Example.net:25565".into()]).unwrap();
        f.0.set_profile_hud("Default", true).unwrap();
        ticks(&mut rt, &f.0, SAVE_AFTER * 2);
        let text = f.text("Default").unwrap();
        for line in [
            "# about: Mine.",
            "# server: play.example.net",
            "# hud: ",
            "on sprint",
            "on gone_module",
            "set hud watermark off",
        ] {
            assert!(text.contains(line), "{line}: {text}");
        }
    }

    #[test]
    fn a_server_turns_its_profile_on_until_it_is_left() {
        let f = Folder::new("server");
        f.put("Default", "on sprint\n");
        f.put("PvP", "on kill_aura\n");
        f.0.set_profile_servers("PvP", &["example.net".into()]).unwrap();
        let mut rt = Runtime::new();
        rt.tick(&f.0, 0);
        rt.joined("other.net");
        ticks(&mut rt, &f.0, 3);
        assert_eq!(rt.profile(), Some("Default"));
        rt.joined("EU.example.net:25565");
        ticks(&mut rt, &f.0, 3);
        assert_eq!(rt.profile(), Some("PvP"));
        assert!(
            f.0.profiles().unwrap().iter().any(|p| p.current && p.name == "Default"),
            "the next start is on the player's own choice"
        );
        // What is changed there stays there, and it stays on while it does.
        set(&mut rt, "hud", "watermark", "off");
        ticks(&mut rt, &f.0, SAVE_AFTER * 2);
        assert!(f.text("PvP").unwrap().contains("watermark off"));
        rt.left();
        ticks(&mut rt, &f.0, 3);
        assert_eq!(rt.profile(), Some("Default"));
        assert!(rt.registry.is_on("sprint") && rt.registry.bool("hud", "watermark"));
        // The player's own choice there counts more, the current one's too.
        rt.joined("example.net");
        ticks(&mut rt, &f.0, 3);
        f.0.use_profile("Default").unwrap();
        ticks(&mut rt, &f.0, LOOK_EVERY + 2);
        assert_eq!(rt.profile(), Some("Default"));
    }

    #[test]
    fn passwords_go_to_the_private_file() {
        let f = Folder::new("password");
        let mut rt = Runtime::new();
        rt.tick(&f.0, 0);
        set(&mut rt, "auto_login", "password", "hunter 2");
        ticks(&mut rt, &f.0, SAVE_AFTER + 1);
        assert!(!f.text("Default").unwrap().contains("hunter"));
        let mut again = Runtime::new();
        again.tick(&f.0, 0);
        assert_eq!(again.registry.text("auto_login", "password"), "hunter 2");
        // Taken out again, it is gone from the file too.
        set(&mut again, "auto_login", "password", "");
        ticks(&mut again, &f.0, SAVE_AFTER + 1);
        assert!(!std::fs::read_to_string(f.0.dir.join("private/settings.list")).unwrap().contains("hunter"));
    }

    #[test]
    fn the_hud_shows_notices_fading_and_nothing_after_panic() {
        let mut rt = Runtime::with_modules(vec![
            crate::modules::hud::info(),
            Info::new("zoom", "Zoom", crate::Category::Render, "").bind("c"),
        ]);
        let f = Folder::new("hud");
        rt.tick(&f.0, 0);
        rt.registry.key("key.keyboard.c", true);
        rt.tick(&f.0, 1000);
        let hud = rt.hud(1000);
        assert_eq!(hud.modules, vec!["Zoom"]);
        assert_eq!(hud.notices, vec![("Zoom on".to_string(), NoticeKind::Good, 1.0)]);
        assert!(rt.hud(3750).notices[0].2 < 0.6, "it fades out");
        rt.tick(&f.0, 4100);
        assert!(rt.hud(4100).notices.is_empty(), "and goes");
        rt.registry.panic();
        assert_eq!(rt.hud(4200), Hud::default());
    }

    #[test]
    fn the_current_profile_follows_save_and_load() {
        let f = Folder::new("follow");
        let mut rt = Runtime::new();
        rt.tick(&f.0, 0);
        assert_eq!(rt.profile(), Some("Default"));
        rt.command(&f.0, "t sprint");
        rt.command(&f.0, "profile save pvp");
        ticks(&mut rt, &f.0, 3);
        assert_eq!(rt.profile(), Some("pvp"));
        assert!(rt.registry.is_on("sprint"));
        rt.command(&f.0, "profile delete pvp");
        ticks(&mut rt, &f.0, 3);
        assert_eq!(rt.profile(), Some("Default"));
    }
}
