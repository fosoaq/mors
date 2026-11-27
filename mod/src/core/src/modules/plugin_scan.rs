//! Plugin Scan: the server's plugins from the commands it lets the client see (the command tree
//! sent on joining): their namespaces (`essentials:home`) and commands only a plugin adds.
//! Anticheats and staff tools are named apart. Reads what the server sent; sends nothing.

use crate::module::{Category, Info};
use crate::setting::Setting;
use std::collections::BTreeSet;

pub const ID: &str = "plugin_scan";

pub fn info() -> Info {
    Info::new(ID, "Plugin Scan", Category::Server, "Names the server's plugins from the commands it shows; turns itself off.")
        .setting(Setting::bool("on_join", "On joining", false).help("Scans each server once its commands arrive."))
}

/// What a plugin is to the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Anticheat,
    /// Vanish, logging and rollback, bans, staff chat: what staff watch you with.
    Staff,
    Other,
}

/// Commands (lowercase) only a plugin adds, and its name.
const COMMANDS: &[(&str, &str, Role)] = &[
    ("grim", "GrimAC", Role::Anticheat),
    ("grimac", "GrimAC", Role::Anticheat),
    ("vulcan", "Vulcan", Role::Anticheat),
    ("matrix", "Matrix", Role::Anticheat),
    ("spartan", "Spartan", Role::Anticheat),
    ("ncp", "NoCheatPlus", Role::Anticheat),
    ("nocheatplus", "NoCheatPlus", Role::Anticheat),
    ("aac", "AAC", Role::Anticheat),
    ("negativity", "Negativity", Role::Anticheat),
    ("themis", "Themis", Role::Anticheat),
    ("polar", "Polar", Role::Anticheat),
    ("intave", "Intave", Role::Anticheat),
    ("karhu", "Karhu", Role::Anticheat),
    ("verus", "Verus", Role::Anticheat),
    ("horizonac", "Horizon anticheat", Role::Anticheat),
    ("vanish", "a vanish plugin", Role::Staff),
    ("v", "a vanish plugin", Role::Staff),
    ("sv", "SuperVanish", Role::Staff),
    ("pv", "PremiumVanish", Role::Staff),
    ("co", "CoreProtect", Role::Staff),
    ("coreprotect", "CoreProtect", Role::Staff),
    ("prism", "Prism", Role::Staff),
    ("litebans", "LiteBans", Role::Staff),
    ("advancedban", "AdvancedBan", Role::Staff),
    ("staffchat", "a staff chat", Role::Staff),
    ("sc", "a staff chat", Role::Staff),
    ("invsee", "EssentialsX", Role::Staff),
    ("lp", "LuckPerms", Role::Other),
    ("luckperms", "LuckPerms", Role::Other),
    ("ah", "an auction house", Role::Other),
    ("auctionhouse", "an auction house", Role::Other),
    ("bal", "an economy (EssentialsX)", Role::Other),
    ("eco", "an economy (EssentialsX)", Role::Other),
    ("baltop", "an economy (EssentialsX)", Role::Other),
    ("sell", "a sell shop", Role::Other),
    ("shop", "a shop", Role::Other),
    ("coinflip", "Coinflip", Role::Other),
    ("cf", "Coinflip", Role::Other),
    ("casino", "a casino", Role::Other),
    ("lottery", "a lottery", Role::Other),
    ("playtime", "a playtime tracker", Role::Other),
    ("rg", "WorldGuard", Role::Other),
    ("claim", "GriefPrevention", Role::Other),
    ("abandonclaim", "GriefPrevention", Role::Other),
    ("plot", "PlotSquared", Role::Other),
    ("towny", "Towny", Role::Other),
    ("lands", "Lands", Role::Other),
    ("mcmmo", "mcMMO", Role::Other),
    ("jobs", "Jobs", Role::Other),
    ("crates", "a crates plugin", Role::Other),
    ("dynmap", "Dynmap", Role::Other),
    ("rtp", "a random teleport plugin", Role::Other),
    ("tpa", "EssentialsX", Role::Other),
    ("sethome", "EssentialsX", Role::Other),
];

/// Namespaces that are no plugin of the server's.
const NOT_PLUGINS: &[&str] = &["minecraft", "bukkit", "spigot", "paper", "velocity", "bungeecord"];

/// Namespaces (lowercase) whose plugin is an anticheat or a staff tool.
const NAMESPACE_ROLES: &[(&str, Role)] = &[
    ("grimac", Role::Anticheat),
    ("vulcan", Role::Anticheat),
    ("matrix", Role::Anticheat),
    ("spartan", Role::Anticheat),
    ("nocheatplus", Role::Anticheat),
    ("aac", Role::Anticheat),
    ("negativity", Role::Anticheat),
    ("themis", Role::Anticheat),
    ("polar", Role::Anticheat),
    ("intave", Role::Anticheat),
    ("karhu", Role::Anticheat),
    ("supervanish", Role::Staff),
    ("premiumvanish", Role::Staff),
    ("coreprotect", Role::Staff),
    ("litebans", Role::Staff),
    ("advancedban", Role::Staff),
    ("prism", Role::Staff),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub anticheats: BTreeSet<String>,
    pub staff: BTreeSet<String>,
    pub others: BTreeSet<String>,
    /// Commands the server shows in all.
    pub commands: usize,
}

impl Report {
    fn put(&mut self, name: String, role: Role) {
        match role {
            Role::Anticheat => self.anticheats.insert(name),
            Role::Staff => self.staff.insert(name),
            Role::Other => self.others.insert(name),
        };
    }

    /// The lines to show.
    pub fn lines(&self) -> Vec<String> {
        let list = |s: &BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>().join(", ");
        let mut out = vec![format!("The server shows {} commands.", self.commands)];
        out.push(if self.anticheats.is_empty() {
            "Anticheat: none seen (it may hide its commands).".into()
        } else {
            format!("Anticheat: {}", list(&self.anticheats))
        });
        if !self.staff.is_empty() {
            out.push(format!("Staff tools: {}", list(&self.staff)));
        }
        if !self.others.is_empty() {
            out.push(format!("Plugins: {}", list(&self.others)));
        }
        out
    }
}

/// The report for the root commands the server shows.
pub fn scan(roots: &[String]) -> Report {
    let mut report = Report { commands: roots.len(), ..Report::default() };
    for root in roots {
        let root = root.to_lowercase();
        if let Some((ns, _)) = root.split_once(':') {
            if NOT_PLUGINS.contains(&ns) || ns.is_empty() {
                continue;
            }
            let role = NAMESPACE_ROLES.iter().find(|(n, _)| *n == ns).map_or(Role::Other, |(_, r)| *r);
            report.put(ns.to_string(), role);
        } else if let Some((_, name, role)) = COMMANDS.iter().find(|(c, ..)| *c == root) {
            report.put(name.to_string(), *role);
        }
    }
    // A plugin named by its namespace needn't be told again by a command's guess.
    let named: Vec<String> = report.others.iter().filter(|n| !n.contains(' ')).cloned().collect();
    report.others.retain(|n| !n.contains(' ') || !named.iter().any(|m| n.to_lowercase().contains(m.as_str())));
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespaces_and_known_commands() {
        let roots: Vec<String> = [
            "essentials:home", "home", "minecraft:give", "eco", "ah", "coinflip", "lottery", "playtime",
            "grimac:grim", "coreprotect:co", "vanish", "luckperms:lp", "help",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let r = scan(&roots);
        assert_eq!(r.commands, 13);
        assert!(r.anticheats.contains("grimac"));
        assert!(r.staff.contains("coreprotect") && r.staff.contains("a vanish plugin"));
        assert!(r.others.contains("essentials") && r.others.contains("Coinflip") && r.others.contains("luckperms"));
        assert!(!r.others.iter().any(|p| p == "minecraft"));
        assert!(r.lines()[1].starts_with("Anticheat: grimac"));
    }

    #[test]
    fn a_bare_server_says_so() {
        let r = scan(&["help".into(), "msg".into()]);
        assert!(r.anticheats.is_empty());
        assert_eq!(r.lines()[1], "Anticheat: none seen (it may hide its commands).");
    }
}
