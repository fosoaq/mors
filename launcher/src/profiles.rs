//! Mors' profiles in the game's instance (`horizon-mods/.horizon-mod-data/mors/profiles/<name>.txt`,
//! the one the game starts with named in `.current.txt`), and the profiles from Mors: kept in
//! Mors' repository (`profiles/`, listed in a signed `index.json`), brought in as `mors-<name>.txt`.
//! A profile from Mors the player changed is theirs from then on: updates leave it alone.

use crate::{github, manifest};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// What `index.json` lists for each profile from Mors.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Listed {
    pub name: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Index {
    pub profiles: Vec<Listed>,
}

/// What the launcher last wrote of each profile from Mors (file name → sha256).
#[derive(Debug, Default, Serialize, Deserialize)]
struct Official {
    files: BTreeMap<String, String>,
}

pub fn dir(instance_home: &Path) -> PathBuf {
    instance_home.join("horizon-mods/.horizon-mod-data/mors/profiles")
}

fn official(dir: &Path) -> Official {
    fs::read(dir.join(".official.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn sha(bytes: &[u8]) -> String {
    github::hex(&Sha256::digest(bytes))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    /// The name the game takes (the file's name without `.txt`).
    pub name: String,
    pub from_mors: bool,
    /// A profile from Mors the player changed: updates leave it alone.
    pub changed: bool,
    pub text: String,
}

impl Profile {
    /// The name as shown: `mors-pvp` → `PvP`-like words from the name.
    pub fn title(&self) -> String {
        let base = self.name.strip_prefix("mors-").unwrap_or(&self.name);
        words(base)
    }

    /// `# about: …` lines.
    pub fn about(&self) -> String {
        self.text.lines().filter_map(|l| l.trim().strip_prefix("# about:")).map(str::trim).collect::<Vec<_>>().join(" ")
    }

    /// Modules the profile turns on.
    pub fn on(&self) -> Vec<String> {
        self.lines("on ").map(|l| words(l)).collect()
    }

    /// Modules on keys: (module, key, hold).
    pub fn binds(&self) -> Vec<(String, String, bool)> {
        self.lines("bind ")
            .filter_map(|l| {
                let mut p = l.split_whitespace();
                let (id, key, mode) = (p.next()?, p.next()?, p.next().unwrap_or("toggle"));
                (key != "none").then(|| (words(id), key_words(key), mode == "hold"))
            })
            .collect()
    }

    /// How many settings it changes.
    pub fn settings(&self) -> usize {
        self.lines("set ").count()
    }

    fn lines<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.text.lines().filter_map(move |l| l.trim().strip_prefix(prefix))
    }
}

/// A module as Mors defines it (`assets/modules.json`, made from Mors' own sources by
/// `cargo run --example modules_json` in mod/src/core).
#[derive(Clone, Debug, Deserialize)]
pub struct Module {
    pub id: String,
    pub name: String,
    pub help: String,
    pub category: String,
    /// On before a profile says otherwise.
    pub on: bool,
    /// Its default key (`key.keyboard.r`).
    pub bind: Option<String>,
    pub hold: bool,
    pub hidden: bool,
    pub settings: Vec<SettingInfo>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SettingInfo {
    pub id: String,
    pub name: String,
    pub help: String,
    pub unit: String,
    pub default: String,
}

/// Every module, in Mors' own order.
pub fn modules() -> &'static [Module] {
    static ALL: std::sync::OnceLock<Vec<Module>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("../assets/modules.json")).unwrap_or_default())
}

/// What a profile makes of one module: on or off, its key, its settings that differ.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub id: String,
    pub on: bool,
    /// The key and whether it is held.
    pub bind: Option<(String, bool)>,
    /// (setting, value) the profile changes.
    pub changed: Vec<(String, String)>,
}

impl State {
    /// Something in it differs from doing nothing: on, on a key, or changed.
    pub fn used(&self) -> bool {
        self.on || self.bind.is_some() || !self.changed.is_empty()
    }
}

/// Every module as the profile `text` leaves it, over the modules' defaults (as the game reads
/// a profile: `profile::load` in Mors' core).
pub fn states(text: &str) -> Vec<State> {
    let mut out: Vec<State> = modules()
        .iter()
        .map(|m| State { id: m.id.clone(), on: m.on, bind: m.bind.clone().map(|k| (k, m.hold)), changed: Vec::new() })
        .collect();
    let index: BTreeMap<String, usize> = out.iter().enumerate().map(|(i, s)| (s.id.clone(), i)).collect();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut w = line.splitn(4, ' ');
        let (verb, id) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
        let Some(&i) = index.get(id) else { continue };
        match verb {
            "on" => out[i].on = true,
            "off" => out[i].on = false,
            "bind" => {
                let key = w.next().unwrap_or("none");
                let hold = w.next() == Some("hold");
                out[i].bind = (key != "none").then(|| (full_key(key), hold));
            }
            "set" => {
                let (k, v) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
                out[i].changed.retain(|(s, _)| s != k);
                out[i].changed.push((k.to_owned(), v.to_owned()));
            }
            _ => {}
        }
    }
    out
}

/// A key as profiles may write it (`r`, `rshift`, `key.keyboard.r`) in the game's full form.
fn full_key(k: &str) -> String {
    let k = k.to_ascii_lowercase();
    if k.starts_with("key.") {
        return k;
    }
    match k.as_str() {
        "rshift" => "key.keyboard.right.shift".into(),
        "lshift" => "key.keyboard.left.shift".into(),
        "ralt" => "key.keyboard.right.alt".into(),
        "lalt" => "key.keyboard.left.alt".into(),
        "rctrl" => "key.keyboard.right.control".into(),
        "lctrl" => "key.keyboard.left.control".into(),
        _ if k.starts_with("mouse") => format!("key.mouse.{}", &k[5..]),
        _ => format!("key.keyboard.{k}"),
    }
}

/// `kill_aura` → `Kill Aura`.
pub fn words(id: &str) -> String {
    id.split(['_', '-'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `key.keyboard.left.alt` → `Left Alt`, `key.keyboard.r` → `R`.
pub fn key_words(key: &str) -> String {
    if let Some(m) = key.strip_prefix("key.mouse.") {
        return match m {
            "left" => "Mouse 1".into(),
            "right" => "Mouse 2".into(),
            "middle" => "Mouse 3".into(),
            n => format!("Mouse {n}"),
        };
    }
    let k = key.strip_prefix("key.keyboard.").unwrap_or(key);
    match k {
        "rshift" | "right.shift" => "Right Shift".into(),
        "lalt" | "left.alt" => "Left Alt".into(),
        _ if k.len() == 1 => k.to_uppercase(),
        _ if k.starts_with('f') && k[1..].parse::<u8>().is_ok() => k.to_uppercase(),
        _ if k.starts_with("keypad.") => format!("Num {}", &k[7..]),
        _ => k.split('.').map(|w| words(w)).collect::<Vec<_>>().join(" "),
    }
}

/// The profiles in the instance, and the one the game starts with.
pub fn local(instance_home: &Path) -> (Vec<Profile>, String) {
    let dir = dir(instance_home);
    let marks = official(&dir).files;
    let mut list: Vec<Profile> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let name = file.strip_suffix(".txt")?.to_owned();
            if name.starts_with('.') {
                return None;
            }
            let text = fs::read_to_string(e.path()).ok()?;
            let mark = marks.get(&file);
            Some(Profile { from_mors: mark.is_some(), changed: mark.is_some_and(|m| *m != sha(text.as_bytes())), name, text })
        })
        .collect();
    list.sort_by(|a, b| (!a.from_mors, &a.name).cmp(&(!b.from_mors, &b.name)));
    let current = fs::read_to_string(dir.join(".current.txt")).map(|s| s.trim().to_owned()).unwrap_or_else(|_| "default".into());
    (list, current)
}

pub fn make_current(instance_home: &Path, name: &str) -> Result<(), String> {
    let dir = dir(instance_home);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join(".current.txt"), name).map_err(|e| e.to_string())
}

/// A copy of `from` under a free name of the player's (`<name>-2`…): its name.
pub fn duplicate(instance_home: &Path, from: &Profile) -> Result<String, String> {
    let dir = dir(instance_home);
    let base = from.name.strip_prefix("mors-").unwrap_or(&from.name).to_owned();
    let name = (1..100)
        .map(|i| if i == 1 { format!("{base}-mine") } else { format!("{base}-mine-{i}") })
        .find(|n| !dir.join(format!("{n}.txt")).exists())
        .ok_or("No free name.")?;
    fs::write(dir.join(format!("{name}.txt")), &from.text).map_err(|e| e.to_string())?;
    Ok(name)
}

pub fn delete(instance_home: &Path, name: &str) -> Result<(), String> {
    fs::remove_file(dir(instance_home).join(format!("{name}.txt"))).map_err(|e| e.to_string())
}

/// A profile from a file the player picked: its name.
pub fn import(instance_home: &Path, file: &Path) -> Result<String, String> {
    let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
    if !text.trim_start().starts_with("# mors profile") {
        return Err("That is not a Mors profile.".into());
    }
    let stem: String = file
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .take(32)
        .collect();
    let name = if stem.is_empty() || stem.starts_with("mors-") { format!("imported-{stem}") } else { stem };
    let dir = dir(instance_home);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join(format!("{name}.txt")), text).map_err(|e| e.to_string())?;
    Ok(name)
}

/// Brings the profiles from Mors up to date: the signed index from GitHub, then each profile whose
/// checksum changed, unless the player changed their copy. How many were updated.
pub fn sync(token: &str, instance_home: &Path) -> Result<usize, String> {
    let index_bytes = github::raw(token, "profiles/index.json").map_err(|e| {
        if e.starts_with("Nothing of") {
            "Mors hasn't published profiles yet.".to_string()
        } else {
            e
        }
    })?;
    let signature = String::from_utf8(github::raw(token, "profiles/index.json.minisig")?).map_err(|e| e.to_string())?;
    manifest::signed(&index_bytes, &signature, manifest::PUBLIC_KEY)?;
    let index: Index = serde_json::from_slice(&index_bytes).map_err(|e| format!("The profiles' index did not read: {e}"))?;
    let dir = dir(instance_home);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut marks = official(&dir);
    let mut updated = 0;
    for p in &index.profiles {
        if !p.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || p.name.is_empty() || p.name.len() > 27 {
            continue;
        }
        let file = format!("mors-{}.txt", p.name);
        let path = dir.join(&file);
        let local = fs::read(&path).ok();
        let local_sha = local.as_deref().map(sha);
        if local_sha.as_deref() == Some(p.sha256.as_str()) {
            marks.files.insert(file, p.sha256.clone());
            continue;
        }
        // The player's own change stays.
        if let (Some(have), Some(mark)) = (&local_sha, marks.files.get(&file)) {
            if have != mark {
                continue;
            }
        }
        let bytes = github::raw(token, &format!("profiles/{}.txt", p.name))?;
        if sha(&bytes) != p.sha256 {
            return Err(format!("Profile {} does not match the signed index: not taken.", p.name));
        }
        fs::write(&path, &bytes).map_err(|e| e.to_string())?;
        marks.files.insert(file, p.sha256.clone());
        updated += 1;
    }
    fs::write(dir.join(".official.json"), serde_json::to_vec_pretty(&marks).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    // A new player starts with Mors' default.
    if !dir.join(".current.txt").exists() && !dir.join("default.txt").exists() && dir.join("mors-default.txt").exists() {
        let _ = make_current(instance_home, "mors-default");
    }
    Ok(updated)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_profile_reads_over_the_defaults() {
        let s = states("# mors profile 1\non better_chat\noff inventory_move\nbind kill_aura none toggle\nbind fullbright b hold\nset kill_aura range 6.0\n");
        let get = |id: &str| s.iter().find(|m| m.id == id).unwrap().clone();
        assert!(get("better_chat").on);
        assert!(!get("inventory_move").on, "on by default, off here");
        assert!(get("kill_aura").bind.is_none(), "R by default, none here");
        assert_eq!(get("fullbright").bind, Some(("key.keyboard.b".into(), true)));
        assert_eq!(get("kill_aura").changed, vec![("range".to_owned(), "6.0".to_owned())]);
        assert_eq!(get("flight").bind, Some(("key.keyboard.f".into(), false)), "the default key");
        assert_eq!(modules().len(), s.len());
    }

    #[test]
    fn keys_read_as_their_names() {
        assert_eq!(key_words("key.keyboard.right.shift"), "Right Shift");
        assert_eq!(key_words("key.keyboard.f6"), "F6");
        assert_eq!(key_words("key.mouse.4"), "Mouse 4");
        assert_eq!(key_words("key.keyboard.keypad.5"), "Num 5");
    }

    use super::*;

    #[test]
    fn names_and_keys_read_as_words() {
        assert_eq!(words("kill_aura"), "Kill Aura");
        assert_eq!(key_words("key.keyboard.r"), "R");
        assert_eq!(key_words("key.keyboard.left.alt"), "Left Alt");
    }

    #[test]
    fn a_profile_reads_its_lines() {
        let p = Profile {
            name: "mors-pvp".into(),
            from_mors: true,
            changed: false,
            text: "# mors profile 1\n# about: For fights.\non better_chat\nbind kill_aura key.keyboard.r toggle\nbind zoom key.keyboard.c hold\nset kill_aura range 4.0\n".into(),
        };
        assert_eq!(p.title(), "Pvp");
        assert_eq!(p.about(), "For fights.");
        assert_eq!(p.on(), ["Better Chat"]);
        assert_eq!(p.binds(), [("Kill Aura".into(), "R".into(), false), ("Zoom".into(), "C".into(), true)]);
        assert_eq!(p.settings(), 1);
    }

    #[test]
    fn a_changed_profile_from_mors_is_seen() {
        let home = std::env::temp_dir().join(format!("mors-prof-{}", std::process::id()));
        let d = dir(&home);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("mors-default.txt"), "# mors profile 1\non hud\n").unwrap();
        let marks = Official { files: [("mors-default.txt".to_string(), sha(b"# mors profile 1\n"))].into() };
        fs::write(d.join(".official.json"), serde_json::to_vec(&marks).unwrap()).unwrap();
        let (list, current) = local(&home);
        assert_eq!(current, "default");
        assert!(list[0].from_mors && list[0].changed);
        fs::remove_dir_all(home).unwrap();
    }
}
