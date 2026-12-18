//! The `.` commands typed in chat. They never reach the server; `..text` sends `.text`.

use crate::{
    bind::{self, Bind, BindMode},
    module::Category,
    profile,
    proxy::Proxy,
    registry::Registry,
    setting::Kind,
    share::{self, Shared},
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
        if rest.trim().is_empty() { Typed::Chat } else { Typed::Command(rest.trim()) }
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
    if !(name.eq_ignore_ascii_case("b") || name.eq_ignore_ascii_case("baritone"))
        || !sub.eq_ignore_ascii_case("come")
        || words.next().is_some()
    {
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
    (".seed [show|set <seed>|copy|forget|rescan|gui]", "world seed status, manual entry and Seed Cracker window"),
    (".esp [gui|toggle|by_seed|where|add|clear|status]", "Seed ESP picker, seed block search & source filters"),
    (".hunt [toggle|status|add|clear|unpin]", "Hunt compass & nearest target controls"),
    (
        ".tunnel [wp [name]|goto <x> <y> <z>|straight|seal|resume|list|status|clear|stop]",
        "Stealth Tunnel target, waypoint picker & status",
    ),
    (".chatlog [status|test|reload]", "Chat Log status, webhook test and rules reload"),
    (".profile save|load|list|delete [name]", "saved states, settings and binds"),
    (".proxy add|use|off|remove|list [address]", "join servers through a SOCKS or HTTP proxy"),
    (".panic", "Mors off until the game restarts"),
    ("..text", "send .text to chat"),
];

/// Runs `line` (without its dot); the lines to show the player. `lines` is what the profile in use
/// says: what `.profile save` keeps of another version's modules. A profile chosen here is taken up
/// by the runtime.
pub fn run(r: &mut Registry, shared: &Shared, lines: &str, line: &str) -> Vec<String> {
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
            vec![format!(
                "{} {}.",
                r.info(i).name,
                if verb == "hide" { "is hidden from the menu" } else { "is in the menu again" }
            )]
        }),
        "friend" | "f" | "friends" => friend(r, &rest),
        "profile" | "p" | "profiles" => profile_cmd(r, shared, lines, &rest),
        "proxy" | "proxies" => proxy_cmd(shared, &rest),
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
    let mut out = vec![format!("{} ({}, {}): {}", m.name, if s.on { "on" } else { "off" }, s.bind.show(), m.help)];
    for (j, setting) in m.settings.iter().enumerate() {
        if !r.visible(i, j) || matches!(setting.kind, Kind::Action(_)) {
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
    let mode =
        if rest.get(2).is_some_and(|m| m.eq_ignore_ascii_case("hold")) { BindMode::Hold } else { BindMode::Toggle };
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

fn profile_cmd(r: &Registry, shared: &Shared, lines: &str, rest: &[&str]) -> Result<Vec<String>, String> {
    // A name may have spaces in it.
    let asked = rest.get(1..).unwrap_or_default().join(" ");
    let find = || -> Result<Option<String>, String> {
        if asked.is_empty() {
            return Err("Name the profile.".into());
        }
        let all = shared.profiles()?;
        let found = all
            .iter()
            .find(|p| p.name == asked)
            .or_else(|| all.iter().find(|p| p.name.to_lowercase() == asked.to_lowercase()));
        Ok(found.map(|p| p.name.clone()))
    };
    let named = || find()?.ok_or_else(|| format!("No profile {asked}."));
    match rest.first().map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("save") => {
            let name = find()?.unwrap_or_else(|| asked.clone());
            if !share::valid_name(&name) {
                return Err("A profile's name can't have / \\ : * ? \" < > | in it, start or end with a dot, or be longer than 64 letters.".into());
            }
            shared.save_as(
                &name,
                &share::Content { lines: profile::save_over(r, lines), secrets: profile::secrets(r) },
            )?;
            Ok(vec![format!("Saved profile {name}; changes now go to it.")])
        }
        Some("load" | "use") => {
            let name = named()?;
            shared.use_profile(&name)?;
            Ok(vec![format!("Loaded profile {name}; changes now go to it.")])
        }
        Some("delete" | "del") => {
            let name = named()?;
            shared.delete_profile(&name)?;
            Ok(vec![format!("Deleted profile {name}.")])
        }
        Some("list") | None => {
            let all = shared.profiles()?;
            Ok(vec![
                all.iter()
                    .map(|p| if p.current { format!("{} (current)", p.name) } else { p.name.clone() })
                    .collect::<Vec<_>>()
                    .join(", "),
            ])
        }
        _ => Err("Use .profile save|load|list|delete [name]".into()),
    }
}

fn proxy_cmd(shared: &Shared, rest: &[&str]) -> Result<Vec<String>, String> {
    const USE: &str = "Use .proxy add|use|off|remove|list [address or number]";
    /// By its number in the list (from 1) or its `host:port`.
    fn find(all: &share::Proxies, what: &str) -> Result<usize, String> {
        match what.parse::<usize>() {
            Ok(n) => (1..=all.list.len()).contains(&n).then(|| n - 1),
            Err(_) => all.list.iter().position(|p| p.proxy.address().eq_ignore_ascii_case(what)),
        }
        .ok_or_else(|| format!("No proxy {what}: see .proxy list."))
    }
    let what = rest.get(1).copied().ok_or(USE);
    let said = match rest.first().map(|s| s.to_ascii_lowercase()).as_deref() {
        None | Some("list") => {
            let all = shared.proxies()?;
            if all.list.is_empty() && !all.on {
                return Ok(vec!["No proxies yet: .proxy add host:port".into()]);
            }
            let used = |p: &share::ProxyEntry| all.on && all.current.as_ref() == Some(&p.id);
            let mut out: Vec<String> = all
                .list
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    format!(
                        "{}. {} {}{}",
                        i + 1,
                        p.proxy.address(),
                        p.proxy.kind.name(),
                        if used(p) { " (in use)" } else { "" }
                    )
                })
                .collect();
            if !all.on {
                out.push("In use: none, the connection is direct.".into());
            } else if !all.list.iter().any(used) {
                out.push("The proxy is on, but none is chosen: nothing connects. Use .proxy use or .proxy off.".into());
            }
            return Ok(out);
        }
        Some("add") => {
            let proxy = Proxy::parse(what?)?;
            let address = proxy.address();
            let n = shared.edit_proxies(|all| {
                let id = all.add(proxy);
                all.list.iter().position(|p| p.id == id).map_or(0, |i| i + 1)
            })?;
            format!("Added {address}: .proxy use {n} to join through it.")
        }
        Some("use") => {
            let what = what?;
            let address = shared.edit_proxies(|all| {
                let i = find(all, what)?;
                all.current = Some(all.list[i].id.clone());
                all.on = true;
                Ok::<_, String>(all.list[i].proxy.address())
            })??;
            format!("Everything connects through {address} from now on.")
        }
        Some("off") => {
            shared.edit_proxies(|all| all.on = false)?;
            "Direct connection from now on.".into()
        }
        Some("remove" | "del") => {
            let what = what?;
            shared.edit_proxies(|all| {
                let i = find(all, what)?;
                let gone = all.list.remove(i);
                let used = all.on && all.current.as_ref() == Some(&gone.id);
                let more = if used { " It was in use: choose another, or .proxy off to connect directly." } else { "" };
                Ok::<_, String>(format!("Removed {}.{more}", gone.proxy.address()))
            })??
        }
        _ => return Err(USE.into()),
    };
    Ok(vec![said])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::sample;

    /// A folder of its own for each test, gone with it.
    struct Folder(Shared);

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("mors-command-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Folder(Shared::at(dir))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0.dir);
        }
    }

    fn run(r: &mut Registry, s: &mut Folder, line: &str) -> Vec<String> {
        super::run(r, &s.0, "", line)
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
        let mut s = Folder::new("change");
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
        let mut s = Folder::new("proxies");
        assert!(run(&mut r, &mut s, "proxy add 1.2.3.4:1080:bob:secret")[0].starts_with("Added 1.2.3.4:1080:"));
        assert!(run(&mut r, &mut s, "proxy use 1")[0].contains("through 1.2.3.4:1080"));
        assert_eq!(
            run(&mut r, &mut s, "proxy list"),
            vec!["1. 1.2.3.4:1080 SOCKS5 (in use)"],
            "the password is never shown"
        );
        assert_eq!(s.0.proxy_in_use().unwrap().unwrap().password, "secret");
        run(&mut r, &mut s, "proxy off");
        assert!(run(&mut r, &mut s, "proxy")[1].contains("direct"));
        assert!(run(&mut r, &mut s, "proxy remove 2")[0].starts_with("No proxy 2"));
        run(&mut r, &mut s, "proxy use 1.2.3.4:1080");
        assert!(run(&mut r, &mut s, "proxy remove 1")[0].contains("It was in use"));
        assert!(s.0.proxy_in_use().is_err(), "taken off the list, it does not become a direct connection");
    }

    #[test]
    fn profiles_and_friends_through_commands() {
        let mut r = sample();
        let mut s = Folder::new("profiles");
        run(&mut r, &mut s, "t ka");
        assert_eq!(run(&mut r, &mut s, "friend add Notch"), vec!["Notch is a friend."]);
        assert_eq!(run(&mut r, &mut s, "profile save My PvP"), vec!["Saved profile My PvP; changes now go to it."]);
        assert_eq!(run(&mut r, &mut s, "profile list"), vec!["My PvP (current)"]);
        assert_eq!(run(&mut r, &mut s, "profile load my pvp"), vec!["Loaded profile My PvP; changes now go to it."]);
        assert!(run(&mut r, &mut s, "profile load other")[0].contains("No profile"));
        assert!(run(&mut r, &mut s, "profile save ../x")[0].contains("can't"));
        assert!(run(&mut r, &mut s, "profile delete My PvP")[0].starts_with("Deleted"));
    }

    #[test]
    fn panic_from_chat() {
        let mut r = sample();
        let mut s = Folder::new("panic");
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
