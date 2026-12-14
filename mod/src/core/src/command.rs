//! The `.` commands typed in chat. They never reach the server; `..text` sends `.text`.

use crate::{
    bind::{self, Bind, BindMode},
    module::Category,
    profile::{self, Store},
    proxy,
    registry::Registry,
    setting::Kind,
};

/// What a line typed in chat is.
#[derive(Debug, PartialEq)]
pub enum Typed<'a> {
    /// A Mors command (without its dot): never sent.
    Command(&'a str),
    /// Send this instead (`..x` sends `.x`).
    Send(String),
    /// Not ours: send as typed.
    Chat,
}

pub fn typed(line: &str) -> Typed<'_> {
    let t = line.trim_start();
    if let Some(rest) = t.strip_prefix("..") {
        Typed::Send(format!(".{rest}"))
    } else if let Some(rest) = t.strip_prefix('.') {
        if rest.trim().is_empty() {
            Typed::Chat
        } else {
            Typed::Command(rest.trim())
        }
    } else {
        Typed::Chat
    }
}

/// `/b come` while Freecam flies: Baritone's `come` heads for the camera, which a separate mod cannot see, so the line is sent as
/// `/b goto x y z` with the camera's block instead. `None` for any other line, or when the camera is not flying.
pub fn come_to_camera(line: &str, camera: Option<[f64; 3]>) -> Option<String> {
    let [x, y, z] = camera?;
    let mut words = line.trim().strip_prefix('/')?.split_whitespace();
    let (name, sub) = (words.next()?, words.next()?);
    if !(name.eq_ignore_ascii_case("b") || name.eq_ignore_ascii_case("baritone")) || !sub.eq_ignore_ascii_case("come") || words.next().is_some() {
        return None;
    }
    Some(format!("/b goto {} {} {}", x.floor() as i64, y.floor() as i64, z.floor() as i64))
}

const HELP: &[(&str, &str)] = &[
    (".t <module>", "turn a module on or off"),
    (".set <module> <setting> <value>", "change a setting"),
    (".settings <module>", "a module's settings"),
    (".on / .off <module>", "turn a module on or off"),
    (".bind <module> <key|none> [hold]", "bind a key or mouse button"),
    (".binds", "every bind"),
    (".modules [category]", "the modules, on ones marked"),
    (".reset <module>", "a module's settings back to defaults"),
    (".hide / .show <module>", "keep a module out of the menu or put it back"),
    (".friend add|remove|list [name]", "friends are never targeted"),
    (".wp add|remove|show|hide|list [name] [x y z]", "waypoints of this world"),
    (".hud", "the HUD editor: move, add and remove its parts"),
    (".vclip / .hclip <blocks>", "move up (down) or ahead, up to 10 blocks"),
    (".inv <player>", "what a player was seen with (Inventory Tracker)"),
    (".songs", "the songs Notebot can play"),
    (".admin storm|strike", "op-only fireball storm or airstrike (Admin Tools)"),
    (".marker box|sphere|remove|list", "boxes and spheres drawn in the world (Marker)"),
    (".profile save|load|list|delete [name]", "saved states, settings and binds"),
    (".proxy add|use|off|remove|list [address]", "join servers through a SOCKS or HTTP proxy"),
    (".panic", "Mors off until the game restarts"),
    ("..text", "send .text to chat"),
];

/// Runs `line` (without its dot); the lines to show the player.
pub fn run(r: &mut Registry, store: &mut dyn Store, line: &str) -> Vec<String> {
    let mut words = line.split_whitespace();
    let verb = words.next().unwrap_or("").to_ascii_lowercase();
    let rest: Vec<&str> = words.collect();
    let result = match verb.as_str() {
        "help" | "?" | "h" => Ok(HELP.iter().map(|(c, w)| format!("{c}  {w}")).collect()),
        "t" | "toggle" => module_arg(r, &rest).map(|i| {
            r.toggle(i);
            vec![format!("{} {}", r.info(i).name, if r.state(i).on { "on" } else { "off" })]
        }),
        "on" | "off" => module_arg(r, &rest).map(|i| {
            if r.state(i).on != (verb == "on") {
                r.toggle(i);
            }
            vec![format!("{} {}", r.info(i).name, if r.state(i).on { "on" } else { "off" })]
        }),
        "set" => set(r, &rest),
        "settings" | "s" => module_arg(r, &rest).map(|i| settings(r, i)),
        "bind" | "b" => bind_cmd(r, &rest),
        "binds" => Ok(binds(r)),
        "modules" | "m" => modules(r, rest.first().copied()),
        "reset" => module_arg(r, &rest).map(|i| {
            r.reset(i);
            vec![format!("{} is back to its defaults.", r.info(i).name)]
        }),
        "hide" | "show" => module_arg(r, &rest).map(|i| {
            r.set_hidden(i, verb == "hide");
            vec![format!("{} {}.", r.info(i).name, if verb == "hide" { "is hidden from the menu" } else { "is in the menu again" })]
        }),
        "friend" | "f" | "friends" => friend(r, &rest),
        "profile" | "p" | "profiles" => profile_cmd(r, store, &rest),
        "proxy" | "proxies" => proxy_cmd(store, &rest),
        "panic" => {
            r.panic();
            Ok(vec![])
        }
        "" => Err("Type .help for the commands.".into()),
        other => Err(format!("No command .{other}. Type .help.")),
    };
    result.unwrap_or_else(|e| vec![e])
}

fn module_arg(r: &Registry, rest: &[&str]) -> Result<usize, String> {
    let q = rest.first().ok_or("Name a module.")?;
    r.find(q)
}

fn set(r: &mut Registry, rest: &[&str]) -> Result<Vec<String>, String> {
    if rest.len() < 3 {
        return Err("Use .set <module> <setting> <value>".into());
    }
    let i = r.find(rest[0])?;
    let value = rest[2..].join(" ");
    let shown = r.set_text(i, rest[1], &value)?;
    let j = r.find_setting(i, rest[1])?;
    Ok(vec![format!("{} {} = {shown}", r.info(i).name, r.info(i).settings[j].name)])
}

fn settings(r: &Registry, i: usize) -> Vec<String> {
    let m = r.info(i);
    let s = r.state(i);
    let mut out = vec![format!(
        "{} ({}, {}): {}",
        m.name,
        if s.on { "on" } else { "off" },
        s.bind.show(),
        m.help
    )];
    for (j, setting) in m.settings.iter().enumerate() {
        if !r.visible(i, j) {
            continue;
        }
        let options = match &setting.kind {
            Kind::Choice(o) | Kind::Multi(o) => format!("  [{}]", o.join(", ")),
            Kind::Int { min, max, unit, .. } => format!("  [{min}..{max}{unit}]"),
            Kind::Float { min, max, unit, .. } => format!("  [{min}..{max}{unit}]"),
            _ => String::new(),
        };
        out.push(format!("  {} ({}) = {}{options}", setting.name, setting.id, setting.show(&s.values[j])));
    }
    out
}

fn bind_cmd(r: &mut Registry, rest: &[&str]) -> Result<Vec<String>, String> {
    if rest.len() < 2 {
        return Err("Use .bind <module> <key|none> [hold]".into());
    }
    let i = r.find(rest[0])?;
    let key = match rest[1].to_ascii_lowercase().as_str() {
        "none" | "-" | "clear" => None,
        k => Some(bind::key(k).ok_or_else(|| format!("No key {k}: try r, f6, rshift, mouse4.", k = rest[1]))?),
    };
    let mode = if rest.get(2).is_some_and(|m| m.eq_ignore_ascii_case("hold")) { BindMode::Hold } else { BindMode::Toggle };
    let bind = Bind { key, mode };
    let shown = bind.show();
    r.set_bind(i, bind);
    Ok(vec![format!("{} is bound to {shown}.", r.info(i).name)])
}

fn binds(r: &Registry) -> Vec<String> {
    let mut out: Vec<String> = r
        .infos()
        .filter(|(i, _)| r.state(*i).bind.key.is_some())
        .map(|(i, m)| format!("{}: {}", m.name, r.state(i).bind.show()))
        .collect();
    if out.is_empty() {
        out.push("No binds.".into());
    }
    out
}

fn modules(r: &Registry, category: Option<&str>) -> Result<Vec<String>, String> {
    let wanted = match category {
        None => None,
        Some(c) => Some(
            Category::ALL
                .into_iter()
                .find(|k| k.name().to_ascii_lowercase().starts_with(&c.to_ascii_lowercase()))
                .ok_or_else(|| format!("No category {c}."))?,
        ),
    };
    let mut out = Vec::new();
    for cat in Category::ALL {
        if wanted.is_some_and(|w| w != cat) {
            continue;
        }
        let names: Vec<String> = r
            .infos()
            .filter(|(_, m)| m.category == cat)
            .map(|(i, m)| if r.state(i).on { format!("{}*", m.name) } else { m.name.to_string() })
            .collect();
        if !names.is_empty() {
            out.push(format!("{}: {}", cat.name(), names.join(", ")));
        }
    }
    Ok(out)
}

fn friend(r: &mut Registry, rest: &[&str]) -> Result<Vec<String>, String> {
    match (rest.first().map(|s| s.to_ascii_lowercase()).as_deref(), rest.get(1)) {
        (Some("add"), Some(name)) => Ok(vec![if r.add_friend(name, None) {
            format!("{name} is a friend.")
        } else {
            format!("{name} already is a friend.")
        }]),
        (Some("remove" | "del"), Some(name)) => Ok(vec![if r.remove_friend(name) {
            format!("{name} is no longer a friend.")
        } else {
            format!("{name} was not a friend.")
        }]),
        (Some("list") | None, _) => Ok(if r.friends().is_empty() {
            vec!["No friends yet: .friend add <name>".into()]
        } else {
            vec![r.friends().iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", ")]
        }),
        _ => Err("Use .friend add|remove|list [name]".into()),
    }
}

fn profile_cmd(r: &mut Registry, store: &mut dyn Store, rest: &[&str]) -> Result<Vec<String>, String> {
    let name = rest.get(1).copied();
    let named = |n: Option<&str>| -> Result<String, String> {
        let n = n.ok_or("Name the profile.")?;
        if profile::valid_name(n) {
            Ok(n.to_owned())
        } else {
            Err("A profile's name is letters, digits, - and _ (32 at most).".into())
        }
    };
    match rest.first().map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("save") => {
            let n = named(name)?;
            store.write(&n, &profile::save(r))?;
            crate::runtime::set_current(store, &n);
            Ok(vec![format!("Saved profile {n}; changes now go to it.")])
        }
        Some("load") => {
            let n = named(name)?;
            let text = store.read(&n).ok_or_else(|| format!("No profile {n}."))?;
            let mut out = vec![format!("Loaded profile {n}; changes now go to it.")];
            out.extend(profile::load(r, &text));
            crate::runtime::set_current(store, &n);
            Ok(out)
        }
        Some("delete" | "del") => {
            let n = named(name)?;
            store.delete(&n)?;
            Ok(vec![format!("Deleted profile {n}.")])
        }
        Some("list") | None => {
            let all = store.list();
            Ok(vec![if all.is_empty() { "No profiles yet: .profile save <name>".into() } else { all.join(", ") }])
        }
        _ => Err("Use .profile save|load|list|delete [name]".into()),
    }
}

fn proxy_cmd(store: &mut dyn Store, rest: &[&str]) -> Result<Vec<String>, String> {
    const USE: &str = "Use .proxy add|use|off|remove|list [address or number]";
    let mut list = proxy::List::load(store);
    let named = |list: &proxy::List| -> Result<usize, String> {
        let what = rest.get(1).ok_or(USE)?;
        list.find(what).ok_or_else(|| format!("No proxy {what}: see .proxy list."))
    };
    let said = match rest.first().map(|s| s.to_ascii_lowercase()).as_deref() {
        None | Some("list") => {
            if list.proxies.is_empty() {
                return Ok(vec!["No proxies yet: .proxy add host:port".into()]);
            }
            let mut out: Vec<String> = list
                .proxies
                .iter()
                .enumerate()
                .map(|(i, p)| format!("{}. {} {}{}", i + 1, p.address(), p.kind.name(), if list.current == Some(i) { " (in use)" } else { "" }))
                .collect();
            if list.current.is_none() {
                out.push("In use: none, the connection is direct.".into());
            }
            return Ok(out);
        }
        Some("add") => {
            let i = list.add(rest.get(1).ok_or(USE)?)?;
            format!("Added {}: .proxy use {} to join through it.", list.proxies[i].address(), i + 1)
        }
        Some("use") => {
            let i = named(&list)?;
            list.current = Some(i);
            format!("Servers are joined through {} from the next join.", list.proxies[i].address())
        }
        Some("off") => {
            list.current = None;
            "Direct connection from the next join.".into()
        }
        Some("remove" | "del") => {
            let i = named(&list)?;
            let gone = list.remove(i).ok_or(USE)?;
            format!("Removed {}.", gone.address())
        }
        _ => return Err(USE.into()),
    };
    list.save(store)?;
    Ok(vec![said])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::sample;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Memory(BTreeMap<String, String>);

    impl Store for Memory {
        fn read(&self, name: &str) -> Option<String> {
            self.0.get(name).cloned()
        }
        fn write(&mut self, name: &str, text: &str) -> Result<(), String> {
            self.0.insert(name.into(), text.into());
            Ok(())
        }
        fn delete(&mut self, name: &str) -> Result<(), String> {
            self.0.remove(name).map(drop).ok_or_else(|| format!("No profile {name}."))
        }
        fn list(&self) -> Vec<String> {
            self.0.keys().filter(|k| !k.starts_with('.')).cloned().collect()
        }
    }

    #[test]
    fn what_is_a_command() {
        assert_eq!(typed(".t ka"), Typed::Command("t ka"));
        assert_eq!(typed("..hi"), Typed::Send(".hi".into()));
        assert_eq!(typed("hello"), Typed::Chat);
        assert_eq!(typed("."), Typed::Chat);
        assert_eq!(typed("/home"), Typed::Chat);
    }

    #[test]
    fn commands_change_the_registry() {
        let mut r = sample();
        let mut s = Memory::default();
        assert_eq!(run(&mut r, &mut s, "t ka"), vec!["Kill Aura on"]);
        assert_eq!(run(&mut r, &mut s, "set ka range 4"), vec!["Kill Aura Range = 4.0"]);
        assert_eq!(run(&mut r, &mut s, "set ka mode multi"), vec!["Kill Aura Mode = Multi"]);
        assert!(run(&mut r, &mut s, "set ka range far")[0].contains("number"));
        assert_eq!(run(&mut r, &mut s, "bind zoom mouse4 hold"), vec!["Zoom is bound to mouse4 (hold)."]);
        assert!(run(&mut r, &mut s, "binds").contains(&"Zoom: mouse4 (hold)".to_string()));
        assert!(run(&mut r, &mut s, "bind zoom banana")[0].starts_with("No key"));
        assert_eq!(run(&mut r, &mut s, "modules combat"), vec!["Combat: Kill Aura*"]);
        assert!(run(&mut r, &mut s, "settings ka")[0].starts_with("Kill Aura (on, r)"));
        assert_eq!(run(&mut r, &mut s, "nope"), vec!["No command .nope. Type .help."]);
    }

    #[test]
    fn proxies_through_commands() {
        let mut r = sample();
        let mut s = Memory::default();
        assert!(run(&mut r, &mut s, "proxy add 1.2.3.4:1080:bob:secret")[0].starts_with("Added 1.2.3.4:1080:"));
        assert!(run(&mut r, &mut s, "proxy use 1")[0].contains("through 1.2.3.4:1080"));
        assert_eq!(run(&mut r, &mut s, "proxy list"), vec!["1. 1.2.3.4:1080 SOCKS5 (in use)"], "the password is never shown");
        assert_eq!(s.read(".proxies").unwrap(), "* socks5://bob:secret@1.2.3.4:1080\n");
        run(&mut r, &mut s, "proxy off");
        assert!(run(&mut r, &mut s, "proxy")[1].contains("direct"));
        assert!(run(&mut r, &mut s, "proxy remove 2")[0].starts_with("No proxy 2"));
    }

    #[test]
    fn profiles_and_friends_through_commands() {
        let mut r = sample();
        let mut s = Memory::default();
        run(&mut r, &mut s, "t ka");
        run(&mut r, &mut s, "friend add Notch");
        assert_eq!(run(&mut r, &mut s, "profile save pvp"), vec!["Saved profile pvp; changes now go to it."]);
        run(&mut r, &mut s, "t ka");
        run(&mut r, &mut s, "friend remove notch");
        assert!(!r.is_on("kill_aura"));
        assert_eq!(run(&mut r, &mut s, "profile load pvp"), vec!["Loaded profile pvp; changes now go to it."]);
        assert!(r.is_on("kill_aura"));
        assert!(r.is_friend("Notch", None));
        assert_eq!(run(&mut r, &mut s, "profile list"), vec!["pvp"]);
        assert!(run(&mut r, &mut s, "profile save ../x")[0].contains("letters"));
    }

    #[test]
    fn panic_from_chat() {
        let mut r = sample();
        let mut s = Memory::default();
        run(&mut r, &mut s, "t ka");
        run(&mut r, &mut s, "panic");
        assert!(r.panicked() && !r.is_on("kill_aura"));
    }

    #[test]
    fn come_goes_to_the_flying_camera() {
        let cam = Some([10.7, 64.0, -3.2]);
        assert_eq!(come_to_camera("/b come", cam).as_deref(), Some("/b goto 10 64 -4"));
        assert_eq!(come_to_camera("  /Baritone COME ", cam).as_deref(), Some("/b goto 10 64 -4"));
        assert_eq!(come_to_camera("/b come", None), None);
        assert_eq!(come_to_camera("/b come now", cam), None);
        assert_eq!(come_to_camera("/b goto 1 2 3", cam), None);
        assert_eq!(come_to_camera("b come", cam), None);
        assert_eq!(come_to_camera("/home come", cam), None);
    }
}
