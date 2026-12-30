//! Swarm: one Mors is the host, others (more game windows, on this computer or a LAN) are workers; a line the
//! host sends is carried out by every worker (follow, goto, mine, scatter, infinity miner, chat, toggle,
//! disconnect). Walking and mining are the Baritone mod's (`/b`). The workers connect with a shared key and
//! the host listens on this computer only unless "Open to the network" is on. `.swarm help` lists the commands.
//!
//! The wire is one text line per message: the worker's first line is `HELLO <key>`, the host answers `OK` or closes;
//! then the host sends `CMD <command>` lines.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "swarm";

pub fn info() -> Info {
    Info::new(
        ID,
        "Swarm",
        Category::Client,
        "Host or worker: the host's .swarm commands run on every worker (needs the Baritone mod to walk).",
    )
    .setting(Setting::choice("mode", "Mode", &["Host", "Worker"], "Host"))
    .setting(Setting::text("ip", "Host address", "127.0.0.1").help("Worker: where the host is."))
    .setting(Setting::int("port", "Port", 6969, 1, 65535))
    .setting(Setting::text("key", "Shared key", "").help("Both sides need the same key; without one nothing connects."))
    .setting(
        Setting::bool("network", "Open to the network", false)
            .help("Host: listen on every address of this computer, not only this one."),
    )
}

/// What a worker does with a command.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Follow a player; none: the host.
    Follow(Option<String>),
    Goto(Vec<i32>),
    Mine(Vec<String>),
    Stop,
    Chat(String),
    Disconnect,
    Toggle(String),
    Scatter(i32),
    InfinityMiner(Vec<String>),
}

pub const HELP: &[(&str, &str)] = &[
    (".swarm follow [player]", "the workers follow you (or a player)"),
    (".swarm goto <x> <z> | <x> <y> <z>", "the workers walk there"),
    (".swarm mine <block...>", "the workers mine those blocks"),
    (".swarm scatter [radius]", "each worker walks to a random spot around you (24)"),
    (".swarm infinity-miner [block...]", "the workers start Infinity Miner"),
    (".swarm stop", "the workers stop walking and mining"),
    (".swarm chat <text>", "the workers say it"),
    (".swarm toggle <module>", "switches a module on every worker"),
    (".swarm disconnect", "the workers leave their server"),
    (".swarm connections", "who is connected"),
];

fn block_ids(words: &[&str]) -> Result<Vec<String>, String> {
    let ids: Vec<String> =
        words.iter().map(|b| b.trim_start_matches("minecraft:").to_lowercase()).filter(|b| !b.is_empty()).collect();
    if ids.is_empty()
        || ids.len() > 20
        || ids.iter().any(|b| !b.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
    {
        return Err(crate::lang::tr("give block ids (diamond_ore, iron_ore...)").into_owned());
    }
    Ok(ids)
}

/// A command line (the words after `.swarm`) as an action.
pub fn parse(line: &str) -> Result<Action, String> {
    let line = line.trim();
    if line.len() > 256 || line.chars().any(char::is_control) {
        return Err(crate::lang::tr("the line is too long or has control characters").into_owned());
    }
    let mut words = line.split_whitespace();
    let verb = words.next().unwrap_or("").to_lowercase();
    let rest: Vec<&str> = words.collect();
    match verb.as_str() {
        "follow" => Ok(Action::Follow(
            rest.first()
                .filter(|n| n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && n.len() <= 16)
                .map(|n| (*n).to_owned()),
        )),
        "goto" => {
            let n: Result<Vec<i32>, _> = rest.iter().map(|w| w.parse::<i32>()).collect();
            match n {
                Ok(v) if v.len() == 2 || v.len() == 3 => Ok(Action::Goto(v)),
                _ => Err(crate::lang::tr("use .swarm goto <x> <z> or <x> <y> <z>").into_owned()),
            }
        }
        "mine" => block_ids(&rest).map(Action::Mine),
        "infinity-miner" | "infinity_miner" | "infinityminer" => {
            if rest.is_empty() {
                Ok(Action::InfinityMiner(Vec::new()))
            } else {
                block_ids(&rest).map(Action::InfinityMiner)
            }
        }
        "stop" => Ok(Action::Stop),
        "scatter" => match rest.first() {
            None => Ok(Action::Scatter(24)),
            Some(r) => r
                .parse::<i32>()
                .ok()
                .filter(|r| (2..=500).contains(r))
                .map(Action::Scatter)
                .ok_or_else(|| crate::lang::tr("the radius is 2 to 500").into_owned()),
        },
        "chat" | "say" => {
            let text = line[verb.len()..].trim();
            if text.is_empty() {
                Err(crate::lang::tr("use .swarm chat <text>").into_owned())
            } else {
                Ok(Action::Chat(text.to_owned()))
            }
        }
        "toggle" => rest
            .first()
            .map(|m| Action::Toggle((*m).to_owned()))
            .ok_or_else(|| crate::lang::tr("use .swarm toggle <module>").into_owned()),
        "disconnect" | "leave" => Ok(Action::Disconnect),
        "" => Err(crate::lang::tr("use .swarm help").into_owned()),
        other => Err(crate::lang::trf("no swarm command {cmd}; .swarm help lists them", &[("cmd", other)])),
    }
}

/// Whether a worker's first line `HELLO <key>` is welcome: a key is set and equal (compared without stopping at
/// the first difference).
pub fn welcome(first: &str, key: &str) -> bool {
    let Some(given) = first.trim_end().strip_prefix("HELLO ") else { return false };
    if key.len() < 8 || given.len() != key.len() {
        return false;
    }
    given.bytes().zip(key.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_parses_the_commands() {
        assert_eq!(parse("follow"), Ok(Action::Follow(None)));
        assert_eq!(parse("follow Steve_1"), Ok(Action::Follow(Some("Steve_1".into()))));
        assert_eq!(parse("goto 10 -20"), Ok(Action::Goto(vec![10, -20])));
        assert_eq!(parse("goto 1 2 3"), Ok(Action::Goto(vec![1, 2, 3])));
        assert!(parse("goto 1").is_err());
        assert_eq!(
            parse("mine minecraft:Diamond_ore iron_ore"),
            Ok(Action::Mine(vec!["diamond_ore".into(), "iron_ore".into()]))
        );
        assert!(parse("mine iron_ore;stop").is_err());
        assert_eq!(parse("scatter"), Ok(Action::Scatter(24)));
        assert!(parse("scatter 9999").is_err());
        assert_eq!(parse("chat hello   world"), Ok(Action::Chat("hello   world".into())));
        assert!(parse("chat").is_err());
        assert!(parse("fly").is_err());
        assert!(parse("chat a\nb").is_err());
    }

    #[test]
    fn a_worker_needs_the_key() {
        assert!(welcome("HELLO secretkey\n", "secretkey"));
        assert!(!welcome("HELLO secretkeY", "secretkey"));
        assert!(!welcome("HELLO ", ""));
        assert!(!welcome("HI secretkey", "secretkey"));
        assert!(!welcome("HELLO secretkey2", "secretkey"));
    }
}
