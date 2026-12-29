//! Profiles: a registry's state as text, one line each, only what differs from the defaults.
//!
//! ```text
//! # mors profile 1
//! on kill_aura
//! off hud
//! bind zoom key.keyboard.c hold
//! set kill_aura range 4.5
//! hide xray
//! ```
//!
//! Passwords and shared keys are never in it ([`secrets`]), nor are friends: they are the same in
//! every profile (`share` keeps both). Other lines that start with `#` are skipped, and so are
//! those about a module or a setting this Mors does not have: an older version's or a newer one's.

use crate::{
    bind::{Bind, BindMode},
    registry::{Friend, Registry},
};

pub const HEADER: &str = "# mors profile 1";

/// The settings that are nobody else's business, by module and setting.
const SECRET: &[(&str, &str)] = &[("auto_login", "password"), ("swarm", "key")];

/// Settings that moved or were renamed: a line for the old one still sets the new one.
#[allow(clippy::type_complexity, reason = "a one-off tuple shape; a named type would not read better")]
const MOVED: &[((&str, &str), (&str, &str))] = &[
    (("click_gui", "blur"), ("blur", "menu")),
    (("click_gui", "blur_radius"), ("blur", "radius")),
    (("villager_roller", "wanted"), ("villager_roller", "enchantments")),
];

/// Settings that are gone for good: a line for one is dropped when a profile is saved over (and ignored when read).
const GONE: &[(&str, &str)] = &[("title_screen", "typeface")];

/// A profile's name as a file takes it.
pub use crate::share::valid_name;

pub fn is_secret(module: &str, setting: &str) -> bool {
    SECRET.contains(&(module, setting))
}

/// A password typed into a module.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Secret {
    pub module: String,
    pub setting: String,
    pub value: String,
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Secret({} {})", self.module, self.setting)
    }
}

/// The passwords typed into modules, those that differ from the defaults.
pub fn secrets(r: &Registry) -> Vec<Secret> {
    let mut all = Vec::new();
    for (i, m) in r.infos() {
        for (j, setting) in m.settings.iter().enumerate().filter(|(_, s)| is_secret(m.id, s.id)) {
            let value = &r.state(i).values[j];
            if *value != setting.default {
                all.push(Secret { module: m.id.into(), setting: setting.id.into(), value: setting.show(value) });
            }
        }
    }
    all.sort();
    all
}

/// Puts passwords back where `load` left the defaults.
pub fn load_secrets(r: &mut Registry, secrets: &[Secret]) {
    for s in secrets.iter().filter(|s| is_secret(&s.module, &s.setting)) {
        let Some(i) = r.index(&s.module) else { continue };
        let Some(j) = r.info(i).index_of(&s.setting) else { continue };
        if let Ok(value) = r.info(i).settings[j].parse(&s.value) {
            let _ = r.set_value(i, j, value);
        }
    }
}

/// A profile's lines without the passwords an older one has in them, and those.
pub fn split_secrets(lines: &str) -> (String, Vec<Secret>) {
    let (mut clean, mut secrets) = (String::new(), Vec::<Secret>::new());
    for line in lines.lines() {
        let mut words = line.trim().splitn(4, ' ');
        match (words.next(), words.next(), words.next()) {
            (Some("set"), Some(module), Some(setting)) if is_secret(module, setting) => {
                secrets.retain(|s| (s.module.as_str(), s.setting.as_str()) != (module, setting));
                let value = words.next().unwrap_or("").to_owned();
                if !value.is_empty() {
                    secrets.push(Secret { module: module.into(), setting: setting.into(), value });
                }
            }
            _ => {
                clean.push_str(line);
                clean.push('\n');
            }
        }
    }
    (clean, secrets)
}

/// The friends an older profile has in it.
pub fn friends(text: &str) -> Vec<Friend> {
    text.lines()
        .filter_map(|l| {
            let mut words = l.trim().strip_prefix("friend ")?.split_whitespace();
            Some(Friend { name: words.next()?.to_owned(), uuid: words.next().map(String::from) })
        })
        .collect()
}

/// `save`'s lines without the header, and those of `old` about modules and settings this Mors does
/// not have: another version's are not lost by playing with this one.
pub fn save_over(r: &Registry, old: &str) -> String {
    let mut out: String = save(r).lines().skip(1).map(|l| format!("{l}\n")).collect();
    for line in old.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut words = line.split(' ');
        let (verb, id, setting) = (words.next().unwrap_or(""), words.next().unwrap_or(""), words.next().unwrap_or(""));
        let strange = match r.index(id) {
            _ if verb == "friend"
                || is_secret(id, setting)
                || GONE.contains(&(id, setting))
                || MOVED.iter().any(|(from, _)| *from == (id, setting)) =>
            {
                false
            }
            None => matches!(verb, "on" | "off" | "hide" | "show" | "bind" | "set"),
            Some(i) => verb == "set" && r.info(i).index_of(setting).is_none(),
        };
        if strange {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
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
            if s.values[j] != setting.default && !is_secret(m.id, setting.id) {
                // Trimmed: the file is read so, and an empty value would leave a space.
                out.push(format!("set {} {} {}", m.id, setting.id, setting.show(&s.values[j])).trim_end().into());
            }
        }
    }
    out.join("\n") + "\n"
}

/// Puts `text` into `r` over its defaults, changing only what differs (a module that stays on is
/// not turned off and on); what it could not read, as warnings.
pub fn load(r: &mut Registry, text: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some(HEADER) {
        return vec![crate::lang::tr("Not a Mors profile.").into_owned()];
    }
    let mut to = Registry::new(r.infos().map(|(_, m)| m.clone()).collect());
    // Settings from where they were before: what the new place says itself wins.
    let mut moved = Vec::new();
    for (n, line) in lines.enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut words = line.splitn(4, ' ');
        let verb = words.next().unwrap_or("");
        let id = words.next().unwrap_or("");
        let module = to.index(id);
        let warn = |w: &mut Vec<String>, why: &str| {
            w.push(crate::lang::trf("line {n}: {why}", &[("n", &(n + 2).to_string()), ("why", why)]));
        };
        match (verb, module) {
            ("friend", _) | ("on" | "off" | "hide" | "show" | "bind" | "set", None) => {}
            ("on", Some(i)) => to.set_on(i, true),
            ("off", Some(i)) => to.set_on(i, false),
            ("hide", Some(i)) => to.set_hidden(i, true),
            ("show", Some(i)) => to.set_hidden(i, false),
            ("bind", Some(i)) => {
                let key = words.next().unwrap_or("none");
                let mode = if words.next() == Some("hold") { BindMode::Hold } else { BindMode::Toggle };
                let key = (key != "none").then(|| key.to_owned());
                to.set_bind(i, Bind { key, mode });
            }
            ("set", Some(i)) => {
                let setting = words.next().unwrap_or("");
                let value = words.next().unwrap_or("");
                match to.info(i).index_of(setting) {
                    None => {
                        if let Some((_, place)) = MOVED.iter().find(|(from, _)| *from == (id, setting)) {
                            moved.push((*place, value));
                        }
                    }
                    Some(j) => match to.info(i).settings[j].parse(value) {
                        Ok(v) => {
                            let _ = to.set_value(i, j, v);
                        }
                        Err(e) => warn(&mut warnings, &e),
                    },
                }
            }
            _ => warn(&mut warnings, &crate::lang::trf("unknown line: {line}", &[("line", line)])),
        }
    }
    for ((module, setting), value) in moved {
        let Some((i, j)) = to.index(module).and_then(|i| Some((i, to.info(i).index_of(setting)?))) else { continue };
        // A list of choices with nothing chosen was written "none"; a list is written empty.
        let value = if value == "none" { "" } else { value };
        let Ok(value) = to.info(i).settings[j].parse(value) else { continue };
        if to.state(i).values[j] == to.info(i).settings[j].default {
            let _ = to.set_value(i, j, value);
        }
    }
    for i in 0..to.len() {
        let new = to.state(i);
        for (j, value) in new.values.iter().enumerate() {
            let _ = r.set_value(i, j, value.clone());
        }
        if r.state(i).bind != new.bind {
            r.set_bind(i, new.bind.clone());
        }
        if r.state(i).hidden != new.hidden {
            r.set_hidden(i, new.hidden);
        }
        r.set_on(i, new.on);
    }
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
        let text = save(&r);

        let mut fresh = sample();
        assert!(load(&mut fresh, &text).is_empty());
        assert_eq!(save(&fresh), text);
        assert!(fresh.is_on("kill_aura") && !fresh.is_on("hud"));
        assert_eq!(fresh.float("kill_aura", "range"), 4.5);
    }

    #[test]
    fn what_this_mors_does_not_have_is_quiet_and_the_rest_loads() {
        let mut r = sample();
        let old = "on gone_module\nset gone_module a 1\nset kill_aura range 5\nset kill_aura nope 1\n";
        let warnings = load(&mut r, &format!("{HEADER}\n{old}set zoom factor big\nnonsense\n"));
        assert_eq!(warnings.len(), 2, "a bad value and a bad line: {warnings:?}");
        assert_eq!(r.float("kill_aura", "range"), 5.0);
        assert_eq!(load(&mut r, "garbage"), vec!["Not a Mors profile.".to_string()]);
    }

    #[test]
    fn renamed_settings_keep_their_values() {
        let mut r = Registry::new(crate::modules::all());
        let old = "set villager_roller wanted efficiency,fortune\n";
        assert!(load(&mut r, &format!("{HEADER}\n{old}")).is_empty());
        assert_eq!(r.list("villager_roller", "enchantments"), ["efficiency", "fortune"]);
        assert_eq!(save_over(&r, old), "set villager_roller enchantments efficiency,fortune\n");
        load(&mut r, &format!("{HEADER}\nset villager_roller wanted none\n"));
        assert!(r.list("villager_roller", "enchantments").is_empty());
        assert_eq!(save_over(&r, ""), "set villager_roller enchantments\n");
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
    fn passwords_stay_out_of_it() {
        let mut r = Registry::new(crate::modules::all());
        for (module, setting) in SECRET {
            let i = r.index(module).unwrap();
            r.set_text(i, setting, "hunter 2").unwrap();
        }
        assert!(!save(&r).contains("hunter"));
        let kept = secrets(&r);
        assert_eq!(kept.len(), SECRET.len());
        assert!(!format!("{kept:?}").contains("hunter"));
        let mut again = Registry::new(crate::modules::all());
        load(&mut again, &save(&r));
        load_secrets(&mut again, &kept);
        assert_eq!(secrets(&again), kept);
        let (clean, found) =
            split_secrets("on auto_login\nset auto_login password hunter 2\nset auto_login command /l\n");
        assert_eq!(clean, "on auto_login\nset auto_login command /l\n");
        assert_eq!(found[0].value, "hunter 2");
    }

    #[test]
    fn loading_changes_only_what_differs() {
        let mut r = sample();
        let text = format!("{HEADER}\non kill_aura\nset kill_aura range 4.5\n");
        load(&mut r, &text);
        r.take_changes();
        load(&mut r, &text.replace("4.5", "5.0"));
        assert_eq!(r.take_changes().len(), 1, "it stayed on");
    }

    #[test]
    fn the_font_choice_of_an_older_version_is_ignored_and_dropped() {
        let mut r = Registry::new(crate::modules::all());
        let old = "set title_screen typeface Rubik\nset title_screen screens off\n";
        let warnings = load(&mut r, &format!("{HEADER}\n{old}"));
        assert!(warnings.is_empty(), "{warnings:?}");
        let i = r.index("title_screen").unwrap();
        assert!(r.info(i).index_of("typeface").is_none(), "there is no font to choose");
        assert!(!r.bool("title_screen", "screens"), "the rest of the line's profile still loads");
        assert_eq!(save_over(&r, old), "set title_screen screens off\n");
    }

    #[test]
    fn lines_of_another_version_are_kept() {
        let mut r = sample();
        let old = "on gone_module\nset kill_aura nope 1\nset kill_aura range 5\nfriend Notch\n";
        load(&mut r, &format!("{HEADER}\n{old}"));
        let text = save_over(&r, old);
        assert_eq!(text, "set kill_aura range 5.0\non gone_module\nset kill_aura nope 1\n");
        assert_eq!(friends(old), [Friend { name: "Notch".into(), uuid: None }]);
    }
}
