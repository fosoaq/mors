//! Plugin Scan: the server's plugins from the commands it lets the client see (the command tree
//! sent on joining): their namespaces (`essentials:home`) and commands only a plugin adds.
//! Anticheats and staff tools are named apart. With Active it also asks the server to complete
//! `/version `, `/plugins `, `/help ` and every letter, as typing would: Bukkit completes
//! `/version` with the plugins' names even when the tree hides their commands.
//!
//! The active probe is ported from Autism Client (GPL-3.0); see CREDITS.md.

use crate::module::{Category, Info};
use crate::setting::Setting;
use std::collections::BTreeSet;

pub const ID: &str = "plugin_scan";

pub fn info() -> Info {
    Info::new(
        ID,
        "Plugin Scan",
        Category::Server,
        "Names the server's plugins from the commands it shows; turns itself off.",
    )
    .setting(Setting::bool("on_join", "On joining", false).help("Scans each server once its commands arrive."))
    .setting(
        Setting::bool("active", "Active", true)
            .help("Asks the server to complete /version, /plugins, /help and each letter (as typing does)."),
    )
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

/// What a probe asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asks {
    /// Plugin names (`/version `).
    Plugins,
    /// Command names (`/a`, `/help `).
    Commands,
}

/// The probes: plugin lists and versions, help, and each first letter.
pub fn probes() -> Vec<(String, Asks)> {
    let mut out: Vec<(String, Asks)> = [
        "/version ",
        "/ver ",
        "/about ",
        "/icanhasbukkit ",
        "/bukkit:version ",
        "/bukkit:ver ",
        "/plugins ",
        "/pl ",
        "/bukkit:plugins ",
        "/bukkit:pl ",
    ]
    .iter()
    .map(|q| (q.to_string(), Asks::Plugins))
    .collect();
    out.extend(["/help ", "/? ", "/"].iter().map(|q| (q.to_string(), Asks::Commands)));
    out.extend(('a'..='z').map(|c| (format!("/{c}"), Asks::Commands)));
    out
}

/// The first probe's request id: far from the chat screen's own.
pub const PROBE_BASE: i32 = 31_400;
/// Seconds an unanswered scan waits before reporting what it has.
pub const PROBE_WAIT: f64 = 6.0;

/// An active scan under way.
#[derive(Clone, Debug, Default)]
pub struct Probe {
    queue: Vec<(i32, String, Asks)>,
    asked: Vec<(i32, Asks)>,
    pub plugins: BTreeSet<String>,
    pub commands: BTreeSet<String>,
    pub started: f64,
}

impl Probe {
    pub fn new(now: f64) -> Probe {
        let queue = probes().into_iter().enumerate().map(|(i, (q, a))| (PROBE_BASE + i as i32, q, a)).collect();
        Probe { queue, started: now, ..Probe::default() }
    }

    /// The next request to send (id, text).
    pub fn next_request(&mut self) -> Option<(i32, String)> {
        if self.queue.is_empty() {
            return None;
        }
        let (id, q, a) = self.queue.remove(0);
        self.asked.push((id, a));
        Some((id, q))
    }

    /// An answer: true when it was one of ours.
    pub fn answer(&mut self, id: i32, names: &[String]) -> bool {
        let Some(i) = self.asked.iter().position(|(a, _)| *a == id) else { return false };
        let (_, asks) = self.asked.remove(i);
        for n in names {
            let n = n.trim_start_matches('/').to_lowercase();
            if n.is_empty() || n.contains(' ') {
                continue;
            }
            match asks {
                Asks::Plugins => {
                    self.plugins.insert(n);
                }
                Asks::Commands => {
                    self.commands.insert(n);
                }
            }
        }
        true
    }

    /// Everything sent and answered, or waited long enough.
    pub fn done(&self, now: f64) -> bool {
        self.queue.is_empty() && (self.asked.is_empty() || now - self.started > PROBE_WAIT)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub anticheats: BTreeSet<String>,
    pub staff: BTreeSet<String>,
    pub others: BTreeSet<String>,
    /// Commands the server shows in all.
    pub commands: usize,
    /// Plugins the server named itself (the active probe's `/version`).
    pub named: BTreeSet<String>,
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
        let mut out = vec![crate::lang::trf("The server shows {n} commands.", &[("n", &self.commands.to_string())])];
        out.push(if self.anticheats.is_empty() {
            crate::lang::tr("Anticheat: none seen (it may hide its commands).").into_owned()
        } else {
            crate::lang::trf("Anticheat: {list}", &[("list", &list(&self.anticheats))])
        });
        if !self.staff.is_empty() {
            out.push(crate::lang::trf("Staff tools: {list}", &[("list", &list(&self.staff))]));
        }
        if !self.others.is_empty() {
            out.push(crate::lang::trf("Plugins: {list}", &[("list", &list(&self.others))]));
        }
        if !self.named.is_empty() {
            out.push(crate::lang::trf(
                "Plugins the server names ({n}): {list}",
                &[("n", &self.named.len().to_string()), ("list", &list(&self.named))],
            ));
        }
        out
    }
}

/// The report for the root commands the server shows.
pub fn scan_with(roots: &[String], probe: &Probe) -> Report {
    let mut all: Vec<String> = roots.to_vec();
    all.extend(probe.commands.iter().filter(|c| !roots.iter().any(|r| r.eq_ignore_ascii_case(c))).cloned());
    let mut report = scan(&all);
    report.commands = all.len();
    for p in &probe.plugins {
        let role = COMMANDS
            .iter()
            .find(|(c, ..)| *c == p.as_str())
            .map(|(_, _, r)| *r)
            .or_else(|| NAMESPACE_ROLES.iter().find(|(n, _)| *n == p.as_str()).map(|(_, r)| *r))
            .unwrap_or(Role::Other);
        match role {
            Role::Anticheat => report.anticheats.insert(p.clone()),
            Role::Staff => report.staff.insert(p.clone()),
            Role::Other => report.named.insert(p.clone()),
        };
    }
    report
}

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
            "essentials:home",
            "home",
            "minecraft:give",
            "eco",
            "ah",
            "coinflip",
            "lottery",
            "playtime",
            "grimac:grim",
            "coreprotect:co",
            "vanish",
            "luckperms:lp",
            "help",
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
    fn the_active_probe_adds_named_plugins_and_hidden_commands() {
        let mut p = Probe::new(0.0);
        let mut sent = Vec::new();
        while let Some((id, q)) = p.next_request() {
            sent.push((id, q));
        }
        assert_eq!(sent[0].1, "/version ");
        assert!(sent.iter().any(|(_, q)| q == "/z"));
        assert!(!p.done(1.0), "answers still to come");
        let ver = sent[0].0;
        assert!(p.answer(ver, &["EssentialsX".into(), "GrimAC".into(), "CoreProtect".into()]));
        let a = sent.iter().find(|(_, q)| q == "/a").unwrap().0;
        assert!(p.answer(a, &["/ah".into(), "/afk".into()]));
        assert!(!p.answer(1, &[]), "not ours");
        assert!(p.done(7.0));
        let r = scan_with(&["help".into()], &p);
        assert!(r.anticheats.contains("grimac") && r.staff.contains("coreprotect"));
        assert!(r.named.contains("essentialsx") && r.others.contains("an auction house"));
    }

    #[test]
    fn a_bare_server_says_so() {
        let r = scan(&["help".into(), "msg".into()]);
        assert!(r.anticheats.is_empty());
        assert_eq!(r.lines()[1], "Anticheat: none seen (it may hide its commands).");
    }
}
