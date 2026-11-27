//! Profiles: a registry's state as text, one line each, only what differs from the defaults.
//!
//! ```text
//! # mors profile 1
//! on kill_aura
//! off hud
//! bind zoom key.keyboard.c hold
//! set kill_aura range 4.5
//! hide xray
//! friend Notch 069a79f4-44e9-4726-a5be-fca90e38aaf5
//! ```

use crate::{
    bind::{Bind, BindMode},
    registry::{Friend, Registry},
};

pub const HEADER: &str = "# mors profile 1";

/// Where profiles are kept (a folder in the game; memory in tests).
pub trait Store {
    fn read(&self, name: &str) -> Option<String>;
    fn write(&mut self, name: &str, text: &str) -> Result<(), String>;
    fn delete(&mut self, name: &str) -> Result<(), String>;
    fn list(&self) -> Vec<String>;
}

/// A profile's name as a file takes it.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 32 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn save(r: &Registry) -> String {
    let mut out = vec![HEADER.to_string()];
    for (i, m) in r.infos() {
        let s = r.state(i);
        if s.on != m.default_on {
            out.push(format!("{} {}", if s.on { "on" } else { "off" }, m.id));
        }
        let default_key = m.default_bind.and_then(crate::bind::key);
        if s.bind.key != default_key || s.bind.mode != m.default_mode() {
            let key = s.bind.key.as_deref().unwrap_or("none");
            let mode = match s.bind.mode {
                BindMode::Toggle => "toggle",
                BindMode::Hold => "hold",
            };
            out.push(format!("bind {} {key} {mode}", m.id));
        }
        if s.hidden != m.hidden {
            out.push(format!("{} {}", if s.hidden { "hide" } else { "show" }, m.id));
        }
        for (j, setting) in m.settings.iter().enumerate() {
            if s.values[j] != setting.default {
                out.push(format!("set {} {} {}", m.id, setting.id, setting.show(&s.values[j])));
            }
        }
    }
    for f in r.friends() {
        match &f.uuid {
            Some(uuid) => out.push(format!("friend {} {uuid}", f.name)),
            None => out.push(format!("friend {}", f.name)),
        }
    }
    out.join("\n") + "\n"
}

/// Puts `text` into `r` over its defaults; what it could not read, as warnings.
pub fn load(r: &mut Registry, text: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some(HEADER) {
        return vec!["Not a Mors profile.".into()];
    }
    r.clear();
    let mut friends = Vec::new();
    for (n, line) in lines.enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut words = line.splitn(4, ' ');
        let verb = words.next().unwrap_or("");
        let id = words.next().unwrap_or("");
        let module = r.index(id);
        let warn = |w: &mut Vec<String>, why: &str| w.push(format!("line {}: {why}", n + 2));
        match (verb, module) {
            ("friend", _) => friends.push(Friend {
                name: id.to_owned(),
                uuid: words.next().filter(|u| !u.is_empty()).map(String::from),
            }),
            (_, None) => warn(&mut warnings, &format!("no module {id}")),
            ("on", Some(i)) => r.set_on(i, true),
            ("off", Some(i)) => r.set_on(i, false),
            ("hide", Some(i)) => r.set_hidden(i, true),
            ("show", Some(i)) => r.set_hidden(i, false),
            ("bind", Some(i)) => {
                let key = words.next().unwrap_or("none");
                let mode = if words.next() == Some("hold") { BindMode::Hold } else { BindMode::Toggle };
                let key = (key != "none").then(|| key.to_owned());
                r.set_bind(i, Bind { key, mode });
            }
            ("set", Some(i)) => {
                let setting = words.next().unwrap_or("");
                let value = words.next().unwrap_or("");
                match r.info(i).index_of(setting) {
                    None => warn(&mut warnings, &format!("{id} has no setting {setting}")),
                    Some(j) => match r.info(i).settings[j].parse(value) {
                        Ok(v) => {
                            let _ = r.set_value(i, j, v);
                        }
                        Err(e) => warn(&mut warnings, &e),
                    },
                }
            }
            _ => warn(&mut warnings, &format!("unknown line: {line}")),
        }
    }
    r.set_friends(friends);
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::sample;

    #[test]
    fn a_profile_round_trips_and_keeps_only_changes() {
        let mut r = sample();
        assert_eq!(save(&r), format!("{HEADER}\n"), "defaults write nothing");
        let ka = r.index("kill_aura").unwrap();
        r.toggle(ka);
        r.set_text(ka, "range", "4.5").unwrap();
        r.set_text(ka, "targets", "players,mobs").unwrap();
        let hud = r.index("hud").unwrap();
        r.set_on(hud, false);
        let zoom = r.index("zoom").unwrap();
        r.set_bind(zoom, Bind { key: Some("key.keyboard.c".into()), mode: BindMode::Hold });
        r.add_friend("Notch", Some("069a79f4"));
        let text = save(&r);

        let mut fresh = sample();
        assert!(load(&mut fresh, &text).is_empty());
        assert_eq!(save(&fresh), text);
        assert!(fresh.is_on("kill_aura") && !fresh.is_on("hud"));
        assert_eq!(fresh.float("kill_aura", "range"), 4.5);
        assert!(fresh.is_friend("notch", None));
    }

    #[test]
    fn unknown_lines_warn_and_the_rest_loads() {
        let mut r = sample();
        let text = format!("{HEADER}\non gone_module\nset kill_aura range 5\nset kill_aura nope 1\nset zoom factor big\n");
        let warnings = load(&mut r, &text);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert_eq!(r.float("kill_aura", "range"), 5.0);
        assert_eq!(load(&mut r, "garbage"), vec!["Not a Mors profile.".to_string()]);
    }

    #[test]
    fn a_held_default_bind_writes_nothing_until_changed() {
        let mut r = Registry::new(crate::modules::all());
        assert_eq!(save(&r), format!("{HEADER}\n"));
        let fl = r.index("free_look").unwrap();
        assert_eq!(r.state(fl).bind.mode, BindMode::Hold);
        r.set_bind(fl, Bind { key: crate::bind::key("lalt"), mode: BindMode::Toggle });
        assert!(save(&r).contains("bind free_look key.keyboard.left.alt toggle"));
    }

    #[test]
    fn names_a_file_can_take() {
        assert!(valid_name("pvp_2"));
        assert!(!valid_name("../x"));
        assert!(!valid_name(""));
    }
}
