//! Anti Vanish: who is in spectator mode (the player list names everyone's game mode), told when
//! they go in and out, and who left the player list without a leave message, as a vanish plugin
//! (EssentialsX `/vanish`) takes a player off it: the player list compared each look
//! (`Tracker::look`), and the server's messages that name who left (`Tracker::said`). Its sensors:
//! the Tab probe (a player the server completes in `/msg` but leaves off the list is hidden), and
//! suspicious sounds (a chest, a door, a lever heard where nobody can be seen), plus invisible
//! players near.
//!
//! The sensors are ported from Autism Client (GPL-3.0); see CREDITS.md.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::collections::BTreeMap;

pub const ID: &str = "anti_vanish";
pub const SPECTATOR: i32 = 3;

pub fn info() -> Info {
    Info::new(ID, "Anti Vanish", Category::Server, "Spots players who vanish from the list or watch in spectator mode.")
        .on()
        .setting(Setting::bool("list", "List on the HUD", true).help("Spectators and the vanished, top left."))
        .setting(Setting::bool("chat", "Chat lines", true))
        .setting(Setting::bool("sound", "Sound", true))
        .setting(Setting::bool("flash", "Screen flash", true))
        .setting(
            Setting::bool("vanished", "Vanished players", true).help("Players off the list without a leave message."),
        )
        .setting(
            Setting::bool("probe", "Tab probe", true).group("Sensors").help(
                "Asks the server to complete a command's player names: one it knows but the list hides is vanished.",
            ),
        )
        .setting(
            Setting::text("probe_command", "Probe command", "minecraft:msg")
                .group("Sensors")
                .shown_when("probe", &["on"]),
        )
        .setting(
            Setting::bool("sounds", "Suspicious sounds", true)
                .group("Sensors")
                .help("Chests, doors, buttons, levers heard where nobody is."),
        )
        .setting(Setting::bool("invisible", "Invisible players", true).group("Sensors"))
        .setting(Setting::int("range", "Range", 64, 8, 160).unit(" m").group("Sensors"))
}

/// Suspicious sounds: containers, doors, gates, buttons, levers (by sound id).
pub fn suspicious_sound(id: &str) -> bool {
    let path = id.rsplit(':').next().unwrap_or(id);
    [
        "chest.open",
        "chest.close",
        "chest.locked",
        "barrel.open",
        "barrel.close",
        "shulker_box.open",
        "shulker_box.close",
        "door.open",
        "door.close",
        "fence_gate.open",
        "fence_gate.close",
        "button.click",
        "lever.click",
    ]
    .iter()
    .any(|k| path.contains(k))
}

/// A name a player could have.
pub fn plausible_name(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The Tab probe's answer: the names the server completes but the player list does not hold
/// (`listed`: every name on it, shown or not). More than three is a plugin's own list, not players.
pub fn hidden_names(suggestions: &[String], listed: &[String], me: &str) -> Vec<String> {
    let hidden: Vec<String> = suggestions
        .iter()
        .filter(|n| plausible_name(n) && !n.eq_ignore_ascii_case(me))
        .filter(|n| !listed.iter().any(|l| l.eq_ignore_ascii_case(n)))
        .cloned()
        .collect();
    if hidden.len() > 3 { Vec::new() } else { hidden }
}

/// A sound heard at `at`: suspicious when nobody seen (`others`: living entities, players and
/// mobs, which open doors too) stands within 4 blocks of it, and the player is not that close.
pub fn unexplained(at: [f64; 3], me: [f64; 3], others: &[[f64; 3]], range: f64) -> bool {
    let d = |a: [f64; 3], b: [f64; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let from_me = d(at, me);
    from_me <= range && from_me > 4.5 && others.iter().all(|o| d(at, *o) > 4.0)
}

/// What the sensors told lately: each key (a name, a place) once a minute at most.
#[derive(Default)]
pub struct Sensors {
    told: BTreeMap<String, f64>,
    /// Seconds of the last probe sent.
    pub probed: f64,
}

impl Sensors {
    /// Whether `key` may be told now (and marks it told).
    pub fn fresh(&mut self, key: &str, now: f64, every: f64) -> bool {
        self.told.retain(|_, at| now - *at < 600.0);
        match self.told.get(key) {
            Some(at) if now - at < every => false,
            _ => {
                self.told.insert(key.to_owned(), now);
                true
            }
        }
    }
}

/// What the module keeps between ticks.
#[derive(Default)]
pub struct State {
    pub sensors: Sensors,
    pub tracker: Tracker,
    /// Client ticks to the next look at the list.
    pub wait: u32,
    pub flash: Option<Flash>,
    /// The alarm's rings still to come (`ring`).
    pub rings: Vec<u32>,
}

/// A player of the player list, as the server last told it.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub uuid: u128,
    pub name: String,
    /// The name the list shows, when the server gave another (a rank, a nickname).
    pub shown: Option<String>,
    pub mode: i32,
    /// On the list the Tab key shows.
    pub listed: bool,
}

/// What there is to tell.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Went into spectator mode, `dist` blocks away when in sight.
    Entered { name: String, dist: Option<f64> },
    /// Came onto the list in spectator mode; `silent`: without a join message, where others have one.
    Arrived { name: String, silent: bool },
    /// Out of spectator mode.
    Left { name: String },
    /// A spectator left the game: off the player list, with a leave message or on a server
    /// that sends none.
    Quit { name: String },
    /// Off the player list without a leave message; of the `of` others who left, `told` had one.
    Vanished { name: String, dist: Option<f64>, spectator: bool, told: u32, of: u32 },
    /// Completed by the server's Tab probe but off the player list.
    Hidden { name: String },
    /// A suspicious sound where nobody is.
    Sound { what: String, at: [i32; 3], dist: f64 },
    /// An invisible player near.
    Invisible { name: String, dist: f64 },
    /// On the list again without a join message.
    Back { name: String },
}

#[derive(Clone, Debug)]
struct Known {
    name: String,
    shown: Option<String>,
    mode: i32,
    listed: bool,
    /// When they came onto the list.
    since: f64,
    /// When they went into spectator mode; none when they were in it already.
    spectating: Option<f64>,
}

/// A player off the list, their leave message waited for.
#[derive(Clone, Debug)]
struct Pending {
    uuid: u128,
    name: String,
    shown: Option<String>,
    at: f64,
    dist: Option<f64>,
    /// Were in spectator mode.
    spectator: bool,
    /// Were on the list the Tab key shows; only a spectator is waited for otherwise.
    listed: bool,
}

/// A spectator come onto the list, their join message waited for.
#[derive(Clone, Debug)]
struct Arrival {
    uuid: u128,
    name: String,
    shown: Option<String>,
    at: f64,
}

/// What a message of the server's is, when its text key tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    Left,
    Joined,
    /// Neither: a death, an advancement.
    Other,
    /// Plain text: by the names in it.
    Plain,
}

impl Said {
    pub fn of_key(key: Option<&str>) -> Self {
        match key {
            Some("multiplayer.player.left") => Said::Left,
            Some(k) if k.starts_with("multiplayer.player.joined") => Said::Joined,
            Some(k) if k.starts_with("death.") || k.starts_with("chat.type.advancement.") => Said::Other,
            _ => Said::Plain,
        }
    }
}

#[derive(Clone, Debug)]
struct Gone {
    uuid: u128,
    name: String,
    shown: Option<String>,
    at: f64,
}

/// A line of the HUD's list.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub name: String,
    /// Off the player list (else a spectator).
    pub vanished: bool,
    /// For how many seconds, when known.
    pub secs: Option<u64>,
}

/// Seconds after joining a server in which its player list fills up: nothing is news.
const SETTLE: f64 = 5.0;
/// A leave message counts this long before and after its player went off the list.
const MESSAGE_BEFORE: f64 = 3.0;
const MESSAGE_AFTER: f64 = 2.0;
/// A leave message that comes up to this long after still tells they left.
const LATE: f64 = 10.0;
/// Players on the list for less were an NPC's or a list plugin's entries.
const STAYED: f64 = 30.0;
/// This many off the list within a second of each other: the server changed the whole list.
const CROWD: usize = 3;
/// How long a player off the list stays on the HUD.
const GONE_SHOWN: f64 = 600.0;
/// How long they are remembered, to tell that they are back.
const GONE_KEPT: f64 = 6.0 * 3600.0;
/// A join message that comes up to this long after its player came onto the list counts.
const JOIN_AFTER: f64 = 1.0;
/// How long the place a player was last seen at counts as where they are.
const SEEN: f64 = 2.0;

/// A name a player can have (list plugins fill their lists with others); Bedrock players' have a
/// `.` or a `*` in front.
pub fn real_name(name: &str) -> bool {
    let name = name.strip_prefix(['.', '*']).unwrap_or(name);
    (2..=16).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn words(text: &str) -> impl DoubleEndedIterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty())
}

/// Whether `text` names the player: their name as a word of it, or their shown name's last word.
pub fn names(text: &str, name: &str, shown: Option<&str>) -> bool {
    let has = |wanted: &str| words(text).any(|w| w.to_lowercase() == wanted.to_lowercase());
    words(name).next_back().is_some_and(has) || shown.and_then(|s| words(s).next_back()).is_some_and(has)
}

/// The player list of one connection, watched.
#[derive(Default)]
pub struct Tracker {
    started: Option<f64>,
    players: BTreeMap<u128, Known>,
    /// Where each player in sight last was, and when.
    seen: BTreeMap<u128, ([f64; 3], f64)>,
    said: Vec<(f64, Said, String)>,
    pending: Vec<Pending>,
    arrivals: Vec<Arrival>,
    gone: Vec<Gone>,
    /// Players who left with a leave message, and without one: a server that never sends them
    /// says nothing by it.
    told: u32,
    untold: u32,
    /// Join messages: a server that sends them sends the leave ones too.
    joins: u32,
}

impl Tracker {
    /// A message from the server.
    pub fn said(&mut self, kind: Said, text: String, now: f64) {
        if kind == Said::Other {
            return;
        }
        if kind == Said::Joined {
            self.joins += 1;
        }
        self.said.retain(|(at, ..)| now - at < 2.0 * (MESSAGE_BEFORE + MESSAGE_AFTER));
        if self.said.len() < 500 {
            self.said.push((now, kind, text));
        }
        // A leave message come late: they did leave. (Later, a message only speaks of them.)
        let Some((_, _, text)) = self.said.last().filter(|s| s.1 != Said::Joined) else {
            return;
        };
        self.gone.retain(|g| now - g.at > LATE || !names(text, &g.name, g.shown.as_deref()));
    }
    /// Whether a message of `kind` (or a plain one) named the player.
    fn told_of(&self, kind: Said, name: &str, shown: Option<&str>, from: f64, to: f64) -> bool {
        let fits = |k: Said| k == kind || k == Said::Plain;
        self.said.iter().any(|(at, k, text)| fits(*k) && (from..=to).contains(at) && names(text, name, shown))
    }
    /// The player list as it is now, without the player themselves; who is in sight and where;
    /// where the player is. Gives the news.
    pub fn look(&mut self, now: f64, me: [f64; 3], list: &[Listed], sight: &[(u128, [f64; 3])]) -> Vec<Event> {
        let started = *self.started.get_or_insert(now);
        let settling = now - started < SETTLE;
        for (uuid, at) in sight {
            self.seen.insert(*uuid, (*at, now));
        }
        self.seen.retain(|_, (_, at)| now - *at < SEEN);
        let mut events = Vec::new();
        let mut before = std::mem::take(&mut self.players);
        for p in list.iter().filter(|p| real_name(&p.name)) {
            let was = before.remove(&p.uuid);
            let watches = p.mode == SPECTATOR;
            let known = match was {
                Some(k) => {
                    let watched = k.mode == SPECTATOR;
                    if watches && !watched {
                        events.push(Event::Entered { name: p.name.clone(), dist: self.dist(p.uuid, me) });
                    } else if watched && !watches {
                        events.push(Event::Left { name: p.name.clone() });
                    }
                    if k.listed && !p.listed {
                        self.off(p.uuid, &k, now, me, settling);
                    }
                    Known {
                        name: p.name.clone(),
                        shown: p.shown.clone(),
                        mode: p.mode,
                        listed: p.listed,
                        // Listed again: as if come onto the list now.
                        since: if p.listed && !k.listed { now } else { k.since },
                        spectating: match (watched, watches) {
                            (true, true) => k.spectating,
                            (false, true) => Some(now),
                            _ => None,
                        },
                    }
                }
                None => {
                    // Off and on again at once: the server only sent the entry anew.
                    let anew = self.pending.iter().position(|g| g.uuid == p.uuid).map(|i| self.pending.remove(i));
                    let watched = anew.is_some_and(|g| g.spectator);
                    if watches && !watched && !settling {
                        let (name, shown) = (p.name.clone(), p.shown.clone());
                        let expected = self.joins > 0 || self.gone.iter().any(|g| g.uuid == p.uuid);
                        if expected && !self.told_of(Said::Joined, &name, shown.as_deref(), now - MESSAGE_BEFORE, now) {
                            self.arrivals.push(Arrival { uuid: p.uuid, name, shown, at: now });
                        } else {
                            events.push(Event::Arrived { name, silent: false });
                        }
                    }
                    Known {
                        name: p.name.clone(),
                        shown: p.shown.clone(),
                        mode: p.mode,
                        listed: p.listed,
                        since: now,
                        spectating: (watches && !settling).then_some(now),
                    }
                }
            };
            if known.listed {
                // Shown again at once, as above.
                self.pending.retain(|g| g.uuid != p.uuid);
                if let Some(i) = self.gone.iter().position(|g| g.uuid == p.uuid) {
                    let g = self.gone.remove(i);
                    // Of one come in spectator mode, `Arrived` tells it.
                    let arrives = self.arrivals.iter().any(|a| a.uuid == p.uuid);
                    if !arrives && !self.told_of(Said::Joined, &g.name, p.shown.as_deref(), now - MESSAGE_BEFORE, now) {
                        events.push(Event::Back { name: g.name });
                    }
                }
            }
            self.players.insert(p.uuid, known);
        }
        for (uuid, k) in before {
            if k.listed || k.mode == SPECTATOR {
                self.off(uuid, &k, now, me, settling);
            }
        }
        self.settle(now, &mut events);
        self.settle_arrivals(now, &mut events);
        self.gone.retain(|g| now - g.at < GONE_KEPT);
        events
    }
    fn dist(&self, uuid: u128, me: [f64; 3]) -> Option<f64> {
        let (at, _) = self.seen.get(&uuid)?;
        Some((0..3).map(|i| (at[i] - me[i]).powi(2)).sum::<f64>().sqrt())
    }
    /// A player went off the list.
    fn off(&mut self, uuid: u128, k: &Known, now: f64, me: [f64; 3], settling: bool) {
        let spectator = k.mode == SPECTATOR;
        if settling || (now - k.since < STAYED && !spectator) {
            return;
        }
        let dist = self.dist(uuid, me);
        self.pending.retain(|p| p.uuid != uuid);
        self.pending.push(Pending {
            uuid,
            name: k.name.clone(),
            shown: k.shown.clone(),
            at: now,
            dist,
            spectator,
            listed: k.listed,
        });
    }
    /// The spectators come whose join message came, or had its time.
    fn settle_arrivals(&mut self, now: f64, events: &mut Vec<Event>) {
        for a in std::mem::take(&mut self.arrivals) {
            if !self.players.get(&a.uuid).is_some_and(|k| k.mode == SPECTATOR) {
                continue;
            }
            let told =
                self.told_of(Said::Joined, &a.name, a.shown.as_deref(), a.at - MESSAGE_BEFORE, a.at + JOIN_AFTER);
            if told || now - a.at >= JOIN_AFTER {
                events.push(Event::Arrived { name: a.name, silent: !told });
            } else {
                self.arrivals.push(a);
            }
        }
    }
    /// The players off the list whose leave message came, or had its time.
    fn settle(&mut self, now: f64, events: &mut Vec<Event>) {
        for p in std::mem::take(&mut self.pending) {
            // Taken off the shown list only, a spectator is still there.
            let there = self.players.contains_key(&p.uuid);
            if !self.told_of(Said::Left, &p.name, p.shown.as_deref(), p.at - MESSAGE_BEFORE, p.at + MESSAGE_AFTER) {
                self.pending.push(p);
                continue;
            }
            self.told += 1;
            if p.spectator && !there {
                events.push(Event::Quit { name: p.name });
            }
        }
        let crowded = |p: &Pending, all: &[Pending]| all.iter().filter(|o| (o.at - p.at).abs() <= 1.0).count() >= CROWD;
        let due = |p: &Pending| now - p.at >= MESSAGE_AFTER;
        if !self.pending.iter().any(due) {
            return;
        }
        let all = self.pending.clone();
        // A crowd goes whole: the last of it must not be left to look alone.
        self.pending
            .retain(|p| !due(p) && !(crowded(p, &all) && all.iter().any(|o| due(o) && (o.at - p.at).abs() <= 1.0)));
        for p in all.iter().filter(|p| due(p) && !crowded(p, &all)) {
            let counts = p.listed;
            if counts {
                self.untold += 1;
            }
            if !counts || self.told + self.joins == 0 || self.untold > self.told + self.joins {
                if p.spectator && !self.players.contains_key(&p.uuid) {
                    events.push(Event::Quit { name: p.name.clone() });
                }
                continue;
            }
            self.gone.push(Gone { uuid: p.uuid, name: p.name.clone(), shown: p.shown.clone(), at: p.at });
            events.push(Event::Vanished {
                name: p.name.clone(),
                dist: p.dist,
                spectator: p.spectator,
                told: self.told,
                of: self.told + self.untold - 1,
            });
        }
    }
    /// The HUD's lines: the spectators by name, then who vanished from the list, newest first.
    pub fn lines(&self, now: f64, tab: bool) -> Vec<Line> {
        let secs = |at: f64| (now - at).max(0.0) as u64;
        let mut out: Vec<Line> = self
            .players
            .values()
            .filter(|k| k.mode == SPECTATOR)
            .map(|k| Line { name: k.name.clone(), vanished: false, secs: k.spectating.map(secs) })
            .collect();
        out.sort_by_key(|l| l.name.to_lowercase());
        if tab {
            out.extend(self.gone.iter().rev().filter(|g| now - g.at < GONE_SHOWN).map(|g| Line {
                name: g.name.clone(),
                vanished: true,
                secs: Some(secs(g.at)),
            }));
        }
        out
    }
}

/// A flash over the whole screen: a spectator come, or gone.
#[derive(Clone, Debug, PartialEq)]
pub struct Flash {
    pub come: bool,
    pub text: String,
    pub at: f64,
}

/// How long a flash lasts, in seconds, and how many times it pulses: longer for one come.
const COME: (f64, f64) = (3.0, 3.0);
const GONE: (f64, f64) = (2.0, 1.0);

impl Flash {
    /// How strong it is at `now`, 1 to 0; none once it is over.
    pub fn strength(&self, now: f64) -> Option<f32> {
        let (secs, pulses) = if self.come { COME } else { GONE };
        let t = (now - self.at) / secs;
        (t < 1.0).then(|| (1.0 - (t.max(0.0) * pulses).fract()) as f32)
    }
}

/// The flash after `new` came: one of a spectator come is not cut short by one gone.
pub fn flash_after(old: Option<Flash>, new: Flash) -> Flash {
    match old {
        Some(o) if o.come && !new.come && o.strength(new.at).is_some() => o,
        _ => new,
    }
}

/// The alarm's rings: the client ticks before each.
pub const RINGS: [u32; 3] = [0, 7, 14];

/// The rings due this tick; the others come a tick nearer.
pub fn ring(left: &mut Vec<u32>) -> bool {
    let due = left.contains(&0);
    left.retain(|t| *t > 0);
    left.iter_mut().for_each(|t| *t -= 1);
    due
}

/// `3:07`, or `1:02:07` from an hour on.
pub fn clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensors_find_hidden_names_and_unexplained_sounds() {
        let sug: Vec<String> = ["Notch", "Steve", "Admin_1", "me", "@a"].iter().map(|s| s.to_string()).collect();
        let listed: Vec<String> = ["notch", "Steve"].iter().map(|s| s.to_string()).collect();
        assert_eq!(hidden_names(&sug, &listed, "Me"), vec!["Admin_1".to_string()]);
        let many: Vec<String> = (0..5).map(|i| format!("Player{i}")).collect();
        assert!(hidden_names(&many, &listed, "Me").is_empty(), "a plugin's list, not players");
        assert!(suspicious_sound("minecraft:block.chest.open") && !suspicious_sound("minecraft:entity.cow.ambient"));
        assert!(unexplained([10.0, 0.0, 0.0], [0.0; 3], &[], 64.0));
        assert!(!unexplained([10.0, 0.0, 0.0], [0.0; 3], &[[11.0, 0.0, 0.0]], 64.0), "a villager there");
        assert!(!unexplained([2.0, 0.0, 0.0], [0.0; 3], &[], 64.0), "the player's own");
        let mut s = Sensors::default();
        assert!(s.fresh("x", 0.0, 60.0) && !s.fresh("x", 30.0, 60.0) && s.fresh("x", 61.0, 60.0));
    }

    const ME: [f64; 3] = [0.0, 64.0, 0.0];

    fn p(uuid: u128, mode: i32) -> Listed {
        Listed { uuid, name: format!("Player{uuid}"), shown: None, mode, listed: true }
    }
    /// Players 1 to `n` on the list since 0, past settling.
    fn settled(n: u128) -> (Tracker, Vec<Listed>) {
        let list: Vec<Listed> = (1..=n).map(|u| p(u, 0)).collect();
        let mut t = Tracker::default();
        assert!(t.look(0.0, ME, &list, &[]).is_empty());
        assert!(t.look(60.0, ME, &list, &[]).is_empty());
        (t, list)
    }
    /// The one at the end leaves with a message at `at`.
    fn leave(t: &mut Tracker, list: &mut Vec<Listed>, at: f64) {
        let gone = list.pop().unwrap();
        t.said(Said::Plain, format!("{} left the game", gone.name), at);
        assert!(t.look(at, ME, list, &[]).is_empty());
        assert!(t.look(at + 2.5, ME, list, &[]).is_empty());
    }

    #[test]
    fn going_in_and_out_of_spectator_is_told_with_how_far() {
        let (mut t, mut list) = settled(2);
        t.look(61.0, ME, &list, &[(2, [3.0, 64.0, 4.0])]);
        list[1].mode = SPECTATOR;
        assert_eq!(t.look(61.2, ME, &list, &[]), [Event::Entered { name: "Player2".into(), dist: Some(5.0) }]);
        assert_eq!(t.lines(71.2, true), [Line { name: "Player2".into(), vanished: false, secs: Some(10) }]);
        assert!(t.look(80.0, ME, &list, &[]).is_empty(), "told once");
        list[0].mode = SPECTATOR;
        assert_eq!(
            t.look(90.0, ME, &list, &[]),
            [Event::Entered { name: "Player1".into(), dist: None }],
            "out of sight"
        );
        list[1].mode = 0;
        assert_eq!(t.look(91.0, ME, &list, &[]), [Event::Left { name: "Player2".into() }]);
    }

    #[test]
    fn spectators_already_there_are_listed_but_not_news() {
        let mut t = Tracker::default();
        let mut list = vec![p(1, SPECTATOR)];
        assert!(t.look(0.0, ME, &list, &[]).is_empty());
        list.push(p(2, SPECTATOR));
        assert!(t.look(2.0, ME, &list, &[]).is_empty(), "the list fills up");
        assert_eq!(t.lines(9.0, true)[0].secs, None, "since when is not known");
        list.push(p(3, SPECTATOR));
        assert_eq!(t.look(20.0, ME, &list, &[]), [Event::Arrived { name: "Player3".into(), silent: false }]);
        list.push(Listed { name: "|slot_1".into(), ..p(4, SPECTATOR) });
        assert!(t.look(21.0, ME, &list, &[]).is_empty(), "a list plugin's entry");
        assert_eq!(t.lines(21.0, true).len(), 3);
    }

    #[test]
    fn off_the_list_without_a_message_is_told() {
        let (mut t, mut list) = settled(4);
        leave(&mut t, &mut list, 70.0);
        t.look(79.9, ME, &list, &[(3, [0.0, 64.0, 12.0])]);
        let gone = list.pop().unwrap();
        assert!(t.look(80.0, ME, &list, &[]).is_empty(), "its message is waited for");
        assert_eq!(
            t.look(82.1, ME, &list, &[]),
            [Event::Vanished { name: "Player3".into(), dist: Some(12.0), spectator: false, told: 1, of: 1 }]
        );
        assert!(t.lines(83.0, true)[0].vanished);
        assert!(t.lines(83.0, false).is_empty());
        list.push(gone);
        assert_eq!(t.look(100.0, ME, &list, &[]), [Event::Back { name: "Player3".into() }]);
        assert!(t.lines(100.0, true).is_empty());
    }

    #[test]
    fn taken_off_the_list_but_still_known_is_told_too() {
        let (mut t, mut list) = settled(3);
        leave(&mut t, &mut list, 70.0);
        list[1].listed = false;
        t.look(80.0, ME, &list, &[]);
        assert_eq!(
            t.look(82.1, ME, &list, &[]),
            [Event::Vanished { name: "Player2".into(), dist: None, spectator: false, told: 1, of: 1 }]
        );
        assert!(t.look(84.0, ME, &list, &[]).is_empty(), "once");
    }

    #[test]
    fn messages_late_and_joins_clear_them() {
        let (mut t, mut list) = settled(4);
        leave(&mut t, &mut list, 70.0);
        let gone = list.pop().unwrap();
        t.look(80.0, ME, &list, &[]);
        t.said(Said::Plain, "[-] player3".into(), 81.5);
        assert!(t.look(82.1, ME, &list, &[]).is_empty(), "a message after it, in another case");
        list.push(gone.clone());
        t.look(90.0, ME, &list, &[]);
        t.look(130.0, ME, &list, &[]);
        list.pop();
        t.look(131.0, ME, &list, &[]);
        assert_eq!(t.look(133.5, ME, &list, &[]).len(), 1);
        t.said(Said::Plain, "where is Player3?".into(), 145.0);
        assert_eq!(t.lines(145.0, true).len(), 1, "only spoken of");
        t.said(Said::Plain, "Player3 joined the game".into(), 150.0);
        list.push(gone);
        assert!(t.look(150.2, ME, &list, &[]).is_empty(), "joined, not back");
        assert!(t.lines(150.2, true).is_empty());
    }

    #[test]
    fn a_silent_server_and_a_changed_list_tell_nothing() {
        let (mut t, mut list) = settled(6);
        // No leave message was ever sent here.
        list.pop();
        t.look(70.0, ME, &list, &[]);
        assert!(t.look(73.0, ME, &list, &[]).is_empty());
        // The list changed whole (a proxy's other server), over two looks.
        let (mut t, mut list) = settled(6);
        leave(&mut t, &mut list, 70.0);
        list.truncate(3);
        t.look(80.0, ME, &list, &[]);
        list.truncate(2);
        t.look(80.5, ME, &list, &[]);
        assert!(t.look(82.1, ME, &list, &[]).is_empty());
        assert!(t.look(83.0, ME, &list, &[]).is_empty());
        // An NPC's entry comes and goes, and one sent anew.
        list.push(p(50, 0));
        t.look(90.0, ME, &list, &[]);
        list.pop();
        t.look(95.0, ME, &list, &[]);
        let anew = list.pop().unwrap();
        t.look(95.2, ME, &list, &[]);
        list.push(anew);
        t.look(95.5, ME, &list, &[]);
        assert!(t.look(99.0, ME, &list, &[]).is_empty());
    }

    #[test]
    fn a_spectator_leaving_the_game_is_told() {
        // With a leave message: at once.
        let (mut t, mut list) = settled(4);
        list[3].mode = SPECTATOR;
        t.look(61.0, ME, &list, &[]);
        t.said(Said::Plain, "Player4 left the game".into(), 62.0);
        list.pop();
        assert_eq!(t.look(62.1, ME, &list, &[]), [Event::Quit { name: "Player4".into() }]);
        assert!(t.look(65.0, ME, &list, &[]).is_empty(), "once");
        // Without one, where others had theirs: maybe vanished.
        list[2].mode = SPECTATOR;
        t.look(70.0, ME, &list, &[]);
        list.pop();
        assert!(t.look(71.0, ME, &list, &[]).is_empty());
        assert_eq!(
            t.look(73.1, ME, &list, &[]),
            [Event::Vanished { name: "Player3".into(), dist: None, spectator: true, told: 1, of: 1 }]
        );
        // On a server that sends none, and one who just came.
        let (mut t, mut list) = settled(2);
        list.push(p(3, SPECTATOR));
        assert_eq!(t.look(61.0, ME, &list, &[]).len(), 1);
        let gone = list.pop().unwrap();
        t.look(62.0, ME, &list, &[]);
        list.push(gone);
        assert!(t.look(62.2, ME, &list, &[]).is_empty(), "the entry sent anew");
        list.pop();
        t.look(63.0, ME, &list, &[]);
        assert_eq!(t.look(65.1, ME, &list, &[]), [Event::Quit { name: "Player3".into() }]);
        // Off the shown list, they are still there; then they go.
        list.push(p(5, SPECTATOR));
        t.look(70.0, ME, &list, &[]);
        list[2].listed = false;
        t.look(71.0, ME, &list, &[]);
        assert!(t.look(74.0, ME, &list, &[]).is_empty());
        assert_eq!(t.lines(74.0, true).len(), 1);
        list.pop();
        t.look(75.0, ME, &list, &[]);
        assert_eq!(t.look(77.1, ME, &list, &[]), [Event::Quit { name: "Player5".into() }]);
    }

    #[test]
    fn only_a_leave_message_is_one() {
        // Joined, slain and praised right before: none of these is a leave message.
        let (mut t, mut list) = settled(3);
        leave(&mut t, &mut list, 70.0);
        for (kind, text) in [
            (Said::Joined, "Player2 joined the game"),
            (Said::Other, "Player2 was slain by Zombie"),
            (Said::Other, "Player2 has made the advancement [X]"),
        ] {
            t.said(kind, text.into(), 79.5);
        }
        list.pop();
        t.look(80.0, ME, &list, &[]);
        assert_eq!(
            t.look(82.1, ME, &list, &[]),
            [Event::Vanished { name: "Player2".into(), dist: None, spectator: false, told: 1, of: 1 }]
        );
        // And one is.
        let (mut t, mut list) = settled(3);
        t.said(Said::Left, "Player3 left the game".into(), 79.5);
        list.pop();
        t.look(80.0, ME, &list, &[]);
        assert!(t.look(82.1, ME, &list, &[]).is_empty());
        assert_eq!(Said::of_key(Some("multiplayer.player.left")), Said::Left);
        assert_eq!(Said::of_key(Some("multiplayer.player.joined.renamed")), Said::Joined);
        assert_eq!(Said::of_key(Some("death.fell.accident.ladder")), Said::Other);
        assert_eq!(Said::of_key(None), Said::Plain);
    }

    #[test]
    fn join_messages_tell_that_the_server_sends_them() {
        // No one left yet, but joins are announced.
        let (mut t, mut list) = settled(3);
        t.said(Said::Joined, "Other joined the game".into(), 65.0);
        list.pop();
        t.look(80.0, ME, &list, &[]);
        assert_eq!(
            t.look(82.1, ME, &list, &[]),
            [Event::Vanished { name: "Player3".into(), dist: None, spectator: false, told: 0, of: 0 }]
        );
    }

    #[test]
    fn a_spectator_back_from_vanish_is_told_hours_later() {
        // As seen: joined in spectator mode, vanished in seven seconds, back in eleven minutes.
        let (mut t, mut list) = settled(3);
        t.said(Said::Joined, "Player9 joined the game".into(), 100.0);
        list.push(p(9, SPECTATOR));
        assert_eq!(t.look(100.1, ME, &list, &[]), [Event::Arrived { name: "Player9".into(), silent: false }]);
        let gone = list.pop().unwrap();
        t.look(107.0, ME, &list, &[]);
        assert!(matches!(t.look(109.1, ME, &list, &[])[..], [Event::Vanished { spectator: true, .. }]));
        assert_eq!(t.lines(700.0, true).len(), 1);
        assert!(t.lines(710.0, true).is_empty(), "off the HUD in ten minutes");
        t.look(760.0, ME, &list, &[]);
        list.push(gone);
        assert!(t.look(764.0, ME, &list, &[]).is_empty(), "a join message may be a moment late");
        assert_eq!(t.look(765.1, ME, &list, &[]), [Event::Arrived { name: "Player9".into(), silent: true }]);
        assert!(t.look(770.0, ME, &list, &[]).is_empty(), "once");
        // One whose message is late is not silent.
        list.push(p(10, SPECTATOR));
        assert!(t.look(780.0, ME, &list, &[]).is_empty());
        t.said(Said::Joined, "Player10 joined the game".into(), 780.1);
        assert_eq!(t.look(780.3, ME, &list, &[]), [Event::Arrived { name: "Player10".into(), silent: false }]);
    }

    #[test]
    fn a_flash_pulses_fades_and_one_come_stays() {
        let f = |come, at| Flash { come, text: String::new(), at };
        let come = f(true, 10.0);
        assert_eq!(come.strength(10.0), Some(1.0));
        assert!(come.strength(10.9).unwrap() < 0.2 && come.strength(11.1).unwrap() > 0.8, "pulses");
        assert_eq!(come.strength(13.0), None);
        assert_eq!(f(false, 10.0).strength(12.0), None);
        assert_eq!(flash_after(Some(come.clone()), f(false, 11.0)), come);
        assert_eq!(flash_after(Some(come.clone()), f(false, 14.0)), f(false, 14.0));
        assert_eq!(flash_after(Some(come), f(true, 11.0)), f(true, 11.0));
        let mut left = RINGS.to_vec();
        assert_eq!((0..30).filter(|_| ring(&mut left)).collect::<Vec<u32>>(), RINGS);
        assert!(left.is_empty());
    }

    #[test]
    fn messages_name_whole_words_and_nicknames() {
        assert!(names("Steve left the game", "Steve", None));
        assert!(!names("Steve2 left the game", "Steve", None));
        assert!(names("[-] Вася вышел", "xX_vasya", Some("[VIP] Вася")));
        assert!(names("- .Bedrock", ".Bedrock", None));
        assert!(!names("bye", "Steve", Some("")));
        assert!(real_name(".Bedrock") && real_name("xX_vasya") && !real_name("|slot_1") && !real_name(""));
        assert_eq!((clock(7), clock(187), clock(3727)), ("0:07".into(), "3:07".into(), "1:02:07".into()));
    }
}
