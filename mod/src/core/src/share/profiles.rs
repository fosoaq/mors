//! The profiles: one text file each (`crate::profile`), what only this computer knows about them
//! (`profiles.list`), their earlier versions, and the ones from Mors as they came.
//!
//! What older readers don't know is written in a profile as comments, which they skip:
//!
//! ```text
//! # mors profile 1
//! # about: For fights.
//! # server: pvp.example.net
//! # hud: watermark 0 0 8 8 14 off
//! on better_chat
//! ```
//!
//! Passwords typed into modules are in the private file, by profile: one that was taken in from
//! somebody else never gets yours.

use super::{
    Profile, Shared,
    files::{self, BRIEF, How, WAIT},
    keep, unword, word,
};
use crate::{
    hud_layout::Layout,
    profile::{self, HEADER, Secret},
    registry::Friend,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// The profile used until another is chosen.
pub const DEFAULT_PROFILE: &str = "Default";
/// The largest file taken in as a profile.
const LARGEST: u64 = 1 << 20;
const VERSIONS: usize = 20;
/// Seconds of editing that make one earlier version.
const BURST: u64 = 600;
const SERVER: &str = "# server:";
const HUD: &str = "# hud:";
/// Stands for a profile as it came from Mors where an older launcher kept only its checksum.
pub(super) const NOT_KEPT: &str = "# not kept\n";

/// What the modules make of a profile: its lines, and the passwords kept apart from them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Content {
    pub lines: String,
    pub secrets: Vec<Secret>,
}

/// What the game runs on, read in one go.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// Moves whenever the player chooses a profile, the one in use too.
    pub chosen: u64,
    /// The profile to run on.
    pub name: String,
    /// It is not the current one: a server turned it on.
    pub by_server: bool,
    /// None: it was never written.
    pub content: Option<Content>,
    pub friends: Vec<Friend>,
}

/// What became of an automatic save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Done,
    /// The profile was changed or taken away meanwhile: that stands, and what was to be saved is
    /// an earlier version now.
    Changed,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Marks {
    current: Option<String>,
    chosen: u64,
    /// The profiles from Mors: the name Mors knows each by, and its name here (none: the player
    /// deleted it).
    mors: Vec<(String, Option<String>)>,
    unknown: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Keep {
    /// One earlier version for a burst of changes.
    Burst,
    Always,
}

/// Whether a file can have this name on every system.
pub fn valid_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.strip_prefix("COM").or(stem.strip_prefix("LPT")))
            .is_some_and(|n| n.chars().count() == 1 && n.chars().all(|c| c.is_ascii_digit() || "¹²³".contains(c)));
    !name.is_empty()
        && name.chars().count() <= 64
        && name.len() <= 200
        && name.trim() == name
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains(refused)
        && !device
}

fn refused(c: char) -> bool {
    c.is_control() || "/\\:*?\"<>|".contains(c)
}

/// `text` as a name a profile can have, with room for a number after it.
pub fn clean_name(text: &str) -> String {
    let spaced: String = text.chars().map(|c| if refused(c) { ' ' } else { c }).collect();
    let mut name = String::new();
    for c in spaced.split_whitespace().collect::<Vec<_>>().join(" ").trim_start_matches(['.', ' ']).chars().take(56) {
        if name.len() + c.len_utf8() <= 180 {
            name.push(c);
        }
    }
    let name = name.trim_end_matches(['.', ' ']);
    if valid_name(name) {
        name.to_owned()
    } else if name.is_empty() {
        "Profile".into()
    } else {
        format!("Profile {name}")
    }
}

/// What a profile from Mors is called here: `pvp` is PvP.
pub fn mors_name(name: &str) -> String {
    if name == "pvp" {
        return "PvP".into();
    }
    let spaced = name.replace(['-', '_'], " ");
    let mut letters = spaced.chars();
    clean_name(&letters.next().map(|c| c.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default())
}

/// A server's address as profiles keep it; none when it is not one.
fn server(text: &str) -> Option<String> {
    let t = text.trim().to_lowercase();
    let t = t.strip_suffix(":25565").unwrap_or(&t).trim_end_matches('.');
    (!t.is_empty() && !t.contains(|c: char| c.is_whitespace() || c.is_control())).then(|| t.to_owned())
}

/// Whether `address` (as joined) is the server `listed`, or one below its name: `eu.example.net`
/// is `example.net` too.
fn is_server(listed: &str, address: &str) -> bool {
    server(address).is_some_and(|a| {
        a == listed
            || a.strip_suffix(listed)
                .is_some_and(|rest| rest.ends_with('.') && !listed.starts_with(|c: char| c.is_ascii_digit()))
    })
}

fn comments(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim).filter(|l| l.starts_with('#') && *l != HEADER)
}

fn servers(text: &str) -> Vec<String> {
    comments(text).filter_map(|l| server(l.strip_prefix(SERVER)?)).collect()
}

fn hud(text: &str) -> Option<String> {
    let lines: Vec<&str> = comments(text).filter_map(|l| l.strip_prefix(HUD)).map(str::trim).collect();
    (!lines.is_empty()).then(|| lines.join("\n") + "\n")
}

/// The lines modules read, without friends: those have a list of their own.
pub(super) fn lines(text: &str) -> String {
    let all = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("friend "));
    all.map(|l| format!("{l}\n")).collect()
}

fn whole<'a>(comments: impl Iterator<Item = &'a str>, lines: &str) -> String {
    let mut text = format!("{HEADER}\n");
    for c in comments {
        text.push_str(c);
        text.push('\n');
    }
    text + lines
}

/// `text` with the comments that start with `mark` replaced by `with`.
fn marked(text: &str, mark: &str, with: impl Iterator<Item = String>) -> String {
    let new: Vec<String> = with.map(|w| format!("{mark} {w}")).collect();
    whole(comments(text).filter(|c| !c.starts_with(mark)).chain(new.iter().map(String::as_str)), &lines(text))
}

/// A profile's text in Mors' own form, and the passwords that were in it.
pub(super) fn taken_apart(text: &str) -> (String, Vec<Secret>) {
    let (clean, secrets) = profile::split_secrets(&lines(text));
    (whole(comments(text), &clean), secrets)
}

/// Whether two profiles set the same.
fn same(a: &str, b: &str) -> bool {
    let sorted = |t: &str| {
        let t = lines(t);
        let mut l: Vec<String> = t.lines().map(String::from).collect();
        l.sort();
        l
    };
    sorted(a) == sorted(b)
}

/// `text` if it is a profile this Mors reads.
fn readable(text: &str) -> Result<&str, String> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let first = text.lines().next().unwrap_or_default().trim();
    if first == HEADER {
        Ok(text)
    } else if first.strip_prefix("# mors profile ").is_some_and(|v| v.parse::<u32>().is_ok_and(|v| v > 1)) {
        Err("A newer version of Mors made that profile. Update Mors.".into())
    } else {
        Err("That is not a Mors profile.".into())
    }
}

fn seconds(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn no_profile(name: &str) -> String {
    crate::lang::trf("No profile {name}.", &[("name", name)])
}

impl Shared {
    /// The folder of the profile files: to open, or to drop one in.
    pub fn profiles_dir(&self) -> PathBuf {
        self.dir.join("profiles")
    }

    fn profile_path(&self, name: &str) -> PathBuf {
        self.profiles_dir().join(format!("{name}.mors"))
    }

    fn original_path(&self, name: &str) -> PathBuf {
        self.profiles_dir().join(".mors").join(format!("{name}.mors"))
    }

    fn versions_dir(&self, name: &str) -> PathBuf {
        self.profiles_dir().join(".versions").join(name)
    }

    /// Every profile's name and file, by name.
    pub(super) fn profile_files(&self) -> Vec<(String, PathBuf)> {
        let mut all: Vec<(String, PathBuf)> = fs::read_dir(self.profiles_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?.strip_suffix(".mors")?.to_owned();
                valid_name(&name).then(|| (name, e.path()))
            })
            .collect();
        all.sort_by_key(|(name, _)| (name.to_lowercase(), name.clone()));
        all
    }

    /// The text of the profile file `name`; none when there is none.
    fn profile_text(&self, name: &str) -> Result<Option<String>, String> {
        if !valid_name(name) {
            return Err(no_profile(name));
        }
        files::read(&self.profile_path(name))
    }

    // ---- the marks

    fn read_marks(&self) -> Result<Marks, files::Fault> {
        let mut marks = Marks::default();
        for line in files::read_list(&self.list("profiles"), "profiles")? {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                ["current", name, n] => {
                    marks.current = unword(name);
                    marks.chosen = n.parse().unwrap_or(0);
                }
                ["mors", from, name] => match unword(from).zip(files::unoption(name)) {
                    Some(mark) => marks.mors.push(mark),
                    None => marks.unknown.push(line),
                },
                _ => marks.unknown.push(line),
            }
        }
        Ok(marks)
    }

    /// The marks, to read: a damaged list is as none, its profiles are still there.
    fn marks(&self) -> Result<Marks, String> {
        match self.read_marks() {
            Err(f) if f.damaged => Ok(Marks::default()),
            other => other.map_err(String::from),
        }
    }

    fn change_marks<R>(&self, f: impl FnOnce(&mut Marks) -> R) -> Result<R, String> {
        let path = self.list("profiles");
        let before = match self.read_marks() {
            Err(fault) if fault.damaged => files::aside(&path).map(|()| Marks::default())?,
            other => other?,
        };
        let mut now = before.clone();
        let out = f(&mut now);
        if now != before {
            let mut text = files::head("profiles");
            if let Some(name) = &now.current {
                text.push_str(&format!("current {} {}\n", word(name), now.chosen));
            }
            for (from, name) in &now.mors {
                text.push_str(&format!("mors {} {}\n", word(from), files::option(name.as_deref())));
            }
            keep(&mut text, &now.unknown);
            files::put(&path, &text, How::Safe)?;
        }
        Ok(out)
    }

    fn current_of(&self, marks: &Marks) -> String {
        marks
            .current
            .clone()
            .filter(|c| valid_name(c) && self.profile_path(c).is_file())
            .unwrap_or_else(|| DEFAULT_PROFILE.into())
    }

    // ---- reading

    /// Every profile, the ones from Mors first. The current one is there even before it was
    /// first written.
    pub fn profiles(&self) -> Result<Vec<Profile>, String> {
        let _lock = self.read_lock(WAIT)?;
        let marks = self.marks()?;
        let current = self.current_of(&marks);
        let mut all = Vec::new();
        for (name, path) in self.profile_files() {
            // One that is no text is not a profile; the others still are.
            let Ok(Some(text)) = files::read(&path) else { continue };
            let from = marks.mors.iter().find(|(_, n)| n.as_ref() == Some(&name)).map(|(from, _)| from);
            let original = from.and_then(|f| self.from_mors(f)).filter(|t| t != NOT_KEPT);
            let text = taken_apart(&text).0;
            all.push(Profile {
                current: name == current,
                from_mors: from.is_some(),
                changed: from.is_some() && original.is_none_or(|o| !same(&o, &text)),
                servers: servers(&text),
                own_hud: hud(&text).is_some(),
                name,
                text,
            });
        }
        if !all.iter().any(|p| p.current) {
            all.push(Profile { name: current, text: format!("{HEADER}\n"), current: true, ..Default::default() });
        }
        all.sort_by_key(|p| (!p.from_mors, p.name.to_lowercase()));
        Ok(all)
    }

    /// The profile to run on: the one for `server` when that is given and has one; else `on`,
    /// taken up by itself at choice number `.1`, until it goes or the player chooses again; else
    /// the current one. Does not wait long: for the tick.
    pub(crate) fn state(&self, on: Option<(&str, u64)>, address: Option<&str>) -> Result<State, String> {
        let _lock = self.read_lock(BRIEF)?;
        let marks = self.marks()?;
        let current = self.current_of(&marks);
        let for_server = address.and_then(|a| {
            let serves = |name: &str| {
                files::read(&self.profile_path(name))
                    .ok()
                    .flatten()
                    .is_some_and(|t| servers(&t).iter().any(|s| is_server(s, a)))
            };
            if serves(&current) {
                return Some(current.clone());
            }
            self.profile_files().into_iter().map(|(name, _)| name).find(|name| serves(name))
        });
        let kept = on
            .filter(|(name, n)| *n == marks.chosen && self.profile_path(name).is_file())
            .map(|(name, _)| name.to_owned());
        let name = for_server.or(kept).unwrap_or_else(|| current.clone());
        Ok(State {
            by_server: name != current,
            chosen: marks.chosen,
            content: self.content(&name)?,
            name,
            friends: self.read_friends()?.0,
        })
    }

    fn content(&self, name: &str) -> Result<Option<Content>, String> {
        let Some(text) = self.profile_text(name)? else { return Ok(None) };
        let secrets = match files::read_secrets(&self.private("settings"), 3) {
            Err(f) if f.damaged => Vec::new(),
            other => other?,
        };
        let mut secrets: Vec<Secret> = secrets
            .into_iter()
            .filter(|(of, _)| of[0] == name)
            .map(|(of, value)| Secret { module: of[1].clone(), setting: of[2].clone(), value })
            .collect();
        secrets.sort();
        Ok(Some(Content { lines: lines(&text), secrets }))
    }

    // ---- writing

    /// Puts a profile's text in place, what it was before kept among its earlier versions.
    fn put_profile(&self, name: &str, text: &str, how: How, keep: Keep) -> Result<(), String> {
        let path = self.profile_path(name);
        if let Some(was) = files::read(&path)? {
            if was == text {
                return Ok(());
            }
            let written = fs::metadata(&path).and_then(|m| m.modified()).map_or(0, seconds);
            // Not being able to keep the old one is no reason to lose the new one.
            let _ = self.keep_version(name, &was, written, keep);
        }
        files::put(&path, text, how)
    }

    fn version_files(&self, name: &str) -> Vec<(u64, PathBuf)> {
        let mut all: Vec<(u64, PathBuf)> = fs::read_dir(self.versions_dir(name))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some((e.file_name().to_str()?.strip_suffix(".mors")?.parse().ok()?, e.path())))
            .collect();
        all.sort_by(|a, b| b.cmp(a));
        all
    }

    fn keep_version(&self, name: &str, text: &str, written: u64, keep: Keep) -> Result<(), String> {
        let text = taken_apart(text).0;
        let all = self.version_files(name);
        if keep == Keep::Burst {
            // When one was last kept, which is not when its text was written.
            let last =
                all.iter().filter_map(|(_, p)| fs::metadata(p).and_then(|m| m.modified()).ok()).map(seconds).max();
            if last.is_some_and(|l| l.abs_diff(seconds(SystemTime::now())) < BURST) {
                return Ok(());
            }
        }
        if all.first().is_some_and(|(_, p)| files::read(p).ok().flatten().as_deref() == Some(&text)) {
            return Ok(());
        }
        let at = (written..).find(|t| !all.iter().any(|(a, _)| a == t)).unwrap_or(written);
        files::put(&self.versions_dir(name).join(format!("{at}.mors")), &text, How::Plain)?;
        for (_, old) in self.version_files(name).into_iter().skip(VERSIONS) {
            let _ = fs::remove_file(old);
        }
        Ok(())
    }

    /// The passwords of `name`: `change` gets them as they are.
    fn change_secrets(&self, name: &str, change: impl FnOnce(&mut Vec<Secret>)) -> Result<(), String> {
        let path = self.private("settings");
        let (mine, mut all): (files::Secrets, files::Secrets) =
            files::secrets_to_change(&path, 3)?.into_iter().partition(|(of, _)| of[0] == name);
        let mut mine: Vec<Secret> = mine
            .into_iter()
            .map(|(of, value)| Secret { module: of[1].clone(), setting: of[2].clone(), value })
            .collect();
        mine.sort();
        let before = mine.clone();
        change(&mut mine);
        mine.sort();
        if mine == before {
            return Ok(());
        }
        all.extend(mine.into_iter().map(|s| (vec![name.to_owned(), s.module, s.setting], s.value)));
        files::put_secrets(&path, &all)
    }

    /// Sets those given, the others stay.
    fn add_secrets(&self, name: &str, new: Vec<Secret>) -> Result<(), String> {
        if new.is_empty() {
            return Ok(());
        }
        self.change_secrets(name, |all| {
            all.retain(|s| !new.iter().any(|n| n.module == s.module && n.setting == s.setting));
            all.extend(new);
        })
    }

    /// Writes what the game runs on into `name`, if that still is as the game read it (`base`;
    /// none: never written). Does not wait long.
    pub(crate) fn autosave(&self, name: &str, base: Option<&Content>, now: &Content) -> Result<Saved, String> {
        let _lock = self.lock(BRIEF)?;
        let there = self.content(name)?;
        if there.as_ref() != base {
            self.keep_version(name, &whole(std::iter::empty(), &now.lines), seconds(SystemTime::now()), Keep::Always)?;
            return Ok(Saved::Changed);
        }
        self.change_secrets(name, |all| *all = now.secrets.clone())?;
        let text = self.profile_text(name)?.unwrap_or_default();
        self.put_profile(name, &whole(comments(&text), &now.lines), How::Plain, Keep::Burst)?;
        Ok(Saved::Done)
    }

    /// Writes what the game runs on into `name`, new or not, and makes it the current profile.
    pub(crate) fn save_as(&self, name: &str, now: &Content) -> Result<(), String> {
        if !valid_name(name) {
            return Err("A profile can't have that name.".into());
        }
        let _lock = self.lock(WAIT)?;
        self.change_secrets(name, |all| *all = now.secrets.clone())?;
        let text = self.profile_text(name)?.unwrap_or_default();
        self.put_profile(name, &whole(comments(&text), &now.lines), How::Safe, Keep::Always)?;
        self.choose(name)
    }

    fn choose(&self, name: &str) -> Result<(), String> {
        self.change_marks(|m| {
            m.current = Some(name.to_owned());
            m.chosen += 1;
        })
    }

    /// Makes a profile the current one; the open game takes it up by itself.
    pub fn use_profile(&self, name: &str) -> Result<(), String> {
        let _lock = self.lock(WAIT)?;
        if self.profile_text(name)?.is_none() && name != DEFAULT_PROFILE {
            return Err(no_profile(name));
        }
        self.choose(name)
    }

    /// Writes a profile, the text it had before kept among its earlier versions.
    pub fn write_profile(&self, name: &str, text: &str) -> Result<(), String> {
        if !valid_name(name) {
            return Err("A profile can't have that name.".into());
        }
        let (text, secrets) = taken_apart(readable(text)?);
        let _lock = self.lock(WAIT)?;
        self.add_secrets(name, secrets)?;
        self.put_profile(name, &text, How::Safe, Keep::Burst)
    }

    /// The text of a profile to copy or to change: one never written is the defaults.
    fn text_of(&self, name: &str) -> Result<String, String> {
        match self.profile_text(name)? {
            Some(text) => Ok(text),
            None if name == self.current_of(&self.marks()?) => Ok(format!("{HEADER}\n")),
            None => Err(no_profile(name)),
        }
    }

    fn taken(&self, name: &str) -> bool {
        // The disk may know two spellings as one name, however it compares them.
        self.profile_path(name).exists()
            || self.profile_files().iter().any(|(n, _)| n.to_lowercase() == name.to_lowercase())
    }

    fn free_name(&self, near: &str) -> String {
        let base = clean_name(near);
        (1..)
            .map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") })
            .find(|n| !self.taken(n))
            .unwrap_or(base)
    }

    /// A new profile copied from another, under a free name near `name`: its name.
    pub fn copy_profile(&self, from: &str, name: &str) -> Result<String, String> {
        let _lock = self.lock(WAIT)?;
        let (text, inside) = taken_apart(&self.text_of(from)?);
        let name = self.free_name(name);
        let secrets = self.content(from)?.unwrap_or_default().secrets;
        self.change_secrets(&name, |all| *all = secrets)?;
        self.add_secrets(&name, inside)?;
        self.put_profile(&name, &text, How::Safe, Keep::Always)?;
        Ok(name)
    }

    pub fn rename_profile(&self, from: &str, to: &str) -> Result<(), String> {
        let to = to.trim();
        if !valid_name(to) {
            return Err("A profile can't have that name.".into());
        }
        let _lock = self.lock(WAIT)?;
        if from == to {
            return Ok(());
        }
        let text = self.text_of(from)?;
        let respelled = from.to_lowercase() == to.to_lowercase();
        if !respelled && self.taken(to) {
            return Err(crate::lang::trf("There is a profile {name} already.", &[("name", to)]));
        }
        let secrets = self.content(from)?.unwrap_or_default().secrets;
        // The new one whole before the old one goes: whenever this stops, nothing is lost.
        self.change_secrets(to, |all| *all = secrets)?;
        let (old, new) = (self.profile_path(from), self.profile_path(to));
        if respelled && old.exists() {
            fs::rename(&old, &new).map_err(|e| files::said(&new, &e))?;
        } else {
            files::put(&new, &text, How::Safe)?;
        }
        let current = self.current_of(&self.marks()?) == from || self.marks()?.current.as_deref() == Some(from);
        self.change_marks(|m| {
            if current {
                m.current = Some(to.to_owned());
            }
            for (_, name) in m.mors.iter_mut().filter(|(_, n)| n.as_deref() == Some(from)) {
                *name = Some(to.to_owned());
            }
        })?;
        if !respelled {
            match fs::remove_file(&old) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(files::said(&old, &e)),
                _ => {}
            }
            // Those a deleted profile of that name left behind are not this one's.
            let _ = fs::remove_dir_all(self.versions_dir(to));
        }
        let _ = fs::rename(self.versions_dir(from), self.versions_dir(to));
        self.change_secrets(from, Vec::clear)
    }

    /// Takes a profile away; its text stays among the earlier versions of its name.
    pub fn delete_profile(&self, name: &str) -> Result<(), String> {
        let _lock = self.lock(WAIT)?;
        let text = self.profile_text(name)?.ok_or_else(|| no_profile(name))?;
        self.keep_version(name, &text, seconds(SystemTime::now()), Keep::Always)?;
        let path = self.profile_path(name);
        fs::remove_file(&path).map_err(|e| files::said(&path, &e))?;
        self.change_marks(|m| {
            if m.current.as_deref() == Some(name) {
                m.current = None;
            }
            for (_, n) in m.mors.iter_mut().filter(|(_, n)| n.as_deref() == Some(name)) {
                *n = None;
            }
        })?;
        self.change_secrets(name, Vec::clear)
    }

    /// The servers a profile turns on at by itself.
    pub fn set_profile_servers(&self, name: &str, servers: &[String]) -> Result<(), String> {
        let mut all: Vec<String> = Vec::new();
        for s in servers.iter().filter(|s| !s.trim().is_empty()) {
            let s = server(s).ok_or_else(|| format!("{} is not a server's address.", s.trim()))?;
            if !all.contains(&s) {
                all.push(s);
            }
        }
        let _lock = self.lock(WAIT)?;
        let text = marked(&self.text_of(name)?, SERVER, all.into_iter());
        self.put_profile(name, &text, How::Safe, Keep::Burst)
    }

    // ---- the HUD's layout

    fn common_hud(&self) -> PathBuf {
        self.dir.join("hud.txt")
    }

    /// The HUD layout `profile` shows, its own or the one for all; none when nothing was moved yet.
    pub fn hud(&self, profile: &str) -> Result<Option<String>, String> {
        let _lock = self.read_lock(WAIT)?;
        match self.profile_text(profile)?.as_deref().and_then(hud) {
            Some(own) => Ok(Some(own)),
            None => files::read(&self.common_hud()),
        }
    }

    /// Keeps the layout the player made in `profile`: there if it has its own, else for all.
    pub fn save_hud(&self, profile: &str, layout: &str) -> Result<(), String> {
        let _lock = self.lock(WAIT)?;
        match self.profile_text(profile)? {
            Some(text) if hud(&text).is_some() => {
                self.put_profile(profile, &with_hud(&text, layout), How::Plain, Keep::Burst)
            }
            _ => files::put(&self.common_hud(), layout, How::Plain),
        }
    }

    /// Gives a profile a HUD layout of its own (it starts as the one for all), or takes it away.
    pub fn set_profile_hud(&self, name: &str, own: bool) -> Result<(), String> {
        let _lock = self.lock(WAIT)?;
        let text = self.text_of(name)?;
        let now = match (own, hud(&text).is_some()) {
            (true, false) => with_hud(
                &text,
                &files::read(&self.common_hud())?
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| Layout::default().save()),
            ),
            (false, true) => marked(&text, HUD, std::iter::empty()),
            _ => return Ok(()),
        };
        self.put_profile(name, &now, How::Safe, Keep::Burst)
    }

    // ---- files to and from others

    /// Takes in a profile file the player picked or dropped: its name.
    pub fn import_profile(&self, file: &Path) -> Result<String, String> {
        let ending = file.extension().map(|e| e.to_string_lossy().to_lowercase());
        if !matches!(ending.as_deref(), Some("mors" | "txt")) {
            return Err("A profile is a .mors file.".into());
        }
        let text = files::read_small(file, LARGEST)?;
        // Whoever made it: their passwords and friends are not the player's.
        let text = taken_apart(readable(&text)?).0;
        let _lock = self.lock(WAIT)?;
        let name = self.free_name(&file.file_stem().unwrap_or_default().to_string_lossy());
        self.change_secrets(&name, Vec::clear)?;
        self.put_profile(&name, &text, How::Safe, Keep::Always)?;
        Ok(name)
    }

    /// A profile as a file to send: no passwords, keys shared with others, or friends in it.
    pub fn export_profile(&self, name: &str) -> Result<String, String> {
        let _lock = self.read_lock(WAIT)?;
        Ok(taken_apart(&self.text_of(name)?).0)
    }

    // ---- earlier versions

    /// When a profile's earlier versions were written (Unix seconds), newest first.
    pub fn profile_versions(&self, name: &str) -> Vec<u64> {
        if valid_name(name) { self.version_files(name).into_iter().map(|(at, _)| at).collect() } else { Vec::new() }
    }

    /// Brings an earlier version back (the present one becomes an earlier version).
    pub fn restore_profile(&self, name: &str, version: u64) -> Result<(), String> {
        let _lock = self.lock(WAIT)?;
        self.text_of(name)?;
        let gone = || "That earlier version is gone.".to_owned();
        let (_, path) = self.version_files(name).into_iter().find(|(at, _)| *at == version).ok_or_else(gone)?;
        let text = files::read(&path)?.ok_or_else(gone)?;
        self.put_profile(name, readable(&text)?, How::Safe, Keep::Always)
    }

    // ---- the profiles from Mors

    /// The last text of a profile from Mors that was taken (by the name Mors knows it by).
    pub fn from_mors(&self, name: &str) -> Option<String> {
        valid_name(name).then(|| files::read(&self.original_path(name)).ok().flatten()).flatten()
    }

    /// Takes a new text of a profile from Mors: whether the profile here is that now. One the
    /// player changed or deleted stays so.
    pub fn take_from_mors(&self, name: &str, text: &str) -> Result<bool, String> {
        if !valid_name(name) {
            return Err(crate::lang::trf("{name} is no name for a profile.", &[("name", name)]));
        }
        let new = taken_apart(readable(text)?).0;
        let _lock = self.lock(WAIT)?;
        let marks = match self.read_marks() {
            Err(f) if f.damaged => Marks::default(),
            other => other?,
        };
        let had = self.from_mors(name).filter(|t| t != NOT_KEPT);
        let mark = marks.mors.iter().find(|(from, _)| from == name).map(|(_, here)| here.clone());
        let taken = match mark {
            Some(None) => false,
            Some(Some(here)) => match self.profile_text(&here)? {
                Some(now) if had.is_some_and(|h| same(&h, &now)) || same(&new, &now) => {
                    self.put_profile(&here, &with_own(&new, &now), How::Safe, Keep::Always)?;
                    true
                }
                _ => false,
            },
            None => {
                let here = self.place(&mors_name(name), &format!("Mors {}", mors_name(name)), &new)?;
                self.change_marks(|m| {
                    m.mors.push((name.to_owned(), Some(here.clone())));
                    // A new player starts with Mors' default.
                    if name == "default" && m.current.is_none() && here == DEFAULT_PROFILE {
                        m.current = Some(here);
                    }
                })?;
                true
            }
        };
        // Last: until it is there, the next sync does this again.
        files::put(&self.original_path(name), text, How::Safe)?;
        Ok(taken)
    }

    /// Gives up the player's changes to a profile from Mors (they become an earlier version).
    pub fn back_to_mors(&self, name: &str) -> Result<(), String> {
        let _lock = self.lock(WAIT)?;
        let now = self.profile_text(name)?.ok_or_else(|| no_profile(name))?;
        let marks = self.marks()?;
        let (from, _) =
            marks.mors.iter().find(|(_, n)| n.as_deref() == Some(name)).ok_or("That profile is not from Mors.")?;
        let had = self
            .from_mors(from)
            .filter(|t| t != NOT_KEPT)
            .ok_or("Mors' version is not here yet: go online and try again.")?;
        self.put_profile(name, &with_own(&taken_apart(readable(&had)?).0, &now), How::Safe, Keep::Always)
    }

    /// A profile with this text under `name`, else `other`, else numbers: the first that is free
    /// or already says the same. Under the lock.
    pub(super) fn place(&self, name: &str, other: &str, text: &str) -> Result<String, String> {
        let names = [name.to_owned(), other.to_owned()].into_iter().chain((2..).map(|n| format!("{other} {n}")));
        for name in names.map(|n| if valid_name(&n) { n } else { clean_name(&n) }) {
            if !self.taken(&name) {
                files::put(&self.profile_path(&name), text, How::Safe)?;
                return Ok(name);
            }
            if self.profile_text(&name)?.is_some_and(|t| taken_apart(&t).0 == text) {
                return Ok(name);
            }
        }
        Err("No free name.".into())
    }

    /// What migration learns from the older files: the passwords of a profile just placed, which
    /// ones are from Mors, and the current one unless one was chosen here already.
    pub(super) fn placed(&self, name: &str, secrets: Vec<Secret>) -> Result<(), String> {
        self.add_secrets(name, secrets)
    }

    pub(super) fn mark_mors(&self, from: &str, here: &str, original: &str) -> Result<(), String> {
        if self.from_mors(from).is_none() {
            files::put(&self.original_path(from), original, How::Safe)?;
        }
        self.change_marks(|m| {
            if !m.mors.iter().any(|(f, _)| f == from) {
                m.mors.push((from.to_owned(), Some(here.to_owned())));
            }
        })
    }

    pub(super) fn mark_current(&self, name: &str) -> Result<(), String> {
        self.change_marks(|m| {
            if m.current.is_none() {
                m.current = Some(name.to_owned());
            }
        })
    }
}

fn with_hud(text: &str, layout: &str) -> String {
    marked(text, HUD, layout.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from))
}

/// `text` with the servers and the HUD layout the player gave the profile that says `now`.
fn with_own(text: &str, now: &str) -> String {
    let mut out = text.to_owned();
    let own = servers(now);
    if !own.is_empty() {
        out = marked(&out, SERVER, own.into_iter());
    }
    match hud(now) {
        Some(layout) => with_hud(&out, &layout),
        None => out,
    }
}
