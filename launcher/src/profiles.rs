//! Reading Mors' profiles for the Profiles page, and the profiles from Mors: kept in Mors'
//! repository (`profiles/`, listed in a signed `index.json`) and handed to the shared folder
//! (`mors_core::share`), which knows whether the player changed theirs and then leaves it alone.

use crate::{github, manifest};
use mors_core::share::Shared;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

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

fn sha(bytes: &[u8]) -> String {
    github::hex(&Sha256::digest(bytes))
}

/// What a profile says it is for (its `# about: …` lines).
pub fn about(text: &str) -> String {
    text.lines().filter_map(|l| l.trim().strip_prefix("# about:")).map(str::trim).collect::<Vec<_>>().join(" ")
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

/// Brings the profiles from Mors up to date: the signed index from GitHub, then each profile whose
/// checksum changed, unless the player changed their copy. How many were updated.
pub fn sync(shared: &Shared) -> Result<usize, String> {
    let index_bytes = github::raw("profiles/index.json")
        .map_err(|e| if e.starts_with("Nothing of") { "Mors hasn't published profiles yet.".to_string() } else { e })?;
    let signature = String::from_utf8(github::raw("profiles/index.json.minisig")?).map_err(|e| e.to_string())?;
    manifest::signed(&index_bytes, &signature, manifest::PUBLIC_KEY)?;
    let index: Index =
        serde_json::from_slice(&index_bytes).map_err(|e| format!("The profiles' index did not read: {e}"))?;
    let mut updated = 0;
    for p in &index.profiles {
        if !p.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || p.name.is_empty()
            || p.name.len() > 27
        {
            continue;
        }
        if shared.from_mors(&p.name).is_some_and(|had| sha(had.as_bytes()) == p.sha256) {
            continue;
        }
        let bytes = github::raw(&format!("profiles/{}.txt", p.name))?;
        if sha(&bytes) != p.sha256 {
            return Err(format!("Profile {} does not match the signed index: not taken.", p.name));
        }
        let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
        updated += usize::from(shared.take_from_mors(&p.name, &text)?);
    }
    Ok(updated)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_profile_reads_over_the_defaults() {
        let s = states(
            "# mors profile 1\non better_chat\noff inventory_move\nbind kill_aura none toggle\nbind fullbright b hold\nset kill_aura range 6.0\n",
        );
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
    fn a_profile_says_what_it_is_for() {
        assert_eq!(
            about("# mors profile 1\n# about: For fights.\non better_chat\n# about: And more.\n"),
            "For fights. And more."
        );
    }
}
