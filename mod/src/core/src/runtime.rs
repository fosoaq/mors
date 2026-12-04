//! The client's running state, one for the game: the registry with every module, the profile it
//! loads and keeps written, the notices on the HUD. The game side calls it from its hooks.

use crate::{
    command,
    module::Info,
    modules::States,
    profile::{self, Store},
    registry::{NoticeKind, Registry},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

pub const VERSION: &str = "0.14.0";

/// The profile used until another is loaded or saved.
pub const DEFAULT_PROFILE: &str = "default";
/// Where the store keeps the current profile's name (a name no profile can have).
const CURRENT: &str = ".current";
/// Ticks after the last change before the profile is written (a second).
const SAVE_AFTER: u32 = 20;
/// How long a notice stays, and its fade at the end (ms).
const NOTICE_MS: u64 = 3000;
const FADE_MS: u64 = 500;
const NOTICES: usize = 5;

/// Every module Mors has, in menu order.
pub fn modules() -> Vec<Info> {
    crate::modules::all()
}

/// Profiles as files in the mod's data folder: `profiles/<name>.txt`.
pub struct FsStore {
    dir: PathBuf,
}

impl FsStore {
    pub fn new(data_dir: &Path) -> FsStore {
        FsStore { dir: data_dir.join("profiles") }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.txt"))
    }
}

impl Store for FsStore {
    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.path(name)).ok()
    }

    fn write(&mut self, name: &str, text: &str) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let path = self.path(name);
        let partial = path.with_extension("partial");
        fs::write(&partial, text).and_then(|()| fs::rename(&partial, &path)).map_err(|e| e.to_string())
    }

    fn delete(&mut self, name: &str) -> Result<(), String> {
        fs::remove_file(self.path(name)).map_err(|_| format!("No profile {name}."))
    }

    fn list(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter_map(|n| n.strip_suffix(".txt").map(String::from))
            .filter(|n| !n.starts_with('.'))
            .collect();
        names.sort();
        names
    }
}

/// The current profile's name.
pub fn current(store: &dyn Store) -> String {
    store
        .read(CURRENT)
        .map(|s| s.trim().to_owned())
        .filter(|s| profile::valid_name(s))
        .unwrap_or_else(|| DEFAULT_PROFILE.into())
}

pub fn set_current(store: &mut dyn Store, name: &str) {
    let _ = store.write(CURRENT, name);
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
    loaded: bool,
    unsaved: Option<u32>,
    passthrough: bool,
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
        Runtime { registry: Registry::new(infos), modules: States::default(), notices: Vec::new(), loaded: false, unsaved: None, passthrough: false }
    }

    /// Once a tick: loads the profile the first time, writes it a second after changes, turns
    /// the registry's notices into HUD notices.
    pub fn tick(&mut self, store: &mut dyn Store, now_ms: u64) {
        if !self.loaded {
            self.loaded = true;
            if let Some(text) = store.read(&current(store)) {
                for warning in profile::load(&mut self.registry, &text) {
                    self.notices.push((format!("Profile: {warning}"), NoticeKind::Warn, now_ms));
                }
            }
            self.registry.take_dirty();
            self.registry.take_changes();
        }
        if self.registry.take_dirty() {
            self.unsaved = Some(0);
        }
        // Panic turns everything off for this run only: saved, it would last past it.
        if self.registry.panicked() {
            self.unsaved = None;
        }
        if let Some(ticks) = self.unsaved.as_mut() {
            *ticks += 1;
            if *ticks >= SAVE_AFTER {
                self.unsaved = None;
                let name = current(store);
                if let Err(e) = store.write(&name, &profile::save(&self.registry)) {
                    self.notices.push((format!("The profile was not saved: {e}"), NoticeKind::Bad, now_ms));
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

    /// A `.` command; the lines for chat.
    pub fn command(&mut self, store: &mut dyn Store, line: &str) -> Vec<String> {
        command::run(&mut self.registry, store, line)
    }

    pub fn hud(&self, now_ms: u64) -> Hud {
        let r = &self.registry;
        if r.panicked() || !r.is_on("hud") {
            return Hud::default();
        }
        let modules = r
            .infos()
            // The HUD and the title screen are always on: not worth a line.
            .filter(|(i, m)| m.id != "hud" && m.id != crate::modules::title_screen::ID && r.state(*i).on && !r.state(*i).hidden)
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

    #[test]
    fn the_profile_loads_once_and_is_written_a_second_after_a_change() {
        let dir = std::env::temp_dir().join(format!("mors-rt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut store = FsStore::new(&dir);
        let mut rt = Runtime::new();
        rt.tick(&mut store, 0);
        assert!(store.list().is_empty(), "nothing to save yet");
        let hud = rt.registry.index("hud").unwrap();
        rt.registry.set_text(hud, "watermark", "off").unwrap();
        for t in 0..SAVE_AFTER - 1 {
            rt.tick(&mut store, t as u64);
            assert!(store.read("default").is_none());
        }
        rt.tick(&mut store, 99);
        assert!(store.read("default").unwrap().contains("set hud watermark off"));

        let mut again = Runtime::new();
        again.tick(&mut store, 0);
        assert!(!again.registry.bool("hud", "watermark"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn panic_is_never_saved() {
        let dir = std::env::temp_dir().join(format!("mors-rt-panic-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut store = FsStore::new(&dir);
        let mut rt = Runtime::new();
        rt.tick(&mut store, 0);
        let sprint = rt.registry.index("sprint").unwrap();
        rt.registry.set_on(sprint, true);
        for t in 0..SAVE_AFTER * 2 {
            rt.tick(&mut store, u64::from(t));
        }
        let saved = store.read("default").unwrap();
        rt.registry.panic();
        for t in 0..SAVE_AFTER * 3 {
            rt.tick(&mut store, u64::from(t));
        }
        // The next start is as it was before.
        assert_eq!(store.read("default").unwrap(), saved);
        let mut again = Runtime::new();
        again.tick(&mut store, 0);
        assert!(again.registry.is_on("sprint"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_hud_shows_notices_fading_and_nothing_after_panic() {
        let mut rt = Runtime::with_modules(vec![
            crate::modules::hud::info(),
            Info::new("zoom", "Zoom", crate::Category::Render, "").bind("c"),
        ]);
        let dir = std::env::temp_dir().join(format!("mors-rt2-{}", std::process::id()));
        let mut store = FsStore::new(&dir);
        rt.tick(&mut store, 0);
        rt.registry.key("key.keyboard.c", true);
        rt.tick(&mut store, 1000);
        let hud = rt.hud(1000);
        assert_eq!(hud.modules, vec!["Zoom"]);
        assert_eq!(hud.notices, vec![("Zoom on".to_string(), NoticeKind::Good, 1.0)]);
        assert!(rt.hud(3750).notices[0].2 < 0.6, "it fades out");
        rt.tick(&mut store, 4100);
        assert!(rt.hud(4100).notices.is_empty(), "and goes");
        rt.registry.panic();
        assert_eq!(rt.hud(4200), Hud::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_current_profile_follows_save_and_load() {
        let dir = std::env::temp_dir().join(format!("mors-rt3-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut store = FsStore::new(&dir);
        let mut rt = Runtime::new();
        assert_eq!(current(&store), "default");
        rt.command(&mut store, "profile save pvp");
        assert_eq!(current(&store), "pvp");
        assert_eq!(store.list(), vec!["pvp"], "the current-profile note is not a profile");
        fs::remove_dir_all(dir).unwrap();
    }
}
